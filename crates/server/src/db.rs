//! SQLite storage: users, their sessions, and the tokens sent by e-mail.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use rustine_i18n::Lang;
use rustine_net::activity::{ActivitySummary, Climb, NewActivity, Source, Totals};
use rustine_net::api::{AccountState, AdminUser, Ban, ServerStats, UserInfo};
use rustine_net::appearance::Appearance;
use rustine_net::connections::{Export, ExportError, ExportState, StravaLink};
use rustine_net::directory::{Instance, Listing, ListingState};
use rustine_net::feedback::{NewReport, OwnReport, Place, Report, ReportKind, ReportStatus};
use rustine_net::fitness::{Bests, Declined, How, Kind, Mark, Ridden};
use rustine_net::identity::Rotation;
use rustine_net::meetups::{
    Answer, Brief, Guest, Meetup, NewMeetup, News, OPEN_FOR_S, REMIND_BEFORE_S,
};
use rustine_net::mfa::{self, DeviceKind};
use rustine_net::push::{NewSubscription, PushChange, PushSettings};
use rustine_net::routes::{
    BOARD_SIZE, Board, ClimbBoard, Proposal, ProposalState, RECENT_DAYS, Rating, Time,
};
use rustine_net::security::{self, Actor, Event, EventKind};
use rustine_net::social::{
    Bravos, Circle, FeedRide, Found, MailChange, MailSettings, Notice, NoticeKind, Notices,
    Relation, Rider, RiderCard,
};
use rustine_net::telemetry::{Consent, Device, Kept, System, Usage};
use rustine_vault::Key;

/// Sessions last 30 days.
pub const SESSION_SECONDS: i64 = 30 * 24 * 3600;

/// Schema migrations, applied in order; `PRAGMA user_version` records how
/// many ran. They only ever add: columns, tables, indexes.
const MIGRATIONS: &[&str] = &[
    r"
    CREATE TABLE users (
        id            INTEGER PRIMARY KEY,
        username      TEXT NOT NULL UNIQUE,
        display_name  TEXT NOT NULL,
        password_hash TEXT NOT NULL,
        is_admin      INTEGER NOT NULL DEFAULT 0,
        created_at    INTEGER NOT NULL
    );
    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    );
    CREATE INDEX sessions_user ON sessions(user_id);
",
    // Accounts one asks for: an e-mail address to verify, then an
    // administrator's approval. Accounts from before stay active, without
    // an address. `email_key` is the address in lowercase, what makes it
    // unique. `email_tokens.email` is the address the token was sent to.
    r"
    ALTER TABLE users ADD COLUMN email TEXT;
    ALTER TABLE users ADD COLUMN email_key TEXT;
    ALTER TABLE users ADD COLUMN state TEXT NOT NULL DEFAULT 'active'
        CHECK (state IN ('unverified', 'pending', 'active', 'rejected', 'disabled'));
    ALTER TABLE users ADD COLUMN state_changed_at INTEGER;
    ALTER TABLE users ADD COLUMN signup_message TEXT;
    CREATE UNIQUE INDEX users_email_key ON users(email_key) WHERE email_key IS NOT NULL;
    CREATE TABLE email_tokens (
        token_hash TEXT PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        purpose    TEXT NOT NULL CHECK (purpose IN ('verify', 'reset')),
        email      TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    );
    CREATE INDEX email_tokens_user ON email_tokens(user_id, purpose);
",
    // The directory of instances, for a server that keeps one. An entry
    // without an owner is the server's own.
    r"
    CREATE TABLE directory_instances (
        id          INTEGER PRIMARY KEY,
        handle      TEXT NOT NULL UNIQUE,
        name        TEXT NOT NULL,
        url         TEXT NOT NULL UNIQUE,
        description TEXT NOT NULL DEFAULT '',
        owner_id    INTEGER REFERENCES users(id) ON DELETE SET NULL,
        state       TEXT NOT NULL DEFAULT 'pending'
            CHECK (state IN ('pending', 'listed', 'rejected', 'suspended')),
        created_at  INTEGER NOT NULL,
        decided_at  INTEGER
    );
",
    // The rider's colours, as JSON (`rustine_net::appearance`).
    r"
    ALTER TABLE users ADD COLUMN appearance TEXT;
",
    // The language to write to a user in, which their games speak too:
    // the one their game or their browser asked for at sign-up (a first
    // sign-in for an older account), then the one they choose. Without
    // one, the server's own.
    r"
    ALTER TABLE users ADD COLUMN lang TEXT;
",
    // Rides (`rustine_net::activity`): what one adds up to, worked out by
    // the server, and beside it its samples, compressed: a list of rides
    // never reads them. `client_id` is the game's own name for the ride,
    // so that one sent twice is kept once.
    r"
    CREATE TABLE activities (
        id              INTEGER PRIMARY KEY,
        user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        client_id       TEXT NOT NULL,
        started_at      INTEGER NOT NULL,
        utc_offset_s    INTEGER,
        title           TEXT NOT NULL,
        route           TEXT,
        country         TEXT,
        source          TEXT NOT NULL,
        elapsed_s       INTEGER NOT NULL,
        moving_s        INTEGER NOT NULL,
        distance_m      REAL NOT NULL,
        climb_m         REAL NOT NULL,
        avg_power_w     INTEGER,
        max_power_w     INTEGER,
        avg_heart_bpm   INTEGER,
        max_heart_bpm   INTEGER,
        avg_cadence_rpm INTEGER,
        energy_kj       INTEGER NOT NULL DEFAULT 0,
        has_position    INTEGER NOT NULL DEFAULT 0,
        created_at      INTEGER NOT NULL,
        UNIQUE (user_id, client_id)
    );
    CREATE INDEX activities_user_time ON activities(user_id, started_at DESC, id DESC);
    CREATE TABLE activity_samples (
        activity_id INTEGER PRIMARY KEY REFERENCES activities(id) ON DELETE CASCADE,
        -- 1: the JSON of the samples, zlib-compressed.
        format      INTEGER NOT NULL,
        data        BLOB NOT NULL
    );
",
    // Rides sent on to Strava (`rustine_net::connections`). A linking in
    // progress is a state handed to the site and back, kept as its hash;
    // a link is what the site gave to act for its member: the tokens are
    // kept as they are, the server has to use them, and they never leave
    // through the API. An export is a ride on its way there, or there.
    r"
    ALTER TABLE users ADD COLUMN export_position INTEGER NOT NULL DEFAULT 1;
    CREATE TABLE link_states (
        state_hash TEXT PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        service    TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    );
    CREATE TABLE strava_links (
        user_id       INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        athlete_id    INTEGER NOT NULL,
        athlete_name  TEXT NOT NULL,
        access_token  TEXT NOT NULL,
        refresh_token TEXT NOT NULL,
        expires_at    INTEGER NOT NULL,
        auto          INTEGER NOT NULL DEFAULT 1,
        broken        INTEGER NOT NULL DEFAULT 0,
        linked_at     INTEGER NOT NULL
    );
    CREATE TABLE activity_exports (
        activity_id INTEGER NOT NULL REFERENCES activities(id) ON DELETE CASCADE,
        service     TEXT NOT NULL,
        -- queued, sent or failed.
        state       TEXT NOT NULL,
        attempts    INTEGER NOT NULL DEFAULT 0,
        next_try_at INTEGER NOT NULL,
        -- The site's number for the file once it has it, then for the ride.
        upload_id   INTEGER,
        remote_id   INTEGER,
        error       TEXT,
        detail      TEXT,
        updated_at  INTEGER NOT NULL,
        PRIMARY KEY (activity_id, service)
    );
    CREATE INDEX activity_exports_due ON activity_exports(state, next_try_at);
",
    // The routes the administrators share with the members: what the list
    // says of each; the files themselves are in the data directory
    // (`routes/<id>.route.json.gz`), out of the daily copies.
    "
    CREATE TABLE routes (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL UNIQUE,
        country    TEXT,
        length_m   REAL NOT NULL,
        climb_m    REAL NOT NULL,
        sha256     TEXT NOT NULL,
        size       INTEGER NOT NULL,
        added_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
        updated_at INTEGER NOT NULL
    );
",
    // The country a rider says they are from, as its code
    // (`rustine_net::countries`).
    r"
    ALTER TABLE users ADD COLUMN country TEXT;
",
    // Who follows whom (`rustine_net::social`): asked, then accepted by
    // whom is followed; and the bravos given to rides.
    r"
    CREATE TABLE follows (
        follower_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        followed_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        accepted    INTEGER NOT NULL DEFAULT 0,
        asked_at    INTEGER NOT NULL,
        PRIMARY KEY (follower_id, followed_id)
    );
    CREATE INDEX follows_followed ON follows(followed_id, accepted);
    CREATE TABLE bravos (
        activity_id INTEGER NOT NULL REFERENCES activities(id) ON DELETE CASCADE,
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        given_at    INTEGER NOT NULL,
        PRIMARY KEY (activity_id, user_id)
    );
",
    // What a rider is told of (`rustine_net::social::Notice`): once per
    // kind, rider and ride; and of what by mail.
    r"
    CREATE TABLE notices (
        id          INTEGER PRIMARY KEY,
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind        TEXT NOT NULL CHECK (kind IN ('asked', 'accepted', 'bravo')),
        from_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        activity_id INTEGER REFERENCES activities(id) ON DELETE CASCADE,
        created_at  INTEGER NOT NULL,
        seen        INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX notices_user ON notices(user_id, id DESC);
    CREATE UNIQUE INDEX notices_once ON notices(user_id, kind, from_id, IFNULL(activity_id, 0));
    ALTER TABLE users ADD COLUMN mail_follows INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN mail_bravos INTEGER NOT NULL DEFAULT 1;
",
    // Notices are mailed later, several in one mail (`notices.rs`):
    // `mailed` once nothing is left to mail of one (it went, or was seen
    // in the game first, or is not wanted by mail; those from before were
    // mailed at once); `gone` while what it tells of is taken back, kept
    // so that given again it is the same notice, never mailed twice.
    r"
    ALTER TABLE notices ADD COLUMN mailed INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE notices ADD COLUMN gone INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX notices_to_mail ON notices(user_id) WHERE mailed = 0 AND gone = 0;
",
    // What players tell the administrators (`rustine_net::feedback`): a
    // problem their game met, or a comment; the end of the game's log
    // that may come with it, compressed (zlib).
    r"
    CREATE TABLE reports (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind       TEXT NOT NULL,
        text       TEXT NOT NULL,
        version    TEXT NOT NULL,
        system     TEXT NOT NULL,
        route      TEXT,
        problem    TEXT,
        log        BLOB,
        created_at INTEGER NOT NULL,
        done       INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX reports_time ON reports(created_at DESC);
",
    // The best times on routes and their riders' stars
    // (`rustine_net::routes::Board`): a ride's route as its room (the
    // digest of its name and length, as riding together names it) and
    // its fastest whole lap on a trainer, worked out when it is kept; the
    // stars each rider gives a route.
    r"
    ALTER TABLE activities ADD COLUMN room TEXT;
    ALTER TABLE activities ADD COLUMN best_s INTEGER;
    CREATE INDEX activities_room ON activities(room, best_s) WHERE best_s IS NOT NULL;
    CREATE TABLE ratings (
        room     TEXT NOT NULL,
        user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        stars    INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 5),
        rated_at INTEGER NOT NULL,
        PRIMARY KEY (room, user_id)
    );
",
    // The tracks members propose for routes (`rustine_net::routes::
    // NewProposal`): the GPX gzipped, until an administrator decides,
    // then let go; and whose track a shared route was made of, when it
    // was a member's (a community route).
    r"
    CREATE TABLE proposals (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        name       TEXT NOT NULL,
        note       TEXT NOT NULL DEFAULT '',
        points     INTEGER NOT NULL,
        length_m   REAL NOT NULL,
        gpx        BLOB,
        created_at INTEGER NOT NULL,
        state      TEXT NOT NULL DEFAULT 'waiting',
        decided_at INTEGER,
        answer     TEXT,
        route_id   INTEGER REFERENCES routes(id) ON DELETE SET NULL
    );
    CREATE INDEX proposals_user ON proposals(user_id, created_at DESC);
    ALTER TABLE routes ADD COLUMN author_id INTEGER REFERENCES users(id) ON DELETE SET NULL;
",
    // What players let their game tell (`rustine_net::telemetry`): what
    // each consents to, a bit a kind, none at first; and per computer the
    // last word of each kind (JSON) and the time played added up.
    r"
    ALTER TABLE users ADD COLUMN telemetry INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE telemetry (
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        computer   TEXT NOT NULL,
        version    TEXT NOT NULL,
        system     TEXT,
        devices    TEXT,
        settings   TEXT,
        menus_s    INTEGER NOT NULL DEFAULT 0,
        riding_s   INTEGER NOT NULL DEFAULT 0,
        rides      INTEGER NOT NULL DEFAULT 0,
        first_at   INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (user_id, computer)
    );
    CREATE INDEX telemetry_time ON telemetry(updated_at DESC);
",
    // Of what a rider is told by mail: what is new, once a week at most
    // (`news.rs`: each version this server ran, with what it brought, in
    // the three languages, JSON; `news_until`, the latest a rider was
    // told of), and a first place on a route's board taken from them
    // (`firsts_lost`, beside `notices`, whose kinds are checked).
    r"
    ALTER TABLE users ADD COLUMN mail_news INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN mail_firsts INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN news_until INTEGER;
    CREATE TABLE releases (
        version TEXT PRIMARY KEY,
        at      INTEGER NOT NULL,
        notes   TEXT NOT NULL
    );
    CREATE TABLE firsts_lost (
        id          INTEGER PRIMARY KEY,
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        from_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        activity_id INTEGER NOT NULL REFERENCES activities(id) ON DELETE CASCADE,
        route       TEXT NOT NULL,
        created_at  INTEGER NOT NULL,
        seen        INTEGER NOT NULL DEFAULT 0,
        mailed      INTEGER NOT NULL DEFAULT 0,
        UNIQUE (user_id, activity_id)
    );
    CREATE INDEX firsts_lost_user ON firsts_lost(user_id, id DESC);
",
    // A rider's profile: their names (for them and the administrators;
    // the name others see is made of them at first), when they last
    // chose the name others see (once a month), where they ride and
    // their page at Strava (members see both), their picture (a PNG of
    // `AVATAR_PX` square, its chunks of text left out).
    r"
    ALTER TABLE users ADD COLUMN first_name TEXT;
    ALTER TABLE users ADD COLUMN last_name TEXT;
    ALTER TABLE users ADD COLUMN named_at INTEGER;
    ALTER TABLE users ADD COLUMN region TEXT;
    ALTER TABLE users ADD COLUMN strava_url TEXT;
    CREATE TABLE avatars (
        user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        png     BLOB NOT NULL,
        at      INTEGER NOT NULL
    );
",
    // A rider's fitness (`rustine_net::fitness`), for them alone: the
    // year they were born and their sex; what each ride says of them
    // (`bests`, JSON, NULL until worked out from its samples); the FTP
    // and highest heart rate they took, each with when and how (the
    // latest is theirs); the offers they said no to, the last of each
    // kind.
    r"
    ALTER TABLE users ADD COLUMN birth_year INTEGER;
    ALTER TABLE users ADD COLUMN sex TEXT;
    ALTER TABLE activities ADD COLUMN bests TEXT;
    CREATE TABLE fitness_marks (
        id          INTEGER PRIMARY KEY,
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind        TEXT NOT NULL,
        value       INTEGER NOT NULL,
        at          INTEGER NOT NULL,
        how         TEXT NOT NULL,
        activity_id INTEGER REFERENCES activities(id) ON DELETE SET NULL
    );
    CREATE INDEX fitness_marks_user ON fitness_marks(user_id, at, id);
    CREATE TABLE fitness_declined (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind    TEXT NOT NULL,
        value   INTEGER NOT NULL,
        at      INTEGER NOT NULL,
        PRIMARY KEY (user_id, kind)
    );
",
    // An account's security journal (`rustine_net::security`): what
    // happened to it that its owner is to know of, who did it (an
    // administrator by name) and from where, kept a year.
    r"
    CREATE TABLE security_events (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        at         INTEGER NOT NULL,
        kind       TEXT NOT NULL,
        actor      TEXT NOT NULL,
        actor_name TEXT,
        ip         TEXT
    );
    CREATE INDEX security_events_user ON security_events(user_id, at DESC, id DESC);
",
    // Two-step verification (`rustine_net::mfa`): an authenticator app's
    // secret, sealed with the server's key (`keys.rs`), and the last step
    // whose code served (none serves twice), confirmed once its first code
    // came; recovery codes, as tags under that key, each used once; the
    // sign-ins waiting for their second factor; the computers and
    // browsers trusted to skip it, which take their sessions along when
    // they go; when an account was last asked to add one, and when its
    // factors go, whoever runs the server having asked (unless it keeps
    // them, with the link mailed: `mfa_keep`).
    r"
    CREATE TABLE mfa_totp (
        user_id      INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        secret       BLOB NOT NULL,
        last_step    INTEGER NOT NULL DEFAULT 0,
        confirmed_at INTEGER,
        created_at   INTEGER NOT NULL
    );
    CREATE TABLE mfa_recovery (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        tag     BLOB NOT NULL,
        used_at INTEGER,
        PRIMARY KEY (user_id, tag)
    );
    CREATE TABLE sign_ins (
        id_hash    TEXT PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind       TEXT NOT NULL,
        device     TEXT,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        attempts   INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE trusted_devices (
        id           INTEGER PRIMARY KEY,
        user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind         TEXT NOT NULL,
        name         TEXT NOT NULL,
        token_hash   TEXT NOT NULL UNIQUE,
        created_at   INTEGER NOT NULL,
        last_used_at INTEGER,
        expires_at   INTEGER NOT NULL
    );
    CREATE INDEX trusted_devices_user ON trusted_devices(user_id);
    ALTER TABLE sessions ADD COLUMN device_id INTEGER
        REFERENCES trusted_devices(id) ON DELETE CASCADE;
    ALTER TABLE users ADD COLUMN mfa_prompted_at INTEGER;
    ALTER TABLE users ADD COLUMN mfa_reset_at INTEGER;
    CREATE TABLE mfa_keep (
        token_hash TEXT PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        expires_at INTEGER NOT NULL
    );
",
    // Security keys and passkeys: each a credential as WebAuthn keeps it
    // (its public key, its counter: nothing secret), named by its owner.
    // A game's sign-in may be approved with one in a browser: the token
    // the page is opened with, the code the game shows and the page asks
    // for (a few tries), when it was approved, and whether the computer
    // is to be trusted then.
    r"
    CREATE TABLE mfa_passkeys (
        id           INTEGER PRIMARY KEY,
        user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        name         TEXT NOT NULL,
        credential   TEXT NOT NULL,
        created_at   INTEGER NOT NULL,
        last_used_at INTEGER
    );
    CREATE INDEX mfa_passkeys_user ON mfa_passkeys(user_id);
    ALTER TABLE sign_ins ADD COLUMN approval_hash TEXT;
    ALTER TABLE sign_ins ADD COLUMN approval_code TEXT;
    ALTER TABLE sign_ins ADD COLUMN approval_attempts INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE sign_ins ADD COLUMN approved_at INTEGER;
    ALTER TABLE sign_ins ADD COLUMN remember INTEGER NOT NULL DEFAULT 0;
",
    // Who a server is (`rustine_net::identity`): the keys it had, each
    // signing the next; a directory's entries with their instance's key,
    // and the keys it revoked.
    r"
    CREATE TABLE identity_rotations (
        id        INTEGER PRIMARY KEY,
        from_key  TEXT NOT NULL,
        to_key    TEXT NOT NULL,
        at        INTEGER NOT NULL,
        signature TEXT NOT NULL
    );
    ALTER TABLE directory_instances ADD COLUMN key TEXT;
    CREATE TABLE directory_revoked (
        key TEXT PRIMARY KEY,
        at  INTEGER NOT NULL
    );
",
    // Passwords the server never sees (`rustine_net::proof`): how an
    // account's is stretched (costs and salt, JSON), and the hash of what
    // proves it. An account without them still takes its password
    // (`password_hash`); with them, `password_hash` is a hash of random
    // bytes that nothing matches.
    // `sign_ins.moving`: a game gave the password one last time with its
    // keys; the account takes them once the second factor is given too.
    r"
    ALTER TABLE users ADD COLUMN kdf TEXT;
    ALTER TABLE users ADD COLUMN auth_verifier TEXT;
    ALTER TABLE sign_ins ADD COLUMN moving TEXT;
",
    // Vaults (`rustine_net::vault`): an account's data key wrapped by its
    // password's key and by its recovery key, and the items sealed with it,
    // which the server keeps as they come and cannot open.
    r"
    CREATE TABLE vaults (
        user_id     INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        version     INTEGER NOT NULL,
        by_password BLOB NOT NULL,
        by_recovery BLOB NOT NULL,
        locked      INTEGER NOT NULL DEFAULT 0,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );
    CREATE TABLE vault_items (
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind       TEXT NOT NULL,
        revision   INTEGER NOT NULL,
        envelope   BLOB NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (user_id, kind)
    );
",
    // Rides kept sealed (`SAMPLES_SEALED`): the SHA-256 of the samples
    // sealed, and the copy kept as it came for Strava until Strava has it.
    r"
    ALTER TABLE activity_samples ADD COLUMN plain_sha256 BLOB;
    CREATE TABLE clear_samples (
        activity_id INTEGER PRIMARY KEY REFERENCES activities(id) ON DELETE CASCADE,
        data        BLOB NOT NULL,
        kept_at     INTEGER NOT NULL
    );
",
    // Strava's tokens sealed with the server's key (`Keys::strava`), the
    // columns they were in left empty: a server brought back to a release
    // before sees a link without tokens, which it says is broken, rather
    // than sending Strava what it cannot read.
    r"
    ALTER TABLE strava_links ADD COLUMN tokens_sealed BLOB;
",
    // The routes' travel posters, a language each: the pictures are in the
    // data directory beside the routes (`routes/<id>.poster.<lang>.webp`).
    r"
    CREATE TABLE route_posters (
        route_id   INTEGER NOT NULL REFERENCES routes(id) ON DELETE CASCADE,
        lang       TEXT NOT NULL,
        sha256     TEXT NOT NULL,
        size       INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (route_id, lang)
    );
",
    // What riders achieve (`rustine_net::achievements`), a tier at a time
    // with when it was reached; who sees them, and those on their card.
    r"
    CREATE TABLE achievements (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        key     TEXT NOT NULL,
        tier    INTEGER NOT NULL,
        at      INTEGER NOT NULL,
        PRIMARY KEY (user_id, key)
    );
    ALTER TABLE users ADD COLUMN achievements_audience TEXT;
    ALTER TABLE users ADD COLUMN showcase TEXT;
",
    // How a ride's best lap went (`rustine_net::routes::Ghost`): the
    // decimetres from its line at each second, as zlib-compressed JSON;
    // none where the samples did not read.
    r"
    CREATE TABLE lap_traces (
        activity_id INTEGER PRIMARY KEY REFERENCES activities(id) ON DELETE CASCADE,
        data        BLOB
    );
",
    // What a ride saw that its samples do not say, as its game said
    // (`rustine_net::activity::Souvenir`): a JSON list of their names.
    r"
    ALTER TABLE activities ADD COLUMN souvenirs TEXT;
",
    // How long a ride took up each climb of its route, as its game found
    // them (`rustine_net::activity::Climb`): a route's climbers' board.
    r"
    CREATE TABLE climb_times (
        activity_id INTEGER NOT NULL REFERENCES activities(id) ON DELETE CASCADE,
        room        TEXT NOT NULL,
        from_m      INTEGER NOT NULL,
        to_m        INTEGER NOT NULL,
        time_s      INTEGER NOT NULL,
        PRIMARY KEY (activity_id, from_m, to_m)
    );
    CREATE INDEX climb_times_room ON climb_times(room, from_m, to_m, time_s);
",
    // Where a report stands and what an administrator answered its sender
    // (`rustine_net::feedback::ReportStatus`; none: `done` says, as
    // before); where a report of a route was seen, as JSON
    // (`rustine_net::feedback::Place`), and its picture as it came.
    r"
    ALTER TABLE reports ADD COLUMN status TEXT;
    ALTER TABLE reports ADD COLUMN answer TEXT;
    ALTER TABLE reports ADD COLUMN answered_at INTEGER;
    ALTER TABLE reports ADD COLUMN place TEXT;
    CREATE INDEX reports_user ON reports(user_id, created_at DESC);
    CREATE TABLE report_pictures (
        report_id  INTEGER PRIMARY KEY REFERENCES reports(id) ON DELETE CASCADE,
        media_type TEXT NOT NULL,
        data       BLOB NOT NULL,
        kept_at    INTEGER NOT NULL
    );
",
    // The API keys administrators make for their tools
    // (`rustine_net::keys`): kept as their SHA-256, what each may do, and
    // whose they are (gone with them).
    r"
    CREATE TABLE api_keys (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        name       TEXT NOT NULL,
        key_hash   TEXT NOT NULL UNIQUE,
        scope      TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        used_at    INTEGER
    );
",
    // The session a ride followed, as the server judged it on its samples
    // (`rustine_net::activity::SessionResult`, as JSON), the session as it
    // was ridden (`rustine_workout::WorkoutRun`, as JSON: to judge it
    // again), and what the achievements count of it (`known`: one of the
    // catalogue's, as it holds it).
    r"
    CREATE TABLE session_results (
        activity_id    INTEGER PRIMARY KEY REFERENCES activities(id) ON DELETE CASCADE,
        result         TEXT NOT NULL,
        run            TEXT NOT NULL,
        known          INTEGER NOT NULL,
        ftp_w          INTEGER NOT NULL,
        completion_pm  INTEGER NOT NULL,
        road_judged_s  INTEGER NOT NULL,
        road_in_band_s INTEGER NOT NULL,
        hard_s         INTEGER NOT NULL
    );
",
    // The training plan a rider follows (`rustine_net::training`): which,
    // since when, on which days, what of it was done (JSON), the hour of
    // its reminder in their time and the day it last went; and the plans
    // they finished.
    r"
    CREATE TABLE plan_enrolments (
        user_id       INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        key           TEXT NOT NULL,
        version       INTEGER NOT NULL,
        started_at    INTEGER NOT NULL,
        days          INTEGER NOT NULL,
        done          TEXT NOT NULL,
        reminder_hour INTEGER,
        utc_offset_s  INTEGER NOT NULL,
        reminded_day  INTEGER
    );
    CREATE TABLE plans_finished (
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        key         TEXT NOT NULL,
        finished_at INTEGER NOT NULL
    );
",
    // When an account was last used, by its game or on the website, and
    // the version of the game that last used it: for its administrators
    // (`AdminUser::seen_at`, `game`).
    r"
    ALTER TABLE users ADD COLUMN seen_at INTEGER;
    ALTER TABLE users ADD COLUMN game_version TEXT;
",
    // The turns of the pedals a ride counts (`Totals::pedal_turns`), for
    // what all the members rode: none for a ride kept before, until the
    // housekeeping counts them where the server still reads its seconds.
    r"
    ALTER TABLE activities ADD COLUMN pedal_turns INTEGER;
",
    // The pictures an administrator gave the home page
    // (`rustine_net::home`): the files are in the data directory
    // (`home/`), this is their list. A number never serves twice: a
    // browser may keep a picture for good.
    r"
    CREATE TABLE home_shots (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        format       TEXT NOT NULL CHECK (format IN ('webp', 'jpeg')),
        size         INTEGER NOT NULL,
        large_format TEXT CHECK (large_format IN ('webp', 'jpeg')),
        alts         TEXT,
        created_at   INTEGER NOT NULL
    );
",
    // The routes shared new, when: what the mail that tells what is new
    // names (`news.rs`). A route replaced is not new; one shared before
    // this table never is.
    r"
    CREATE TABLE route_news (
        route_id INTEGER PRIMARY KEY,
        at       INTEGER NOT NULL
    );
",
    // A ride's best lap in tenths of a second too, which tells two laps
    // of the velodrome apart; none for the rides kept before (the boards
    // rank them by their seconds, `LAP_KEY`).
    r"
    ALTER TABLE activities ADD COLUMN best_ds INTEGER;
",
    // The addresses administrators banned (`rustine_net::api::Ban`): no
    // account is made with one, none takes one, until the ban is lifted.
    // A ban outlives its account (`user_id` then goes); `email_key` is
    // the address as `users.email_key` holds it.
    r"
    CREATE TABLE bans (
        id         INTEGER PRIMARY KEY,
        email      TEXT NOT NULL,
        email_key  TEXT NOT NULL UNIQUE,
        user_id    INTEGER REFERENCES users(id) ON DELETE SET NULL,
        username   TEXT NOT NULL,
        reason     TEXT NOT NULL,
        by_name    TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
",
    // A ride's best lap in hundredths of a second too, as the velodrome's
    // big screen says it; none for the rides kept before (the boards rank
    // them by their tenths, else their seconds, `LAP_KEY`).
    r"
    ALTER TABLE activities ADD COLUMN best_cs INTEGER;
",
    // Where along its route a ride began, metres, as its game said
    // (`NewActivity::route_from_m`; on the velodrome how far past its
    // finish line): where a virtual rider that rides it again sets off
    // (`virtual_riders.rs`). None for the rides kept before, which began
    // at the start as most do.
    r"
    ALTER TABLE activities ADD COLUMN route_from_m INTEGER;
",
    // What each version changes for whoever runs the server, mailed to
    // its administrators apart from what is new for the players
    // (`news.rs`): whether one wants it, and the latest they were told of
    // (none yet: up to what the players' mail told them, which said it
    // all before, else since they joined).
    r"
    ALTER TABLE users ADD COLUMN mail_admin_news INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN admin_news_until INTEGER;
",
    // The best power a ride held three seconds, on a trainer
    // (`Samples::peak_w`, the achievement `peak`): NULL until worked out,
    // and for good where its seconds are sealed (the five seconds of its
    // bests stand for it), 0 where they do not read.
    r"
    ALTER TABLE activities ADD COLUMN peak_w INTEGER;
",
    // The badges of 2026-12-14 (`rustine_net::achievements`): the Col du
    // Lurenberg's gold, under an hour, kept apart from its stars (the
    // times it was ridden to its top); and each tier kept before put on
    // the new scales, as what it proved reaches there (a kilometres'
    // first, 100 km, none of the new 250 km: the rider measured again
    // has it back if they rode more). Those done once and now again, to
    // a star each, prove one.
    r"
    ALTER TABLE achievements ADD COLUMN gold INTEGER NOT NULL DEFAULT 0;
    UPDATE achievements SET tier = 1, gold = 1 WHERE key = 'lurenberg' AND tier >= 2;
    UPDATE achievements SET tier = tier - 1 WHERE key IN ('kilometres', 'energy') AND tier = 1;
    UPDATE achievements SET tier = 4 WHERE key = 'energy' AND tier = 3;
    UPDATE achievements SET tier = 2 WHERE key IN ('everest_month', 'popular');
    UPDATE achievements SET tier = CASE tier WHEN 1 THEN 0 WHEN 2 THEN 1 WHEN 3 THEN 2
        WHEN 4 THEN 2 ELSE 3 END WHERE key = 'track_laps';
    UPDATE achievements SET tier = 4 WHERE key = 'regular' AND tier = 3;
    UPDATE achievements SET tier = 3 WHERE key = 'sessions' AND tier >= 4;
    DELETE FROM achievements WHERE tier = 0;
",
    // Notifications pushed to riders' phones (`rustine_net::push`): the
    // phones subscribed, of what each rider is told so, a kind at a time,
    // and what was pushed already of what they are told of (all of it
    // before there was any push: nothing old is pushed).
    r"
    CREATE TABLE push_subscriptions (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        endpoint   TEXT NOT NULL UNIQUE,
        p256dh     TEXT NOT NULL,
        auth       TEXT NOT NULL,
        device     TEXT,
        created_at INTEGER NOT NULL,
        used_at    INTEGER
    );
    CREATE INDEX push_subscriptions_user ON push_subscriptions(user_id);
    ALTER TABLE users ADD COLUMN push_follows INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN push_bravos INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN push_firsts INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE users ADD COLUMN push_riding INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE notices ADD COLUMN pushed INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE firsts_lost ADD COLUMN pushed INTEGER NOT NULL DEFAULT 1;
",
    // Rides with friends, agreed on beforehand (`rustine_net::meetups`):
    // each with its host, its road as riding together names it, its hour
    // and who is asked along; what each was told of it so far (asked
    // along, reminded, called off) is kept with it, to tell it once.
    r"
    CREATE TABLE meetups (
        id         INTEGER PRIMARY KEY,
        host_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        title      TEXT NOT NULL,
        route      TEXT,
        room       TEXT NOT NULL,
        starts_at  INTEGER NOT NULL,
        together   INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        called_off INTEGER NOT NULL DEFAULT 0,
        reminded   INTEGER NOT NULL DEFAULT 0,
        told_off   INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX meetups_start ON meetups(starts_at);
    CREATE TABLE meetup_guests (
        meetup_id INTEGER NOT NULL REFERENCES meetups(id) ON DELETE CASCADE,
        user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        answer    TEXT NOT NULL DEFAULT 'invited',
        told      INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (meetup_id, user_id)
    );
    CREATE INDEX meetup_guests_user ON meetup_guests(user_id);
    ALTER TABLE users ADD COLUMN push_meetups INTEGER NOT NULL DEFAULT 1;
",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    /// Verified, except while the account is `Unverified`.
    pub email: Option<String>,
    pub state: AccountState,
    /// The rider's colours, once chosen.
    pub appearance: Option<Appearance>,
    /// Their language, which mails are written in and their games speak:
    /// the one their game or their browser said at sign-up (or at a first
    /// sign-in, for an account older than it), then the one they chose.
    pub lang: Option<Lang>,
    /// The country they say they are from, once they said.
    pub country: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// When they last chose the name others see.
    pub named_at: Option<i64>,
    pub region: Option<String>,
    pub strava_url: Option<String>,
    /// When their picture was last changed, if they have one.
    pub avatar: Option<i64>,
    pub birth_year: Option<u16>,
    pub sex: Option<String>,
}

impl User {
    /// What the API tells this user about themselves.
    pub fn info(&self) -> UserInfo {
        UserInfo {
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            is_admin: self.is_admin,
            email: self.email.clone(),
            appearance: self.appearance,
            country: self.country.clone(),
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            region: self.region.clone(),
            strava_url: self.strava_url.clone(),
            avatar: self.avatar,
            lang: self.lang.map(|lang| lang.code().to_string()),
            rename_from: self.rename_from(now()),
            birth_year: self.birth_year,
            sex: self.sex.clone(),
            enrol: None,
        }
    }

    /// When they may choose another display name, if not at `now`.
    pub fn rename_from(&self, now: i64) -> Option<i64> {
        let from = self.named_at? + rustine_net::api::RENAME_DAYS * 86_400;
        (from > now).then_some(from)
    }
}

/// An account to create.
pub struct NewUser<'a> {
    pub username: &'a str,
    pub display_name: &'a str,
    pub password_hash: &'a str,
    pub is_admin: bool,
    pub email: Option<&'a str>,
    pub state: AccountState,
    pub message: Option<&'a str>,
    pub lang: Option<Lang>,
}

/// What an e-mailed token is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Proves that an address is read by the account's owner.
    Verify,
    /// Lets its holder choose a new password.
    Reset,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::Reset => "reset",
        }
    }
}

fn state_str(state: AccountState) -> &'static str {
    match state {
        AccountState::Unverified => "unverified",
        AccountState::Pending => "pending",
        AccountState::Active => "active",
        AccountState::Rejected => "rejected",
        // Never stored: the column only takes the five above.
        AccountState::Disabled | AccountState::Unknown => "disabled",
    }
}

fn parse_state(text: &str) -> AccountState {
    match text {
        "unverified" => AccountState::Unverified,
        "pending" => AccountState::Pending,
        "active" => AccountState::Active,
        "rejected" => AccountState::Rejected,
        _ => AccountState::Disabled,
    }
}

/// How many columns `USER_COLUMNS` names: where what a query adds starts.
const USER_COLUMN_COUNT: usize = 17;
const USER_COLUMNS: &str = "u.id, u.username, u.display_name, u.is_admin, u.email, u.state, \
     u.appearance, u.lang, u.country, u.first_name, u.last_name, u.named_at, u.region, \
     u.strava_url, (SELECT at FROM avatars WHERE user_id = u.id), u.birth_year, u.sex";

fn user_from(row: &Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        id: row.get(0)?,
        username: row.get(1)?,
        display_name: row.get(2)?,
        is_admin: row.get(3)?,
        email: row.get(4)?,
        state: parse_state(&row.get::<_, String>(5)?),
        // What does not read as an appearance is none: the defaults show.
        appearance: row
            .get::<_, Option<String>>(6)?
            .and_then(|json| serde_json::from_str(&json).ok()),
        lang: lang_from(row.get(7)?),
        country: row.get(8)?,
        first_name: row.get(9)?,
        last_name: row.get(10)?,
        named_at: row.get(11)?,
        region: row.get(12)?,
        strava_url: row.get(13)?,
        avatar: row.get(14)?,
        birth_year: row.get(15)?,
        sex: row.get(16)?,
    })
}

fn lang_from(code: Option<String>) -> Option<Lang> {
    code.as_deref().and_then(Lang::from_tag)
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Opens the database, creating it or bringing its schema up to date. A
/// database about to be migrated is first copied into `backups`.
pub fn open(path: &Path, backups: &Path) -> Result<Connection> {
    let conn = Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    prepare(conn, MIGRATIONS, Some(backups))
}

/// Opens a database that must already exist, as it is.
pub fn open_existing(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .with_context(|| format!("cannot open {}", path.display()))
}

#[cfg(test)]
mod unkept_tests {
    use super::*;

    #[test]
    fn the_weight_older_games_told_is_forgotten() {
        let conn = open_in_memory().unwrap();
        let lea = crate::testutil::user(&conn, "lea");
        conn.execute(
            "INSERT INTO telemetry (user_id, computer, version, settings, first_at, updated_at)
             VALUES (?1, 'c1', '0.57.0', '{\"trainer.brakes\":\"on\",\"weight_kg\":\"72\"}', 1, 1),
                    (?1, 'c2', '0.57.0', NULL, 1, 1)",
            [lea],
        )
        .unwrap();
        assert_eq!(forget_unkept_settings(&conn).unwrap(), 1);
        let settings: String = conn
            .query_row(
                "SELECT settings FROM telemetry WHERE computer = 'c1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(settings, "{\"trainer.brakes\":\"on\"}");
        assert_eq!(forget_unkept_settings(&conn).unwrap(), 0);
    }
}

#[cfg(test)]
pub fn open_in_memory() -> Result<Connection> {
    prepare(Connection::open_in_memory()?, MIGRATIONS, None)
}

fn prepare(conn: Connection, migrations: &[&str], backups: Option<&Path>) -> Result<Connection> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // What is deleted is overwritten, not left in free pages: a ride's
    // samples sealed again leave nothing of what they were.
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    let done: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let done = usize::try_from(done).context("negative schema version")?;
    if done > migrations.len() {
        bail!(
            "database schema {done} is newer than this server ({})",
            migrations.len()
        );
    }
    // Going back to the previous release needs the database as it was.
    if let Some(dir) = backups.filter(|_| done > 0 && done < migrations.len()) {
        let file = dir.join(format!("rustine-schema{done}-{}.db", now()));
        backup_to(&conn, &file)?;
        tracing::info!(file = %file.display(), "database copied before its migration");
    }
    for (i, sql) in migrations.iter().enumerate().skip(done) {
        conn.execute_batch(&format!(
            "BEGIN; {sql}; PRAGMA user_version = {}; COMMIT;",
            i + 1
        ))
        .with_context(|| format!("migration {}", i + 1))?;
    }
    Ok(conn)
}

/// Writes a consistent copy of the database to `file`, which must not
/// exist yet. Works while the server runs.
pub fn backup_to(conn: &Connection, file: &Path) -> Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let target = file.to_str().context("the backup path is not UTF-8")?;
    conn.execute("VACUUM INTO ?1", [target])
        .with_context(|| format!("cannot write {}", file.display()))?;
    Ok(())
}

/// Whether the server has its administrator, i.e. setup is over.
pub fn has_admin(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM users WHERE is_admin)",
        [],
        |r| r.get(0),
    )?)
}

/// Administrators who can log in.
pub fn active_admins(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM users WHERE is_admin AND state = 'active'",
        [],
        |r| r.get(0),
    )?)
}

/// The display names and addresses of the administrators to tell about a
/// new request.
pub fn admin_mailboxes(conn: &Connection) -> Result<Vec<(String, String, Option<Lang>)>> {
    let mut query = conn.prepare(
        "SELECT display_name, email, lang FROM users
         WHERE is_admin AND state = 'active' AND email IS NOT NULL ORDER BY id",
    )?;
    let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, lang_from(r.get(2)?))))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn create_user(conn: &Connection, new: &NewUser<'_>) -> Result<User> {
    let now = now();
    conn.execute(
        "INSERT INTO users (username, display_name, password_hash, is_admin, created_at,
                            email, email_key, state, state_changed_at, signup_message, lang)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?5, ?9, ?10)",
        params![
            new.username,
            new.display_name,
            new.password_hash,
            new.is_admin,
            now,
            new.email,
            new.email.map(rustine_net::rules::email_key),
            state_str(new.state),
            new.message,
            new.lang.map(Lang::code),
        ],
    )?;
    Ok(User {
        id: conn.last_insert_rowid(),
        username: new.username.to_string(),
        display_name: new.display_name.to_string(),
        is_admin: new.is_admin,
        email: new.email.map(str::to_string),
        state: new.state,
        appearance: None,
        lang: new.lang,
        country: None,
        first_name: None,
        last_name: None,
        named_at: None,
        region: None,
        strava_url: None,
        avatar: None,
        birth_year: None,
        sex: None,
    })
}

/// The user and their password hash.
/// What an account's password is checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credentials {
    /// The password's hash; for an account that takes proofs, a hash of
    /// random bytes.
    pub phc: String,
    /// How its password is stretched (`rustine_net::proof::Kdf`, JSON),
    /// and the hash of its proof: an account that takes proofs.
    pub kdf: Option<String>,
    pub verifier: Option<String>,
}

impl Credentials {
    /// Whether the account takes proofs, never its password.
    pub fn proves(&self) -> bool {
        self.verifier.is_some()
    }
}

fn credentials_from(r: &Row<'_>, at: usize) -> rusqlite::Result<Credentials> {
    Ok(Credentials {
        phc: r.get(at)?,
        kdf: r.get(at + 1)?,
        verifier: r.get(at + 2)?,
    })
}

pub fn find_user(conn: &Connection, username: &str) -> Result<Option<(User, Credentials)>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {USER_COLUMNS}, u.password_hash, u.kdf, u.auth_verifier
                 FROM users u WHERE u.username = ?1"
            ),
            [username],
            // What checks it comes after the user's own columns.
            |r| Ok((user_from(r)?, credentials_from(r, USER_COLUMN_COUNT)?)),
        )
        .optional()?)
}

pub fn user_by_id(conn: &Connection, id: i64) -> Result<Option<User>> {
    Ok(conn
        .query_row(
            &format!("SELECT {USER_COLUMNS} FROM users u WHERE u.id = ?1"),
            [id],
            user_from,
        )
        .optional()?)
}

/// The account an address belongs to, whatever its case.
pub fn user_by_email(conn: &Connection, email: &str) -> Result<Option<User>> {
    Ok(conn
        .query_row(
            &format!("SELECT {USER_COLUMNS} FROM users u WHERE u.email_key = ?1"),
            [rustine_net::rules::email_key(email)],
            user_from,
        )
        .optional()?)
}

pub fn credentials(conn: &Connection, id: i64) -> Result<Credentials> {
    Ok(conn.query_row(
        "SELECT password_hash, kdf, auth_verifier FROM users WHERE id = ?1",
        [id],
        |r| credentials_from(r, 0),
    )?)
}

/// The account takes proofs from now on: how its password is stretched
/// (`kdf`), the hash of its proof; its password's hash is replaced by one
/// that nothing matches.
pub fn set_proof(
    conn: &Connection,
    id: i64,
    kdf: &str,
    verifier: &str,
    scrambled: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE users SET kdf = ?2, auth_verifier = ?3, password_hash = ?4 WHERE id = ?1",
        params![id, kdf, verifier, scrambled],
    )?;
    Ok(())
}

pub fn set_state(conn: &Connection, id: i64, state: AccountState) -> Result<()> {
    conn.execute(
        "UPDATE users SET state = ?2, state_changed_at = ?3 WHERE id = ?1",
        params![id, state_str(state), now()],
    )?;
    Ok(())
}

/// Erases from what games told the settings a server never keeps
/// (`rustine_net::telemetry::UNKEPT`), which older games told: how many
/// reports had some.
pub fn forget_unkept_settings(conn: &Connection) -> Result<usize> {
    let mut forgotten = 0;
    for name in rustine_net::telemetry::UNKEPT {
        let path = format!("$.\"{name}\"");
        forgotten += conn.execute(
            "UPDATE telemetry SET settings = json_remove(settings, ?1)
             WHERE settings IS NOT NULL AND json_valid(settings)
               AND json_type(settings, ?1) IS NOT NULL",
            [&path],
        )?;
    }
    Ok(forgotten)
}

/// An account's vault, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultRow {
    pub version: u32,
    pub by_password: Vec<u8>,
    pub by_recovery: Vec<u8>,
    pub locked: bool,
    pub created_at: i64,
}

pub fn vault(conn: &Connection, user_id: i64) -> Result<Option<VaultRow>> {
    Ok(conn
        .query_row(
            "SELECT version, by_password, by_recovery, locked, created_at
             FROM vaults WHERE user_id = ?1",
            [user_id],
            |r| {
                Ok(VaultRow {
                    version: r.get(0)?,
                    by_password: r.get(1)?,
                    by_recovery: r.get(2)?,
                    locked: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        )
        .optional()?)
}

/// Makes the account's vault; false when it has one already.
pub fn create_vault(
    conn: &Connection,
    user_id: i64,
    version: u32,
    by_password: &[u8],
    by_recovery: &[u8],
    now: i64,
) -> Result<bool> {
    Ok(conn.execute(
        "INSERT INTO vaults (user_id, version, by_password, by_recovery, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5) ON CONFLICT (user_id) DO NOTHING",
        params![user_id, version, by_password, by_recovery, now],
    )? == 1)
}

/// The data key wrapped by the password's key, which opens the vault
/// again; false when there is no vault.
pub fn rewrap_vault(conn: &Connection, user_id: i64, by_password: &[u8], now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE vaults SET by_password = ?2, locked = 0, updated_at = ?3 WHERE user_id = ?1",
        params![user_id, by_password, now],
    )? == 1)
}

/// The data key wrapped by a new recovery key.
pub fn set_recovery(conn: &Connection, user_id: i64, by_recovery: &[u8], now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE vaults SET by_recovery = ?2, updated_at = ?3 WHERE user_id = ?1",
        params![user_id, by_recovery, now],
    )? == 1)
}

/// The password no longer opens the vault: true when it was open.
pub fn lock_vault(conn: &Connection, user_id: i64, now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE vaults SET locked = 1, updated_at = ?2 WHERE user_id = ?1 AND locked = 0",
        params![user_id, now],
    )? == 1)
}

/// The vault and what it held; false when there was none.
pub fn delete_vault(conn: &Connection, user_id: i64) -> Result<bool> {
    conn.execute("DELETE FROM vault_items WHERE user_id = ?1", [user_id])?;
    Ok(conn.execute("DELETE FROM vaults WHERE user_id = ?1", [user_id])? == 1)
}

/// An item of a vault, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRow {
    pub kind: String,
    pub revision: i64,
    pub envelope: Vec<u8>,
    pub updated_at: i64,
}

fn item_from(r: &Row<'_>) -> rusqlite::Result<ItemRow> {
    Ok(ItemRow {
        kind: r.get(0)?,
        revision: r.get(1)?,
        envelope: r.get(2)?,
        updated_at: r.get(3)?,
    })
}

pub fn vault_items(conn: &Connection, user_id: i64) -> Result<Vec<ItemRow>> {
    let mut stmt = conn.prepare(
        "SELECT kind, revision, envelope, updated_at FROM vault_items
         WHERE user_id = ?1 ORDER BY kind",
    )?;
    let rows = stmt.query_map([user_id], item_from)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What putting an item came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Put {
    Kept(ItemRow),
    /// Not the revision it said it replaced: the one kept.
    Stale(Option<ItemRow>),
    /// The account keeps as many as it may.
    Full,
}

/// Keeps `envelope` as the account's `kind`, if `revision` is the one it
/// has (0: none).
pub fn put_item(
    conn: &Connection,
    user_id: i64,
    kind: &str,
    revision: i64,
    envelope: &[u8],
    max_items: usize,
    now: i64,
) -> Result<Put> {
    let current = conn
        .query_row(
            "SELECT kind, revision, envelope, updated_at FROM vault_items
             WHERE user_id = ?1 AND kind = ?2",
            params![user_id, kind],
            item_from,
        )
        .optional()?;
    let had = current.as_ref().map_or(0, |item| item.revision);
    if had != revision {
        return Ok(Put::Stale(current));
    }
    if current.is_none() {
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM vault_items WHERE user_id = ?1",
            [user_id],
            |r| r.get(0),
        )?;
        if count as usize >= max_items {
            return Ok(Put::Full);
        }
    }
    let item = ItemRow {
        kind: kind.to_string(),
        revision: revision + 1,
        envelope: envelope.to_vec(),
        updated_at: now,
    };
    conn.execute(
        "INSERT INTO vault_items (user_id, kind, revision, envelope, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (user_id, kind) DO UPDATE SET
             revision = excluded.revision, envelope = excluded.envelope,
             updated_at = excluded.updated_at",
        params![user_id, kind, item.revision, item.envelope, now],
    )?;
    Ok(Put::Kept(item))
}

/// The account takes this password (its hash) again, not proofs.
pub fn set_password(conn: &Connection, id: i64, password_hash: &str) -> Result<()> {
    conn.execute(
        "UPDATE users SET password_hash = ?2, kdf = NULL, auth_verifier = NULL WHERE id = ?1",
        params![id, password_hash],
    )?;
    Ok(())
}

pub fn set_display_name(conn: &Connection, id: i64, display_name: &str) -> Result<()> {
    conn.execute(
        "UPDATE users SET display_name = ?2 WHERE id = ?1",
        params![id, display_name],
    )?;
    Ok(())
}

/// The name others see, chosen by the user at `now`: not again before
/// `RENAME_DAYS`.
pub fn rename(conn: &Connection, id: i64, display_name: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET display_name = ?2, named_at = ?3 WHERE id = ?1",
        params![id, display_name, now],
    )?;
    Ok(())
}

/// A user's first and last names.
pub fn set_names(conn: &Connection, id: i64, first: &str, last: &str) -> Result<()> {
    conn.execute(
        "UPDATE users SET first_name = ?2, last_name = ?3 WHERE id = ?1",
        params![id, first, last],
    )?;
    Ok(())
}

/// Where a user rides; none, they no longer say.
pub fn set_region(conn: &Connection, id: i64, region: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE users SET region = ?2 WHERE id = ?1",
        params![id, region],
    )?;
    Ok(())
}

/// The year a user was born; none, they no longer say.
pub fn set_birth_year(conn: &Connection, id: i64, year: Option<u16>) -> Result<()> {
    conn.execute(
        "UPDATE users SET birth_year = ?2 WHERE id = ?1",
        params![id, year],
    )?;
    Ok(())
}

/// A user's sex; none, they no longer say.
pub fn set_sex(conn: &Connection, id: i64, sex: Option<&str>) -> Result<()> {
    conn.execute("UPDATE users SET sex = ?2 WHERE id = ?1", params![id, sex])?;
    Ok(())
}

/// A user's page at Strava; none, they no longer say.
pub fn set_strava_url(conn: &Connection, id: i64, url: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE users SET strava_url = ?2 WHERE id = ?1",
        params![id, url],
    )?;
    Ok(())
}

/// A user's picture, from `now`.
pub fn put_avatar(conn: &Connection, id: i64, png: &[u8], now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO avatars (user_id, png, at) VALUES (?1, ?2, ?3) \
         ON CONFLICT(user_id) DO UPDATE SET png = excluded.png, at = excluded.at",
        params![id, png, now],
    )?;
    Ok(())
}

/// Takes a user's picture away: whether there was one.
pub fn delete_avatar(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM avatars WHERE user_id = ?1", [id])? > 0)
}

/// An active rider's picture, by their user name.
pub fn avatar_of(conn: &Connection, username: &str) -> Result<Option<Vec<u8>>> {
    Ok(conn
        .query_row(
            "SELECT a.png FROM avatars a JOIN users u ON u.id = a.user_id \
             WHERE u.username = ?1 AND u.state = 'active'",
            [username],
            |r| r.get(0),
        )
        .optional()?)
}

/// An active rider as members see them on their card.
pub fn rider_card(conn: &Connection, username: &str) -> Result<Option<RiderCard>> {
    Ok(conn
        .query_row(
            "SELECT u.username, u.display_name, u.country, u.region, u.strava_url, \
                 (SELECT at FROM avatars WHERE user_id = u.id) \
             FROM users u WHERE u.username = ?1 AND u.state = 'active'",
            [username],
            |r| {
                Ok(RiderCard {
                    rider: rider_from(r, 0)?,
                    region: r.get(3)?,
                    strava_url: r.get(4)?,
                    avatar: r.get(5)?,
                })
            },
        )
        .optional()?)
}

/// The country a user says they are from; none, they no longer say.
pub fn set_country(conn: &Connection, id: i64, country: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE users SET country = ?2 WHERE id = ?1",
        params![id, country],
    )?;
    Ok(())
}

/// Remembers the language to write to a user in.
pub fn set_lang(conn: &Connection, id: i64, lang: Lang) -> Result<()> {
    conn.execute(
        "UPDATE users SET lang = ?2 WHERE id = ?1",
        params![id, lang.code()],
    )?;
    Ok(())
}

/// The language to write to a user in, if they said one.
pub fn lang_of(conn: &Connection, id: i64) -> Result<Option<Lang>> {
    let code = conn
        .query_row("SELECT lang FROM users WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .flatten();
    Ok(lang_from(code))
}

pub fn set_appearance(conn: &Connection, id: i64, appearance: &Appearance) -> Result<()> {
    conn.execute(
        "UPDATE users SET appearance = ?2 WHERE id = ?1",
        params![id, serde_json::to_string(appearance)?],
    )?;
    Ok(())
}

pub fn set_email(conn: &Connection, id: i64, email: &str) -> Result<()> {
    conn.execute(
        "UPDATE users SET email = ?2, email_key = ?3 WHERE id = ?1",
        params![id, email, rustine_net::rules::email_key(email)],
    )?;
    Ok(())
}

/// Removes the account, with its sessions and tokens.
pub fn delete_user(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM users WHERE id = ?1", [id])?;
    Ok(())
}

/// A rider as other riders see them, from `u.username, u.display_name,
/// u.country` at `first`.
fn rider_from(row: &Row<'_>, first: usize) -> rusqlite::Result<Rider> {
    Ok(Rider {
        username: row.get(first)?,
        display_name: row.get(first + 1)?,
        country: row.get(first + 2)?,
    })
}

/// The id of an active account, from its user name.
pub fn active_user_id(conn: &Connection, username: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM users WHERE username = ?1 AND state = 'active'",
            [username],
            |r| r.get(0),
        )
        .optional()?)
}

/// Who a rider follows and who follows them, and what waits for a yes:
/// active accounts only, by name.
pub fn circle(conn: &Connection, user_id: i64) -> Result<Circle> {
    let list = |side: &str, other: &str, accepted: bool| -> Result<Vec<Rider>> {
        let mut query = conn.prepare(&format!(
            "SELECT u.username, u.display_name, u.country FROM follows f \
             JOIN users u ON u.id = f.{other} AND u.state = 'active' \
             WHERE f.{side} = ?1 AND f.accepted = ?2 \
             ORDER BY u.display_name COLLATE NOCASE, u.username"
        ))?;
        let rows = query.query_map(params![user_id, accepted], |r| rider_from(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    Ok(Circle {
        following: list("follower_id", "followed_id", true)?,
        asked: list("follower_id", "followed_id", false)?,
        followers: list("followed_id", "follower_id", true)?,
        requests: list("followed_id", "follower_id", false)?,
    })
}

/// LIKE's own characters, taken as they are.
fn like_escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// The active riders whose user name starts with `typed`, or whose name
/// holds it, but the one who searches; with where they stand with them.
pub fn search_riders(
    conn: &Connection,
    user_id: i64,
    typed: &str,
    limit: usize,
) -> Result<Vec<Found>> {
    let typed = like_escaped(typed);
    let mut query = conn.prepare(
        "SELECT u.username, u.display_name, u.country, \
             (SELECT accepted FROM follows WHERE follower_id = ?1 AND followed_id = u.id), \
             EXISTS(SELECT 1 FROM follows WHERE follower_id = u.id AND followed_id = ?1) \
         FROM users u \
         WHERE u.state = 'active' AND u.id <> ?1 \
             AND (u.username LIKE ?2 ESCAPE '\\' OR u.display_name LIKE ?3 ESCAPE '\\') \
         ORDER BY u.display_name COLLATE NOCASE, u.username LIMIT ?4",
    )?;
    let rows = query.query_map(
        params![
            user_id,
            format!("{typed}%"),
            format!("%{typed}%"),
            limit as i64
        ],
        |r| {
            Ok(Found {
                rider: rider_from(r, 0)?,
                relation: match r.get::<_, Option<bool>>(3)? {
                    None => Relation::None,
                    Some(false) => Relation::Asked,
                    Some(true) => Relation::Following,
                },
                follows_you: r.get(4)?,
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How many riders a rider follows or asked to.
pub fn count_following(conn: &Connection, user_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM follows WHERE follower_id = ?1",
        [user_id],
        |r| r.get(0),
    )?)
}

/// A rider asks to follow another; asking again changes nothing. Whether
/// it is new.
pub fn ask_to_follow(conn: &Connection, follower: i64, followed: i64, now: i64) -> Result<bool> {
    Ok(conn.execute(
        "INSERT OR IGNORE INTO follows (follower_id, followed_id, asked_at) VALUES (?1, ?2, ?3)",
        params![follower, followed, now],
    )? > 0)
}

/// A rider no longer follows another, or takes back their asking.
pub fn stop_following(conn: &Connection, follower: i64, followed: i64) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM follows WHERE follower_id = ?1 AND followed_id = ?2",
        params![follower, followed],
    )? > 0)
}

/// A rider says yes to who asked to follow them: none when nobody had,
/// else whether the yes is new.
pub fn accept_follower(conn: &Connection, followed: i64, follower: i64) -> Result<Option<bool>> {
    let accepted: Option<bool> = conn
        .query_row(
            "SELECT accepted FROM follows WHERE follower_id = ?1 AND followed_id = ?2",
            params![follower, followed],
            |r| r.get(0),
        )
        .optional()?;
    if accepted == Some(false) {
        conn.execute(
            "UPDATE follows SET accepted = 1 WHERE follower_id = ?1 AND followed_id = ?2",
            params![follower, followed],
        )?;
    }
    Ok(accepted.map(|was| !was))
}

/// A rider follows another who asked to follow them, at once: their
/// yes is the asking. Whether it is new (a request of theirs to that one
/// waiting is now said yes to).
pub fn follow_back(conn: &Connection, follower: i64, followed: i64, now: i64) -> Result<bool> {
    let accepted: Option<bool> = conn
        .query_row(
            "SELECT accepted FROM follows WHERE follower_id = ?1 AND followed_id = ?2",
            params![follower, followed],
            |r| r.get(0),
        )
        .optional()?;
    match accepted {
        Some(true) => Ok(false),
        Some(false) => {
            conn.execute(
                "UPDATE follows SET accepted = 1 WHERE follower_id = ?1 AND followed_id = ?2",
                params![follower, followed],
            )?;
            Ok(true)
        }
        None => {
            conn.execute(
                "INSERT INTO follows (follower_id, followed_id, asked_at, accepted) VALUES (?1, ?2, ?3, 1)",
                params![follower, followed, now],
            )?;
            Ok(true)
        }
    }
}

/// What a rider is told of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    Asked,
    Accepted,
    Bravo,
    /// A first place on a route's board taken (kept in `firsts_lost`,
    /// never in `notices`).
    FirstLost,
}

impl Told {
    fn as_str(self) -> &'static str {
        match self {
            Self::Asked => "asked",
            Self::Accepted => "accepted",
            Self::Bravo => "bravo",
            Self::FirstLost => "first_lost",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "asked" => Some(Self::Asked),
            "accepted" => Some(Self::Accepted),
            "bravo" => Some(Self::Bravo),
            _ => None,
        }
    }
}

/// Tells `user_id` of what `from_id` did (about the ride `activity_id`);
/// once: what was taken back and is done again is the same notice, seen
/// and mailed as it was.
pub fn tell(
    conn: &Connection,
    user_id: i64,
    kind: Told,
    from_id: i64,
    activity_id: Option<i64>,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO notices (user_id, kind, from_id, activity_id, created_at, mailed, pushed) \
         VALUES (?1, ?2, ?3, ?4, ?5, 0, 0)",
        params![user_id, kind.as_str(), from_id, activity_id, now],
    )?;
    conn.execute(
        "UPDATE notices SET gone = 0 WHERE user_id = ?1 AND kind = ?2 AND from_id = ?3 \
         AND IFNULL(activity_id, 0) = IFNULL(?4, 0) AND gone",
        params![user_id, kind.as_str(), from_id, activity_id],
    )?;
    Ok(())
}

/// What was taken back is no longer told, nor mailed; it is kept, gone,
/// for the day it is done again.
pub fn untell(
    conn: &Connection,
    user_id: i64,
    kind: Told,
    from_id: i64,
    activity_id: Option<i64>,
) -> Result<()> {
    conn.execute(
        "UPDATE notices SET gone = 1 WHERE user_id = ?1 AND kind = ?2 AND from_id = ?3 \
         AND IFNULL(activity_id, 0) = IFNULL(?4, 0)",
        params![user_id, kind.as_str(), from_id, activity_id],
    )?;
    Ok(())
}

/// A notice that is still to be mailed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmailed {
    pub id: i64,
    /// Who is told.
    pub user_id: i64,
    pub kind: Told,
    /// Who did it: their user name and their name, and whether they are
    /// still an active rider.
    pub from_username: String,
    pub from_name: String,
    pub from_active: bool,
    /// The ride's title, for a bravo; the route's name, for a first
    /// place lost.
    pub ride: Option<String>,
    pub at: i64,
    pub seen: bool,
}

/// The notices still to be mailed, of every rider, rider by rider, the
/// oldest first.
pub fn unmailed_notices(conn: &Connection) -> Result<Vec<Unmailed>> {
    let mut query = conn.prepare(
        "SELECT n.id, n.user_id, n.kind, u.username, u.display_name, u.state = 'active', \
             a.title, n.created_at, n.seen \
         FROM notices n JOIN users u ON u.id = n.from_id \
         LEFT JOIN activities a ON a.id = n.activity_id \
         WHERE n.mailed = 0 AND n.gone = 0 ORDER BY n.user_id, n.id",
    )?;
    let rows = query.query_map([], |r| {
        // The table takes no other kind.
        let Some(kind) = Told::parse(&r.get::<_, String>(2)?) else {
            return Ok(None);
        };
        Ok(Some(Unmailed {
            id: r.get(0)?,
            user_id: r.get(1)?,
            kind,
            from_username: r.get(3)?,
            from_name: r.get(4)?,
            from_active: r.get(5)?,
            ride: r.get(6)?,
            at: r.get(7)?,
            seen: r.get(8)?,
        }))
    })?;
    let mut unmailed: Vec<Unmailed> = rows
        .filter_map(Result::transpose)
        .collect::<rusqlite::Result<_>>()?;
    // The first places lost, their numbers below zero.
    let mut query = conn.prepare(
        "SELECT f.id, f.user_id, u.username, u.display_name, u.state = 'active', f.route, \
             f.created_at, f.seen \
         FROM firsts_lost f JOIN users u ON u.id = f.from_id WHERE f.mailed = 0",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Unmailed {
            id: -r.get::<_, i64>(0)?,
            user_id: r.get(1)?,
            kind: Told::FirstLost,
            from_username: r.get(2)?,
            from_name: r.get(3)?,
            from_active: r.get(4)?,
            ride: r.get(5)?,
            at: r.get(6)?,
            seen: r.get(7)?,
        })
    })?;
    for row in rows {
        unmailed.push(row?);
    }
    unmailed.sort_by_key(|notice| (notice.user_id, notice.at, notice.id));
    Ok(unmailed)
}

/// Nothing is left to mail of these notices (a first place lost's number
/// below zero).
pub fn mark_mailed(conn: &Connection, ids: &[i64]) -> Result<()> {
    let mut notice = conn.prepare("UPDATE notices SET mailed = 1 WHERE id = ?1")?;
    let mut first = conn.prepare("UPDATE firsts_lost SET mailed = 1 WHERE id = ?1")?;
    for id in ids {
        if *id < 0 {
            first.execute([-id])?;
        } else {
            notice.execute([id])?;
        }
    }
    Ok(())
}

/// Tells `user_id` that `from_id`'s ride `activity_id` took their first
/// place on the route `route`.
pub fn first_lost(
    conn: &Connection,
    user_id: i64,
    from_id: i64,
    activity_id: i64,
    route: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO firsts_lost (user_id, from_id, activity_id, route, created_at, pushed) \
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![user_id, from_id, activity_id, route, now],
    )?;
    Ok(())
}

/// Who holds a route's first place: over the last 90 days and since the
/// beginning, an active rider each, as its board ranks them.
pub fn leaders(conn: &Connection, room: &str, now: i64) -> Result<[Option<i64>; 2]> {
    let leader = |since: i64| -> Result<Option<i64>> {
        Ok(conn
            .query_row(
                &format!(
                    "SELECT a.user_id FROM activities a \
                     JOIN users u ON u.id = a.user_id AND u.state = 'active' \
                     WHERE a.room = ?1 AND a.best_s IS NOT NULL AND a.started_at >= ?2 \
                     GROUP BY a.user_id ORDER BY MIN({LAP_KEY}), a.started_at, u.username \
                     LIMIT 1"
                ),
                params![room, since],
                |r| r.get(0),
            )
            .optional()?)
    };
    Ok([leader(now - RECENT_DAYS * 86_400)?, leader(i64::MIN)?])
}

/// What all the members rode, added up.
pub fn stats(conn: &Connection) -> Result<ServerStats> {
    let members = conn.query_row(
        "SELECT COUNT(*) FROM users WHERE state = 'active'",
        [],
        |r| r.get(0),
    )?;
    let (rides, distance_m, climb_m, moving_s): (u32, f64, f64, i64) = conn.query_row(
        "SELECT COUNT(*), IFNULL(SUM(distance_m), 0), IFNULL(SUM(climb_m), 0), \
             IFNULL(SUM(moving_s), 0) FROM activities",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    // The work and the turns of the pedals are real legs': a trainer's
    // rides only. A ride whose turns were never counted (kept before, and
    // sealed since) has its mean cadence over the time it moved.
    let (energy_kj, pedal_turns): (i64, i64) = conn.query_row(
        "SELECT IFNULL(SUM(energy_kj), 0), \
             IFNULL(SUM(IFNULL(pedal_turns, IFNULL(avg_cadence_rpm, 0) * moving_s / 60)), 0) \
         FROM activities WHERE source = 'trainer'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(ServerStats {
        members,
        rides,
        distance_m,
        climb_m,
        moving_s: moving_s.max(0) as u64,
        energy_kj: energy_kj.max(0) as u64,
        pedal_turns: pedal_turns.max(0) as u64,
    })
}

/// The rides whose turns of the pedals are not counted yet and whose
/// seconds the server still reads (kept as they came, or sealed with a
/// copy still waiting for Strava): their samples, compressed.
pub fn uncounted_turns(conn: &Connection, limit: i64) -> Result<Vec<(i64, Vec<u8>)>> {
    let mut query = conn.prepare(
        "SELECT a.id, CASE WHEN s.format = ?1 THEN s.data ELSE c.data END \
         FROM activities a \
         JOIN activity_samples s ON s.activity_id = a.id \
         LEFT JOIN clear_samples c ON c.activity_id = a.id \
         WHERE a.pedal_turns IS NULL AND (s.format = ?1 OR c.data IS NOT NULL) \
         ORDER BY a.id LIMIT ?2",
    )?;
    let rows = query.query_map(params![SAMPLES_ZLIB_JSON, limit], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The trainer's rides whose peak of power is not worked out yet and
/// whose seconds the server still reads (kept as they came, or sealed with
/// a copy still waiting for Strava): their samples, compressed.
pub fn unpeaked_rides(conn: &Connection, limit: i64) -> Result<Vec<(i64, Vec<u8>)>> {
    let mut query = conn.prepare(
        "SELECT a.id, CASE WHEN s.format = ?1 THEN s.data ELSE c.data END \
         FROM activities a \
         JOIN activity_samples s ON s.activity_id = a.id \
         LEFT JOIN clear_samples c ON c.activity_id = a.id \
         WHERE a.peak_w IS NULL AND a.source = 'trainer' AND (s.format = ?1 OR c.data IS NOT NULL) \
         ORDER BY a.id LIMIT ?2",
    )?;
    let rows = query.query_map(params![SAMPLES_ZLIB_JSON, limit], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps a ride's peak of power; 0 for one without, or whose seconds do
/// not read: not read again.
pub fn set_peak(conn: &Connection, id: i64, peak_w: Option<u16>) -> Result<()> {
    conn.execute(
        "UPDATE activities SET peak_w = ?2 WHERE id = ?1",
        params![id, peak_w.unwrap_or(0)],
    )?;
    Ok(())
}

/// Keeps the turns of the pedals counted in a ride; `None` for one whose
/// seconds do not read: what its mean cadence says, and not read again.
pub fn set_pedal_turns(conn: &Connection, id: i64, turns: Option<u32>) -> Result<()> {
    conn.execute(
        "UPDATE activities \
         SET pedal_turns = IFNULL(?2, IFNULL(avg_cadence_rpm, 0) * moving_s / 60) WHERE id = ?1",
        params![id, turns],
    )?;
    Ok(())
}

/// What a rider is told of, the latest first: of active riders only.
pub fn notices(conn: &Connection, user_id: i64, limit: i64) -> Result<Notices> {
    let mut query = conn.prepare(
        "SELECT n.id, n.kind, u.username, u.display_name, u.country, n.activity_id, a.title, \
             n.created_at, n.seen \
         FROM notices n JOIN users u ON u.id = n.from_id AND u.state = 'active' \
         LEFT JOIN activities a ON a.id = n.activity_id \
         WHERE n.user_id = ?1 AND NOT n.gone ORDER BY n.id DESC LIMIT ?2",
    )?;
    let rows = query.query_map(params![user_id, limit], |r| {
        let ride: Option<i64> = r.get(5)?;
        let title: Option<String> = r.get(6)?;
        Ok(Notice {
            id: r.get(0)?,
            kind: match r.get::<_, String>(1)?.as_str() {
                "asked" => NoticeKind::Asked,
                "accepted" => NoticeKind::Accepted,
                "bravo" => NoticeKind::Bravo,
                _ => NoticeKind::Unknown,
            },
            rider: rider_from(r, 2)?,
            ride: ride.zip(title),
            route: None,
            at: r.get(7)?,
            seen: r.get(8)?,
        })
    })?;
    let mut notices: Vec<Notice> = rows.collect::<rusqlite::Result<_>>()?;
    // The first places lost, their numbers below zero.
    let mut query = conn.prepare(
        "SELECT f.id, u.username, u.display_name, u.country, f.route, f.created_at, f.seen \
         FROM firsts_lost f JOIN users u ON u.id = f.from_id AND u.state = 'active' \
         WHERE f.user_id = ?1 ORDER BY f.id DESC LIMIT ?2",
    )?;
    let rows = query.query_map(params![user_id, limit], |r| {
        Ok(Notice {
            id: -r.get::<_, i64>(0)?,
            kind: NoticeKind::FirstLost,
            rider: rider_from(r, 1)?,
            ride: None,
            route: r.get(4)?,
            at: r.get(5)?,
            seen: r.get(6)?,
        })
    })?;
    for row in rows {
        notices.push(row?);
    }
    notices.sort_by_key(|notice| std::cmp::Reverse((notice.at, notice.id)));
    notices.truncate(usize::try_from(limit).unwrap_or(0));
    let unseen: u32 = conn.query_row(
        "SELECT COUNT(*) FROM notices n JOIN users u ON u.id = n.from_id AND u.state = 'active' \
         WHERE n.user_id = ?1 AND NOT n.seen AND NOT n.gone",
        [user_id],
        |r| r.get(0),
    )?;
    let firsts: u32 = conn.query_row(
        "SELECT COUNT(*) FROM firsts_lost f JOIN users u ON u.id = f.from_id AND u.state = 'active' \
         WHERE f.user_id = ?1 AND NOT f.seen",
        [user_id],
        |r| r.get(0),
    )?;
    Ok(Notices {
        unseen: unseen + firsts,
        notices,
    })
}

/// What `from_id` did, of this kind, is seen by `user_id`: no longer to
/// be mailed.
pub fn see_notice(conn: &Connection, user_id: i64, kind: Told, from_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE notices SET seen = 1, mailed = 1 \
         WHERE user_id = ?1 AND kind = ?2 AND from_id = ?3 AND NOT gone",
        params![user_id, kind.as_str(), from_id],
    )?;
    Ok(())
}

/// Everything a rider is told of is seen: none of it is to be mailed.
/// What is taken back was not seen.
pub fn see_notices(conn: &Connection, user_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE notices SET seen = 1, mailed = 1 WHERE user_id = ?1 AND NOT seen AND NOT gone",
        [user_id],
    )?;
    conn.execute(
        "UPDATE firsts_lost SET seen = 1, mailed = 1 WHERE user_id = ?1 AND NOT seen",
        [user_id],
    )?;
    Ok(())
}

/// Of what a rider is told by mail.
pub fn mail_settings(conn: &Connection, user_id: i64) -> Result<MailSettings> {
    Ok(conn.query_row(
        "SELECT mail_follows, mail_bravos, mail_news, mail_firsts FROM users WHERE id = ?1",
        [user_id],
        |r| {
            Ok(MailSettings {
                follows: r.get(0)?,
                bravos: r.get(1)?,
                news: Some(r.get(2)?),
                firsts: Some(r.get(3)?),
            })
        },
    )?)
}

pub fn set_mail_settings(conn: &Connection, user_id: i64, change: MailChange) -> Result<()> {
    if let Some(follows) = change.follows {
        conn.execute(
            "UPDATE users SET mail_follows = ?2 WHERE id = ?1",
            params![user_id, follows],
        )?;
    }
    if let Some(bravos) = change.bravos {
        conn.execute(
            "UPDATE users SET mail_bravos = ?2 WHERE id = ?1",
            params![user_id, bravos],
        )?;
    }
    if let Some(news) = change.news {
        conn.execute(
            "UPDATE users SET mail_news = ?2 WHERE id = ?1",
            params![user_id, news],
        )?;
    }
    if let Some(firsts) = change.firsts {
        conn.execute(
            "UPDATE users SET mail_firsts = ?2 WHERE id = ?1",
            params![user_id, firsts],
        )?;
    }
    Ok(())
}

/// A phone subscribed to its rider's notifications
/// (`rustine_net::push`): where its push service takes them, and what
/// they are encrypted with.
#[derive(Clone, PartialEq, Eq)]
pub struct Subscription {
    pub id: i64,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subscription")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Subscribes a phone of `user_id`. An address is one phone's: subscribed
/// again, or by another account on that phone, it is this account's from
/// now on. A few phones an account: the oldest go.
pub fn push_subscribe(
    conn: &Connection,
    user_id: i64,
    new: &NewSubscription,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth, device, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
         ON CONFLICT(endpoint) DO UPDATE SET user_id = excluded.user_id, \
             p256dh = excluded.p256dh, auth = excluded.auth, device = excluded.device",
        params![user_id, new.endpoint, new.p256dh, new.auth, new.device, now],
    )?;
    conn.execute(
        "DELETE FROM push_subscriptions WHERE user_id = ?1 AND id NOT IN \
         (SELECT id FROM push_subscriptions WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2)",
        params![user_id, rustine_net::push::PHONES as i64],
    )?;
    Ok(())
}

/// A phone of `user_id` subscribes no more.
pub fn push_unsubscribe(conn: &Connection, user_id: i64, endpoint: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM push_subscriptions WHERE user_id = ?1 AND endpoint = ?2",
        params![user_id, endpoint],
    )?;
    Ok(())
}

/// A subscription its push service knows no more.
pub fn push_gone(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM push_subscriptions WHERE id = ?1", [id])?;
    Ok(())
}

/// A subscription that took a notification, now.
pub fn push_used(conn: &Connection, id: i64, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE push_subscriptions SET used_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    Ok(())
}

/// The phones of a rider.
pub fn push_subscriptions(conn: &Connection, user_id: i64) -> Result<Vec<Subscription>> {
    let mut query = conn.prepare(
        "SELECT id, endpoint, p256dh, auth FROM push_subscriptions WHERE user_id = ?1 ORDER BY id",
    )?;
    let rows = query.query_map([user_id], |r| {
        Ok(Subscription {
            id: r.get(0)?,
            endpoint: r.get(1)?,
            p256dh: r.get(2)?,
            auth: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn push_settings(conn: &Connection, user_id: i64) -> Result<PushSettings> {
    Ok(conn.query_row(
        "SELECT push_follows, push_bravos, push_firsts, push_riding, push_meetups, \
             (SELECT COUNT(*) FROM push_subscriptions s WHERE s.user_id = users.id) \
         FROM users WHERE id = ?1",
        [user_id],
        |r| {
            Ok(PushSettings {
                follows: r.get(0)?,
                bravos: r.get(1)?,
                firsts: r.get(2)?,
                riding: r.get(3)?,
                meetups: r.get(4)?,
                phones: r.get(5)?,
            })
        },
    )?)
}

pub fn set_push_settings(conn: &Connection, user_id: i64, change: PushChange) -> Result<()> {
    let kinds = [
        ("push_follows", change.follows),
        ("push_bravos", change.bravos),
        ("push_firsts", change.firsts),
        ("push_riding", change.riding),
        ("push_meetups", change.meetups),
    ];
    for (column, on) in kinds {
        if let Some(on) = on {
            conn.execute(
                &format!("UPDATE users SET {column} = ?2 WHERE id = ?1"),
                params![user_id, on],
            )?;
        }
    }
    Ok(())
}

/// What is still to be pushed of what riders are told of, taken once:
/// each with whom to tell, where they have a phone subscribed and want
/// that kind, an active rider's doing, not taken back nor seen already.
/// Whatever becomes of it, none of it is pushed twice.
pub fn take_unpushed(conn: &Connection) -> Result<Vec<(i64, Notice)>> {
    let mut all = Vec::new();
    let mut query = conn.prepare(
        "SELECT n.user_id, n.id, n.kind, u.username, u.display_name, u.country, n.activity_id, \
             a.title, n.created_at \
         FROM notices n JOIN users u ON u.id = n.from_id AND u.state = 'active' \
         JOIN users t ON t.id = n.user_id AND t.state = 'active' \
         LEFT JOIN activities a ON a.id = n.activity_id \
         WHERE n.pushed = 0 AND NOT n.gone AND NOT n.seen \
           AND EXISTS (SELECT 1 FROM push_subscriptions s WHERE s.user_id = n.user_id) \
           AND CASE n.kind WHEN 'bravo' THEN t.push_bravos ELSE t.push_follows END \
         ORDER BY n.id",
    )?;
    let rows = query.query_map([], |r| {
        let ride: Option<i64> = r.get(6)?;
        let title: Option<String> = r.get(7)?;
        Ok((
            r.get::<_, i64>(0)?,
            Notice {
                id: r.get(1)?,
                kind: match r.get::<_, String>(2)?.as_str() {
                    "asked" => NoticeKind::Asked,
                    "accepted" => NoticeKind::Accepted,
                    "bravo" => NoticeKind::Bravo,
                    _ => NoticeKind::Unknown,
                },
                rider: rider_from(r, 3)?,
                ride: ride.zip(title),
                route: None,
                at: r.get(8)?,
                seen: false,
            },
        ))
    })?;
    for row in rows {
        all.push(row?);
    }
    let mut query = conn.prepare(
        "SELECT f.user_id, f.id, u.username, u.display_name, u.country, f.route, f.created_at \
         FROM firsts_lost f JOIN users u ON u.id = f.from_id AND u.state = 'active' \
         JOIN users t ON t.id = f.user_id AND t.state = 'active' AND t.push_firsts \
         WHERE f.pushed = 0 AND NOT f.seen \
           AND EXISTS (SELECT 1 FROM push_subscriptions s WHERE s.user_id = f.user_id) \
         ORDER BY f.id",
    )?;
    let rows = query.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            Notice {
                id: -r.get::<_, i64>(1)?,
                kind: NoticeKind::FirstLost,
                rider: rider_from(r, 2)?,
                ride: None,
                route: r.get(5)?,
                at: r.get(6)?,
                seen: false,
            },
        ))
    })?;
    for row in rows {
        all.push(row?);
    }
    conn.execute("UPDATE notices SET pushed = 1 WHERE pushed = 0", [])?;
    conn.execute("UPDATE firsts_lost SET pushed = 1 WHERE pushed = 0", [])?;
    Ok(all)
}

/// Who is told that `username` rides: who they accepted as followers,
/// active, wanting to hear of it and with a phone subscribed; and the
/// rider as those see them. None for a name that is no active rider's.
pub fn push_followers(conn: &Connection, username: &str) -> Result<Option<(Rider, Vec<i64>)>> {
    let rider = conn
        .query_row(
            "SELECT id, username, display_name, country FROM users \
             WHERE username = ?1 AND state = 'active'",
            [username],
            |r| Ok((r.get::<_, i64>(0)?, rider_from(r, 1)?)),
        )
        .optional()?;
    let Some((id, rider)) = rider else {
        return Ok(None);
    };
    let mut query = conn.prepare(
        "SELECT f.follower_id FROM follows f \
         JOIN users t ON t.id = f.follower_id AND t.state = 'active' AND t.push_riding \
         WHERE f.followed_id = ?1 AND f.accepted \
           AND EXISTS (SELECT 1 FROM push_subscriptions s WHERE s.user_id = f.follower_id)",
    )?;
    let followers = query
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some((rider, followers)))
}

/// The number of the active rider `username`, where `host_id` may ask
/// them along (`rustine_net::meetups`): one of them follows the other,
/// who said yes.
pub fn meetup_linked(conn: &Connection, host_id: i64, username: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT u.id FROM users u WHERE u.username = ?2 AND u.state = 'active' AND u.id <> ?1 \
             AND EXISTS (SELECT 1 FROM follows f WHERE f.accepted AND \
                 ((f.follower_id = ?1 AND f.followed_id = u.id) \
                  OR (f.follower_id = u.id AND f.followed_id = ?1)))",
            params![host_id, username],
            |r| r.get(0),
        )
        .optional()?)
}

/// How many meetups to come `host_id` hosts.
pub fn meetups_hosted(conn: &Connection, host_id: i64, now: i64) -> Result<usize> {
    let hosted: i64 = conn.query_row(
        "SELECT COUNT(*) FROM meetups WHERE host_id = ?1 AND NOT called_off AND starts_at > ?2",
        params![host_id, now],
        |r| r.get(0),
    )?;
    Ok(usize::try_from(hosted).unwrap_or(0))
}

/// Keeps a meetup of `host_id`, with those asked along: its number.
pub fn new_meetup(
    conn: &Connection,
    host_id: i64,
    new: &NewMeetup,
    guests: &[i64],
    now: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO meetups (host_id, title, route, room, starts_at, together, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            host_id,
            new.title,
            new.route,
            new.room,
            new.starts_at,
            new.together,
            now
        ],
    )?;
    let id = conn.last_insert_rowid();
    for guest in guests {
        conn.execute(
            "INSERT OR IGNORE INTO meetup_guests (meetup_id, user_id) VALUES (?1, ?2)",
            params![id, guest],
        )?;
    }
    Ok(id)
}

fn answer_from(text: &str) -> Answer {
    match text {
        "yes" => Answer::Yes,
        "no" => Answer::No,
        _ => Answer::Invited,
    }
}

/// The meetups `user_id` hosts or is asked along to, the soonest first:
/// those to come and those begun not long ago, not those called off;
/// `only`, that one alone.
pub fn meetups_of(
    conn: &Connection,
    user_id: i64,
    only: Option<i64>,
    now: i64,
) -> Result<Vec<Meetup>> {
    let mut query = conn.prepare(
        "SELECT m.id, h.username, h.display_name, h.country, m.title, m.route, m.room, \
             m.starts_at, m.together, m.host_id = ?1, \
             (SELECT g.answer FROM meetup_guests g WHERE g.meetup_id = m.id AND g.user_id = ?1) \
         FROM meetups m JOIN users h ON h.id = m.host_id AND h.state = 'active' \
         WHERE NOT m.called_off AND m.starts_at >= ?2 AND (?3 IS NULL OR m.id = ?3) \
           AND (m.host_id = ?1 OR EXISTS \
               (SELECT 1 FROM meetup_guests g WHERE g.meetup_id = m.id AND g.user_id = ?1)) \
         ORDER BY m.starts_at, m.id",
    )?;
    let rows = query.query_map(params![user_id, now - OPEN_FOR_S, only], |r| {
        let yours: bool = r.get(9)?;
        let answer: Option<String> = r.get(10)?;
        Ok(Meetup {
            id: r.get(0)?,
            host: rider_from(r, 1)?,
            title: r.get(4)?,
            route: r.get(5)?,
            room: r.get(6)?,
            starts_at: r.get(7)?,
            together: r.get(8)?,
            guests: Vec::new(),
            yours,
            answer: answer.as_deref().map(answer_from).filter(|_| !yours),
        })
    })?;
    let mut meetups: Vec<Meetup> = rows.collect::<rusqlite::Result<_>>()?;
    let mut guests = conn.prepare(
        "SELECT u.username, u.display_name, u.country, g.answer FROM meetup_guests g \
         JOIN users u ON u.id = g.user_id AND u.state = 'active' \
         WHERE g.meetup_id = ?1 ORDER BY u.display_name COLLATE NOCASE, u.username",
    )?;
    for meetup in &mut meetups {
        let rows = guests.query_map([meetup.id], |r| {
            Ok(Guest {
                rider: rider_from(r, 0)?,
                answer: answer_from(&r.get::<_, String>(3)?),
            })
        })?;
        meetup.guests = rows.collect::<rusqlite::Result<_>>()?;
    }
    Ok(meetups)
}

/// What `user_id` says of a meetup they are asked along to; whether they
/// are, and it is still to be answered.
pub fn answer_meetup(
    conn: &Connection,
    user_id: i64,
    id: i64,
    yes: bool,
    now: i64,
) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE meetup_guests SET answer = ?3 WHERE meetup_id = ?2 AND user_id = ?1 \
         AND EXISTS (SELECT 1 FROM meetups m WHERE m.id = ?2 AND NOT m.called_off \
             AND m.starts_at >= ?4)",
        params![
            user_id,
            id,
            if yes { "yes" } else { "no" },
            now - OPEN_FOR_S
        ],
    )?;
    Ok(changed > 0)
}

/// The host calls a meetup off; whether it was theirs to.
pub fn call_off_meetup(conn: &Connection, host_id: i64, id: i64) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE meetups SET called_off = 1 WHERE id = ?2 AND host_id = ?1 AND NOT called_off",
        params![host_id, id],
    )?;
    Ok(changed > 0)
}

/// Meetups long past are forgotten; how many.
pub fn forget_old_meetups(conn: &Connection, now: i64) -> Result<usize> {
    Ok(conn.execute(
        "DELETE FROM meetups WHERE starts_at < ?1",
        [now - 7 * 86_400],
    )?)
}

/// What riders' phones are to be told of meetups at `now`, taken once:
/// who is asked along, those that start soon (their host, and who said
/// yes), those called off (who did not say no). Only who wants to hear
/// of meetups and has a phone subscribed.
pub fn take_meetup_news(conn: &Connection, now: i64) -> Result<Vec<(i64, News, Brief)>> {
    const HEARS: &str = "t.state = 'active' AND t.push_meetups AND EXISTS \
        (SELECT 1 FROM push_subscriptions s WHERE s.user_id = t.id)";
    const BRIEF: &str =
        "m.id, h.username, h.display_name, h.country, m.title, m.route, m.starts_at";
    let brief = |r: &Row<'_>, first: usize| -> rusqlite::Result<Brief> {
        Ok(Brief {
            id: r.get(first)?,
            host: rider_from(r, first + 1)?,
            title: r.get(first + 4)?,
            route: r.get(first + 5)?,
            starts_at: r.get(first + 6)?,
        })
    };
    let mut all = Vec::new();
    // Asked along.
    let mut query = conn.prepare(&format!(
        "SELECT t.id, {BRIEF} FROM meetup_guests g \
         JOIN meetups m ON m.id = g.meetup_id AND NOT m.called_off AND m.starts_at > ?1 \
         JOIN users h ON h.id = m.host_id AND h.state = 'active' \
         JOIN users t ON t.id = g.user_id AND {HEARS} \
         WHERE g.told = 0 ORDER BY m.id"
    ))?;
    for row in query.query_map([now], |r| Ok((r.get::<_, i64>(0)?, brief(r, 1)?)))? {
        let (user, meetup) = row?;
        all.push((user, News::Invited, meetup));
    }
    conn.execute("UPDATE meetup_guests SET told = 1 WHERE told = 0", [])?;
    // Soon: the host, and who said yes.
    let mut query = conn.prepare(&format!(
        "SELECT t.id, {BRIEF} FROM meetups m \
         JOIN users h ON h.id = m.host_id AND h.state = 'active' \
         JOIN users t ON {HEARS} AND (t.id = m.host_id OR EXISTS \
             (SELECT 1 FROM meetup_guests g WHERE g.meetup_id = m.id AND g.user_id = t.id \
                 AND g.answer = 'yes')) \
         WHERE NOT m.called_off AND NOT m.reminded AND m.starts_at > ?1 AND m.starts_at <= ?2 \
         ORDER BY m.id"
    ))?;
    let rows = query.query_map(params![now, now + REMIND_BEFORE_S], |r| {
        Ok((r.get::<_, i64>(0)?, brief(r, 1)?))
    })?;
    for row in rows {
        let (user, meetup) = row?;
        all.push((user, News::Soon, meetup));
    }
    conn.execute(
        "UPDATE meetups SET reminded = 1 WHERE NOT reminded AND starts_at <= ?1",
        [now + REMIND_BEFORE_S],
    )?;
    // Called off: who was asked along and did not say no.
    let mut query = conn.prepare(&format!(
        "SELECT t.id, {BRIEF} FROM meetup_guests g \
         JOIN meetups m ON m.id = g.meetup_id AND m.called_off AND NOT m.told_off \
             AND m.starts_at > ?1 \
         JOIN users h ON h.id = m.host_id AND h.state = 'active' \
         JOIN users t ON t.id = g.user_id AND {HEARS} \
         WHERE g.answer <> 'no' AND g.told ORDER BY m.id"
    ))?;
    for row in query.query_map([now], |r| Ok((r.get::<_, i64>(0)?, brief(r, 1)?)))? {
        let (user, meetup) = row?;
        all.push((user, News::CalledOff, meetup));
    }
    conn.execute(
        "UPDATE meetups SET told_off = 1 WHERE called_off AND NOT told_off",
        [],
    )?;
    Ok(all)
}

/// The rides of those a rider follows, the latest first, with their
/// bravos.
pub fn feed(
    conn: &Connection,
    user_id: i64,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<FeedRide>> {
    let mut query = conn.prepare(
        "SELECT a.id, u.username, u.display_name, u.country, a.started_at, a.utc_offset_s, \
             a.title, a.route, a.country, a.source, a.moving_s, a.distance_m, a.climb_m, \
             a.avg_power_w, \
             (SELECT COUNT(*) FROM bravos b WHERE b.activity_id = a.id), \
             EXISTS(SELECT 1 FROM bravos b WHERE b.activity_id = a.id AND b.user_id = ?1) \
         FROM activities a \
         JOIN follows f ON f.followed_id = a.user_id AND f.follower_id = ?1 AND f.accepted \
         JOIN users u ON u.id = a.user_id AND u.state = 'active' \
         WHERE (?2 IS NULL OR a.started_at < ?2) \
         ORDER BY a.started_at DESC, a.id DESC LIMIT ?3",
    )?;
    let rows = query.query_map(params![user_id, before, limit], |r| {
        Ok(FeedRide {
            id: r.get(0)?,
            rider: rider_from(r, 1)?,
            started_at: r.get(4)?,
            utc_offset_s: r.get(5)?,
            title: r.get(6)?,
            route: r.get(7)?,
            country: r.get(8)?,
            source: Source::from_text(&r.get::<_, String>(9)?),
            moving_s: r.get(10)?,
            distance_m: r.get(11)?,
            climb_m: r.get(12)?,
            avg_power_w: r.get(13)?,
            bravos: Bravos {
                count: r.get(14)?,
                given: r.get(15)?,
                who: Vec::new(),
            },
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whose a ride is, and whether `user_id` may see it: theirs, or of an
/// active rider they follow.
pub fn ride_seen_by(conn: &Connection, user_id: i64, id: i64) -> Result<Option<(i64, bool)>> {
    Ok(conn
        .query_row(
            "SELECT a.user_id, a.user_id = ?1 OR EXISTS( \
                 SELECT 1 FROM follows f JOIN users u ON u.id = f.followed_id \
                 WHERE f.follower_id = ?1 AND f.followed_id = a.user_id AND f.accepted \
                     AND u.state = 'active') \
             FROM activities a WHERE a.id = ?2",
            params![user_id, id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// Gives a ride a bravo, or takes it back: whether that changed anything.
pub fn set_bravo(conn: &Connection, user_id: i64, id: i64, given: bool, now: i64) -> Result<bool> {
    let changed = if given {
        conn.execute(
            "INSERT OR IGNORE INTO bravos (activity_id, user_id, given_at) VALUES (?1, ?2, ?3)",
            params![id, user_id, now],
        )?
    } else {
        conn.execute(
            "DELETE FROM bravos WHERE activity_id = ?1 AND user_id = ?2",
            params![id, user_id],
        )?
    };
    Ok(changed > 0)
}

/// The bravos of a ride, as `user_id` sees them; with who gave them, the
/// latest first, when asked.
pub fn bravos(conn: &Connection, user_id: i64, id: i64, with_who: bool) -> Result<Bravos> {
    let (count, given) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(user_id = ?2), 0) FROM bravos WHERE activity_id = ?1",
        params![id, user_id],
        |r| Ok((r.get(0)?, r.get::<_, i64>(1)? > 0)),
    )?;
    let who = if with_who {
        let mut query = conn.prepare(
            "SELECT u.username, u.display_name, u.country FROM bravos b \
             JOIN users u ON u.id = b.user_id AND u.state = 'active' \
             WHERE b.activity_id = ?1 ORDER BY b.given_at DESC, u.username",
        )?;
        let rows = query.query_map([id], |r| rider_from(r, 0))?;
        rows.collect::<rusqlite::Result<_>>()?
    } else {
        Vec::new()
    };
    Ok(Bravos { count, given, who })
}

const ACTIVITY_COLUMNS: &str = "id, started_at, utc_offset_s, title, route, country, source, \
     elapsed_s, moving_s, distance_m, climb_m, avg_power_w, max_power_w, avg_heart_bpm, \
     max_heart_bpm, avg_cadence_rpm, energy_kj, has_position, state, remote_id, error, detail, \
     (SELECT COUNT(*) FROM bravos WHERE bravos.activity_id = activities.id), \
     (SELECT format FROM activity_samples WHERE activity_samples.activity_id = activities.id), \
     (SELECT result FROM session_results WHERE session_results.activity_id = activities.id)";
/// Where they are read from: a ride, and where it stands at Strava when it
/// was sent there. No column has the same name in both.
const ACTIVITY_TABLES: &str =
    "activities LEFT JOIN activity_exports ON activity_id = id AND service = 'strava'";

fn activity_from(row: &Row) -> rusqlite::Result<ActivitySummary> {
    Ok(ActivitySummary {
        id: row.get(0)?,
        started_at: row.get(1)?,
        utc_offset_s: row.get(2)?,
        title: row.get(3)?,
        route: row.get(4)?,
        country: row.get(5)?,
        source: Source::from_text(&row.get::<_, String>(6)?),
        elapsed_s: row.get(7)?,
        moving_s: row.get(8)?,
        distance_m: row.get(9)?,
        climb_m: row.get(10)?,
        avg_power_w: row.get(11)?,
        max_power_w: row.get(12)?,
        avg_heart_bpm: row.get(13)?,
        max_heart_bpm: row.get(14)?,
        avg_cadence_rpm: row.get(15)?,
        energy_kj: row.get(16)?,
        has_position: row.get(17)?,
        strava: export_from(row.get(18)?, row.get(19)?, row.get(20)?, row.get(21)?),
        bravos: row.get(22)?,
        sealed: row.get::<_, Option<i64>>(23)? == Some(SAMPLES_SEALED),
        session: row
            .get::<_, Option<String>>(24)?
            .and_then(|json| serde_json::from_str(&json).ok()),
    })
}

fn export_error_str(error: ExportError) -> &'static str {
    match error {
        ExportError::NotLinked => "not_linked",
        ExportError::Unauthorized => "unauthorized",
        ExportError::Refused => "refused",
        ExportError::Unreachable => "unreachable",
        ExportError::Unknown => "unknown",
    }
}

/// An export as the API tells it, from what its row holds.
fn export_from(
    state: Option<String>,
    remote_id: Option<i64>,
    error: Option<String>,
    detail: Option<String>,
) -> Option<Export> {
    let state = match state?.as_str() {
        "queued" => ExportState::Queued,
        "sent" => ExportState::Sent,
        "failed" => ExportState::Failed,
        _ => ExportState::Unknown,
    };
    let failed = state == ExportState::Failed;
    Some(Export {
        state,
        url: remote_id
            .filter(|_| state == ExportState::Sent)
            .map(crate::strava::activity_url),
        error: error.filter(|_| failed).map(|code| match code.as_str() {
            "not_linked" => ExportError::NotLinked,
            "unauthorized" => ExportError::Unauthorized,
            "refused" => ExportError::Refused,
            "unreachable" => ExportError::Unreachable,
            _ => ExportError::Unknown,
        }),
        detail: detail.filter(|_| failed),
    })
}

/// How the samples of a ride are kept: their JSON, zlib-compressed.
pub const SAMPLES_ZLIB_JSON: i64 = 1;
/// Sealed by the rider's game in their vault (`rustine_net::vault`): the
/// server cannot read them.
pub const SAMPLES_SEALED: i64 = 2;

/// How a ride's samples go in: as they came (compressed), or sealed, with
/// the SHA-256 of what was sealed, and a copy as they came for Strava.
pub enum Stored<'a> {
    Clear(&'a [u8]),
    Sealed {
        envelope: &'a [u8],
        digest: [u8; 32],
        for_strava: Option<&'a [u8]>,
    },
}

/// The ride a game already sent under this name, if it did.
pub fn activity_sent(
    conn: &Connection,
    user_id: i64,
    client_id: &str,
) -> Result<Option<ActivitySummary>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {ACTIVITY_COLUMNS} FROM {ACTIVITY_TABLES} WHERE user_id = ?1 AND client_id = ?2"
            ),
            params![user_id, client_id],
            activity_from,
        )
        .optional()?)
}

pub fn count_activities(conn: &Connection, user_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM activities WHERE user_id = ?1",
        [user_id],
        |r| r.get(0),
    )?)
}

/// What a ride is on a route's board: the route's room, and the
/// fastest whole lap of it, seconds, and how it went (compressed, see
/// `lap_traces`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lapped {
    pub room: Option<String>,
    pub best_s: Option<u32>,
    /// The same, in tenths of a second, and in hundredths.
    pub best_ds: Option<u32>,
    pub best_cs: Option<u32>,
    pub trace: Option<Vec<u8>>,
    /// The fastest up each of its route's climbs, seconds.
    pub climbs: Vec<(Climb, u32)>,
}

/// Keeps a ride: what it adds up to, its route's room and its best lap,
/// what it says of its rider, and its samples as `data`.
/// A session a ride followed, judged: what is kept of it
/// (`rustine_net::activity::SessionResult::judge`).
pub struct Judged {
    pub run: rustine_workout::WorkoutRun,
    pub result: rustine_net::activity::SessionResult,
    pub score: rustine_workout::run::Score,
}

/// Keeps the session ride `id` followed, as judged.
pub fn keep_session(conn: &Connection, id: i64, judged: &Judged) -> Result<()> {
    let score = &judged.score;
    conn.execute(
        "INSERT OR REPLACE INTO session_results (activity_id, result, run, known, ftp_w, \
         completion_pm, road_judged_s, road_in_band_s, hard_s) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            id,
            serde_json::to_string(&judged.result)?,
            serde_json::to_string(&judged.run)?,
            !judged.result.key.is_empty(),
            judged.result.ftp_w,
            score.completion_pm,
            score.road_judged_s,
            score.road_in_band_s,
            score.hard_s,
        ],
    )?;
    Ok(())
}

pub fn keep_activity(
    conn: &Connection,
    user_id: i64,
    ride: &NewActivity,
    totals: &Totals,
    lapped: &Lapped,
    bests: &Bests,
    stored: Stored<'_>,
) -> Result<ActivitySummary> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO activities (user_id, client_id, started_at, utc_offset_s, title, route, \
         country, source, elapsed_s, moving_s, distance_m, climb_m, avg_power_w, max_power_w, \
         avg_heart_bpm, max_heart_bpm, avg_cadence_rpm, energy_kj, has_position, created_at, \
         room, best_s, bests, souvenirs, pedal_turns, best_ds, best_cs, route_from_m, peak_w) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, \
         ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29)",
        params![
            user_id,
            ride.id.to_lowercase(),
            ride.started_at,
            ride.utc_offset_s,
            ride.title,
            ride.route,
            ride.country,
            ride.source.as_str(),
            totals.elapsed_s,
            totals.moving_s,
            f64::from(totals.distance_m),
            f64::from(totals.climb_m),
            totals.avg_power_w,
            totals.max_power_w,
            totals.avg_heart_bpm,
            totals.max_heart_bpm,
            totals.avg_cadence_rpm,
            totals.energy_kj,
            ride.samples.has_position(),
            now(),
            lapped.room,
            lapped.best_s,
            serde_json::to_string(bests)?,
            (!ride.souvenirs.is_empty())
                .then(|| {
                    serde_json::to_string(
                        &ride
                            .souvenirs
                            .iter()
                            .map(|s| s.as_str())
                            .collect::<Vec<_>>(),
                    )
                })
                .transpose()?,
            totals.pedal_turns,
            lapped.best_ds,
            lapped.best_cs,
            ride.route_from_m,
            // Worked out for a trainer's ride only, as kept for good: 0
            // without power.
            (ride.source == Source::Trainer).then(|| ride.samples.peak_w(ride.source).unwrap_or(0)),
        ],
    )?;
    let id = tx.last_insert_rowid();
    if let Some(room) = &lapped.room {
        for (climb, time_s) in &lapped.climbs {
            tx.execute(
                "INSERT OR IGNORE INTO climb_times (activity_id, room, from_m, to_m, time_s) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, room, climb.from_m, climb.to_m, time_s],
            )?;
        }
    }
    if let (Some(_), Some(trace)) = (lapped.best_s, &lapped.trace) {
        tx.execute(
            "INSERT INTO lap_traces (activity_id, data) VALUES (?1, ?2)",
            params![id, trace],
        )?;
    }
    match stored {
        Stored::Clear(data) => {
            tx.execute(
                "INSERT INTO activity_samples (activity_id, format, data) VALUES (?1, ?2, ?3)",
                params![id, SAMPLES_ZLIB_JSON, data],
            )?;
        }
        Stored::Sealed {
            envelope,
            digest,
            for_strava,
        } => {
            tx.execute(
                "INSERT INTO activity_samples (activity_id, format, data, plain_sha256)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, SAMPLES_SEALED, envelope, digest.as_slice()],
            )?;
            if let Some(data) = for_strava {
                tx.execute(
                    "INSERT INTO clear_samples (activity_id, data, kept_at) VALUES (?1, ?2, ?3)",
                    params![id, data, now()],
                )?;
            }
        }
    }
    let kept = tx.query_row(
        &format!("SELECT {ACTIVITY_COLUMNS} FROM {ACTIVITY_TABLES} WHERE id = ?1"),
        [id],
        activity_from,
    )?;
    tx.commit()?;
    Ok(kept)
}

/// A ride kept without its route's length (by a game before 0.49) whose
/// route is shared here: the route's name and length are the shared
/// file's.
#[derive(Debug, Clone)]
pub struct Unplaced {
    pub id: i64,
    pub route: String,
    pub length_m: f64,
    pub source: String,
}

/// The rides on no board yet whose route is shared here.
pub fn unplaced_rides(conn: &Connection) -> Result<Vec<Unplaced>> {
    let mut query = conn.prepare(
        "SELECT a.id, r.name, r.length_m, a.source FROM activities a \
         JOIN routes r ON r.name = a.route WHERE a.room IS NULL ORDER BY a.id",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Unplaced {
            id: r.get(0)?,
            route: r.get(1)?,
            length_m: r.get(2)?,
            source: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The rides on the velodrome (no route) on no board yet whose samples
/// the server reads, and where their power came from: kept before the
/// track had its board.
pub fn unplaced_track_rides(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut query = conn.prepare(
        "SELECT a.id, a.source FROM activities a \
         JOIN activity_samples s ON s.activity_id = a.id AND s.format = ?1 \
         WHERE a.route IS NULL AND a.room IS NULL ORDER BY a.id",
    )?;
    let rows = query.query_map([SAMPLES_ZLIB_JSON], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// `user_id`'s rides on the velodrome, on a trainer, kept sealed and on
/// no board: kept before its track had one, which the server cannot time
/// without their seconds, `limit` of them.
pub fn unplaced_sealed_track(conn: &Connection, user_id: i64, limit: i64) -> Result<Vec<i64>> {
    let mut query = conn.prepare(
        "SELECT a.id FROM activities a \
         JOIN activity_samples s ON s.activity_id = a.id AND s.format = ?2 \
         WHERE a.user_id = ?1 AND a.route IS NULL AND a.room IS NULL AND a.source = 'trainer' \
         ORDER BY a.id LIMIT ?3",
    )?;
    let rows = query.query_map(params![user_id, SAMPLES_SEALED, limit], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether ride `id` is one of [`unplaced_sealed_track`]'s.
pub fn is_unplaced_sealed_track(conn: &Connection, user_id: i64, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM activities a \
         JOIN activity_samples s ON s.activity_id = a.id AND s.format = ?3 \
         WHERE a.id = ?2 AND a.user_id = ?1 AND a.route IS NULL AND a.room IS NULL \
         AND a.source = 'trainer')",
        params![user_id, id, SAMPLES_SEALED],
        |r| r.get(0),
    )?)
}

/// How long the route shared here under `name` is, metres.
pub fn shared_length(conn: &Connection, name: &str) -> Result<Option<f64>> {
    Ok(conn
        .query_row("SELECT length_m FROM routes WHERE name = ?1", [name], |r| {
            r.get(0)
        })
        .optional()?)
}

/// The copy of a sealed ride's samples kept as they came, for Strava.
pub fn clear_samples(conn: &Connection, id: i64) -> Result<Option<Vec<u8>>> {
    Ok(conn
        .query_row(
            "SELECT data FROM clear_samples WHERE activity_id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

/// Keeps a copy of a sealed ride's samples as they came, for Strava.
pub fn keep_clear_samples(conn: &Connection, id: i64, data: &[u8], now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO clear_samples (activity_id, data, kept_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (activity_id) DO UPDATE SET data = excluded.data, kept_at = excluded.kept_at",
        params![id, data, now],
    )?;
    Ok(())
}

/// Lets go the copies kept for Strava of rides no longer on their way
/// there (sent, or failed): how many.
pub fn prune_clear_samples(conn: &Connection) -> Result<usize> {
    Ok(conn.execute(
        "DELETE FROM clear_samples WHERE activity_id NOT IN
             (SELECT activity_id FROM activity_exports WHERE state = 'queued')",
        [],
    )?)
}

/// The SHA-256 of a sealed ride's samples, as they were sealed.
pub fn sealed_digest(conn: &Connection, id: i64) -> Result<Option<Vec<u8>>> {
    Ok(conn
        .query_row(
            "SELECT plain_sha256 FROM activity_samples WHERE activity_id = ?1 AND format = ?2",
            params![id, SAMPLES_SEALED],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

/// A ride kept as it came, sealed now: false when it was not kept so.
pub fn seal_samples(
    conn: &Connection,
    id: i64,
    envelope: &[u8],
    digest: &[u8; 32],
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE activity_samples SET format = ?2, data = ?3, plain_sha256 = ?4
         WHERE activity_id = ?1 AND format = ?5",
        params![
            id,
            SAMPLES_SEALED,
            envelope,
            digest.as_slice(),
            SAMPLES_ZLIB_JSON
        ],
    )? == 1)
}

/// Why a ride kept as it came is still needed so by the server: a route
/// it may yet go on the board of, a best effort not worked out, a best
/// lap not traced, a sending to Strava on its way.
pub fn needed_clear(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT (a.route IS NOT NULL AND a.room IS NULL) OR a.bests IS NULL
             OR (a.best_s IS NOT NULL AND a.route IS NOT NULL
                 AND NOT EXISTS (SELECT 1 FROM lap_traces t WHERE t.activity_id = a.id))
             OR EXISTS (SELECT 1 FROM activity_exports e WHERE e.activity_id = a.id
                        AND e.state = 'queued')
         FROM activities a WHERE a.id = ?1",
        [id],
        |r| r.get(0),
    )?)
}

/// The game's own name for a ride.
pub fn client_id_of(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT client_id FROM activities WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

/// How a ride's samples are kept, and the samples.
pub fn samples_of(conn: &Connection, id: i64) -> Result<(i64, Vec<u8>)> {
    Ok(conn.query_row(
        "SELECT format, data FROM activity_samples WHERE activity_id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Puts a ride kept on no board on its route's: false when it already
/// is on one.
pub fn place_ride(conn: &Connection, id: i64, lapped: &Lapped) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let placed = tx.execute(
        "UPDATE activities SET room = ?2, best_s = ?3, best_ds = ?4, best_cs = ?5 \
         WHERE id = ?1 AND room IS NULL",
        params![
            id,
            lapped.room,
            lapped.best_s,
            lapped.best_ds,
            lapped.best_cs
        ],
    )? > 0;
    if placed && let (Some(_), Some(trace)) = (lapped.best_s, &lapped.trace) {
        tx.execute(
            "INSERT OR REPLACE INTO lap_traces (activity_id, data) VALUES (?1, ?2)",
            params![id, trace],
        )?;
    }
    tx.commit()?;
    Ok(placed)
}

/// A ride whose best lap is not traced yet: its route's name, its room,
/// how far it went, metres, and its samples as they came when the server
/// has them (`None`: sealed, and no copy kept).
#[derive(Debug, Clone)]
pub struct ToTrace {
    pub id: i64,
    pub route: String,
    pub room: String,
    pub distance_m: f64,
    pub best_s: u32,
    pub clear: Option<Vec<u8>>,
}

/// The rides on a board whose lap is not traced yet: of a rider
/// (`user_id`) or anyone's, at most `limit`; those whose samples the
/// server reads when `readable`, else those only their rider's game
/// opens.
pub fn untraced(
    conn: &Connection,
    user_id: Option<i64>,
    readable: bool,
    limit: i64,
) -> Result<Vec<ToTrace>> {
    let mut query = conn.prepare(
        "SELECT a.id, a.route, a.room, a.distance_m, a.best_s, \
         CASE WHEN s.format = ?3 THEN s.data ELSE c.data END \
         FROM activities a \
         JOIN activity_samples s ON s.activity_id = a.id \
         LEFT JOIN clear_samples c ON c.activity_id = a.id \
         WHERE a.best_s IS NOT NULL AND a.room IS NOT NULL AND a.route IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM lap_traces t WHERE t.activity_id = a.id) \
         AND (?1 IS NULL OR a.user_id = ?1) \
         AND ((s.format = ?3 OR c.data IS NOT NULL) = ?2) \
         ORDER BY a.id DESC LIMIT ?4",
    )?;
    let rows = query.query_map(params![user_id, readable, SAMPLES_ZLIB_JSON, limit], |r| {
        Ok(ToTrace {
            id: r.get(0)?,
            route: r.get(1)?,
            room: r.get(2)?,
            distance_m: r.get(3)?,
            best_s: r.get(4)?,
            clear: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps how a ride's best lap went (`None`: it cannot be known).
pub fn keep_trace(conn: &Connection, id: i64, trace: Option<&[u8]>) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO lap_traces (activity_id, data) VALUES (?1, ?2)",
        params![id, trace],
    )?;
    Ok(())
}

/// A ride of a rider's on a board whose lap is not traced yet, as
/// [`untraced`] finds it.
pub fn untraced_ride(conn: &Connection, user_id: i64, id: i64) -> Result<Option<ToTrace>> {
    Ok(conn
        .query_row(
            "SELECT a.id, a.route, a.room, a.distance_m, a.best_s FROM activities a \
             WHERE a.id = ?1 AND a.user_id = ?2 AND a.best_s IS NOT NULL \
             AND a.room IS NOT NULL AND a.route IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM lap_traces t \
                             WHERE t.activity_id = a.id AND t.data IS NOT NULL)",
            params![id, user_id],
            |r| {
                Ok(ToTrace {
                    id: r.get(0)?,
                    route: r.get(1)?,
                    room: r.get(2)?,
                    distance_m: r.get(3)?,
                    best_s: r.get(4)?,
                    clear: None,
                })
            },
        )
        .optional()?)
}

/// A rider's fastest lap of a route whose trace is kept, as [`ghost`]
/// finds it.
pub struct GhostLap {
    pub rider: Rider,
    /// Their colours, as JSON, once chosen.
    pub appearance: Option<String>,
    pub time_s: u32,
    /// When the ride started.
    pub at: i64,
    /// The trace, compressed.
    pub trace: Vec<u8>,
}

/// The laps of a room's board whose traces are kept, compressed, the
/// latest first, at most `limit`: what the virtual riders ride again,
/// under names made up (nothing of whose they were goes with them).
/// Only an active rider's, and only of a trainer ride, as any lap of a
/// board.
pub fn virtual_laps(conn: &Connection, room: &str, limit: i64) -> Result<Vec<Vec<u8>>> {
    let mut query = conn.prepare(
        "SELECT t.data FROM activities a \
         JOIN users u ON u.id = a.user_id AND u.state = 'active' \
         JOIN lap_traces t ON t.activity_id = a.id AND t.data IS NOT NULL \
         WHERE a.room = ?1 AND a.best_s IS NOT NULL \
         ORDER BY a.started_at DESC LIMIT ?2",
    )?;
    let rows = query.query_map(params![room, limit], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The rides of a room kept as they came (never a sealed one: the server
/// cannot read those, and asks nothing more of them), compressed, the
/// latest first, at most `limit`, each with where along its route it
/// began (none: kept before that was): what the virtual riders ride again
/// whole, under names made up. Only an active rider's, only on a trainer,
/// as any lap of a board, and of `min_s` seconds at least.
pub fn virtual_rides(
    conn: &Connection,
    room: &str,
    min_s: u32,
    limit: i64,
) -> Result<Vec<(Option<u32>, Vec<u8>)>> {
    let mut query = conn.prepare(
        "SELECT a.route_from_m, s.data FROM activities a \
         JOIN users u ON u.id = a.user_id AND u.state = 'active' \
         JOIN activity_samples s ON s.activity_id = a.id AND s.format = ?2 \
         WHERE a.room = ?1 AND a.source = 'trainer' AND a.elapsed_s >= ?3 \
         ORDER BY a.started_at DESC LIMIT ?4",
    )?;
    let rows = query.query_map(params![room, SAMPLES_ZLIB_JSON, min_s, limit], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A rider's fastest lap of a route since `since` whose trace is kept.
/// Only an active rider's.
pub fn ghost(
    conn: &Connection,
    room: &str,
    username: &str,
    since: i64,
) -> Result<Option<GhostLap>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT u.username, u.display_name, u.country, u.appearance, a.best_s, \
                 a.started_at, t.data \
                 FROM activities a JOIN users u ON u.id = a.user_id AND u.state = 'active' \
                 JOIN lap_traces t ON t.activity_id = a.id AND t.data IS NOT NULL \
                 WHERE a.room = ?1 AND u.username = ?2 AND a.best_s IS NOT NULL \
                 AND a.started_at >= ?3 ORDER BY {LAP_KEY}, a.started_at LIMIT 1"
            ),
            params![room, username, since],
            |r| {
                Ok(GhostLap {
                    rider: rider_from(r, 0)?,
                    appearance: r.get(3)?,
                    time_s: r.get(4)?,
                    at: r.get(5)?,
                    trace: r.get(6)?,
                })
            },
        )
        .optional()?)
}

/// A rider's rides, the latest first: at most `limit`, started before
/// `before` when it is given.
pub fn activities(
    conn: &Connection,
    user_id: i64,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<ActivitySummary>> {
    let mut query = conn.prepare(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM {ACTIVITY_TABLES} \
         WHERE user_id = ?1 AND (?2 IS NULL OR started_at < ?2) \
         ORDER BY started_at DESC, id DESC LIMIT ?3"
    ))?;
    let rows = query.query_map(params![user_id, before, limit], activity_from)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// One ride of a rider's, with how its samples are kept and the samples.
pub fn activity(
    conn: &Connection,
    user_id: i64,
    id: i64,
) -> Result<Option<(ActivitySummary, i64, Vec<u8>)>> {
    let summary = conn
        .query_row(
            &format!(
                "SELECT {ACTIVITY_COLUMNS} FROM {ACTIVITY_TABLES} WHERE user_id = ?1 AND id = ?2"
            ),
            params![user_id, id],
            activity_from,
        )
        .optional()?;
    let Some(summary) = summary else {
        return Ok(None);
    };
    let (format, data) = conn.query_row(
        "SELECT format, data FROM activity_samples WHERE activity_id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Some((summary, format, data)))
}

/// Rides kept before the server worked out what they say of their
/// rider: at most `limit`, each with where its power came from.
pub fn unmeasured_rides(conn: &Connection, limit: i64) -> Result<Vec<(i64, Source)>> {
    let mut query =
        conn.prepare("SELECT id, source FROM activities WHERE bests IS NULL ORDER BY id LIMIT ?1")?;
    let rows = query.query_map([limit], |r| {
        Ok((r.get(0)?, Source::from_text(&r.get::<_, String>(1)?)))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps what a ride says of its rider.
pub fn set_bests(conn: &Connection, id: i64, bests: &Bests) -> Result<()> {
    conn.execute(
        "UPDATE activities SET bests = ?2 WHERE id = ?1",
        params![id, serde_json::to_string(bests)?],
    )?;
    Ok(())
}

/// What a rider's rides started at `since` or later say of them.
pub fn rides_said(conn: &Connection, user_id: i64, since: i64) -> Result<Vec<Ridden>> {
    let mut query = conn.prepare(
        "SELECT id, started_at, bests FROM activities \
         WHERE user_id = ?1 AND started_at >= ?2 AND bests IS NOT NULL",
    )?;
    let rows = query.query_map(params![user_id, since], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
    })?;
    let mut rides = Vec::new();
    for row in rows {
        let (id, at, json) = row?;
        // What does not read says nothing.
        if let Ok(bests) = serde_json::from_str(&json) {
            rides.push(Ridden { id, at, bests });
        }
    }
    Ok(rides)
}

/// The FTP and highest heart rates a rider took, in the order they took
/// them.
pub fn fitness_marks(conn: &Connection, user_id: i64) -> Result<Vec<Mark>> {
    let mut query = conn.prepare(
        "SELECT kind, value, at, how, activity_id FROM fitness_marks \
         WHERE user_id = ?1 ORDER BY at, id",
    )?;
    let rows = query.query_map([user_id], |r| {
        Ok(Mark {
            kind: Kind::from_text(&r.get::<_, String>(0)?),
            value: r.get(1)?,
            at: r.get(2)?,
            how: How::from_text(&r.get::<_, String>(3)?),
            ride: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A value a rider takes.
pub fn add_mark(conn: &Connection, user_id: i64, mark: &Mark) -> Result<()> {
    conn.execute(
        "INSERT INTO fitness_marks (user_id, kind, value, at, how, activity_id) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            user_id,
            mark.kind.as_str(),
            mark.value,
            mark.at,
            mark.how.as_str(),
            mark.ride
        ],
    )?;
    Ok(())
}

/// The last offer of each kind a rider said no to.
pub fn declined(conn: &Connection, user_id: i64) -> Result<Vec<Declined>> {
    let mut query =
        conn.prepare("SELECT kind, value, at FROM fitness_declined WHERE user_id = ?1")?;
    let rows = query.query_map([user_id], |r| {
        Ok(Declined {
            kind: Kind::from_text(&r.get::<_, String>(0)?),
            value: r.get(1)?,
            at: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A rider says no to an offer: the last of its kind.
pub fn decline(conn: &Connection, user_id: i64, kind: Kind, value: u16, at: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO fitness_declined (user_id, kind, value, at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(user_id, kind) DO UPDATE SET value = excluded.value, at = excluded.at",
        params![user_id, kind.as_str(), value, at],
    )?;
    Ok(())
}

/// Forgets a ride of a rider's. False when there was none.
pub fn delete_activity(conn: &Connection, user_id: i64, id: i64) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM activities WHERE user_id = ?1 AND id = ?2",
        params![user_id, id],
    )? > 0)
}

/// Whether what this player's rides are sent on with says where they
/// went.
pub fn export_position(conn: &Connection, user_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT export_position FROM users WHERE id = ?1",
        [user_id],
        |r| r.get(0),
    )?)
}

pub fn set_export_position(conn: &Connection, user_id: i64, position: bool) -> Result<()> {
    conn.execute(
        "UPDATE users SET export_position = ?2 WHERE id = ?1",
        params![user_id, position],
    )?;
    Ok(())
}

/// How long a linking may take, from the game's click to the page's.
pub const LINK_SECONDS: i64 = 15 * 60;

/// Records a linking that starts. It replaces the account's earlier ones
/// with the same site: only the last link asked for works.
pub fn put_link_state(
    conn: &Connection,
    state_hash: &str,
    user_id: i64,
    service: &str,
) -> Result<()> {
    let now = now();
    conn.execute(
        "DELETE FROM link_states WHERE (user_id = ?1 AND service = ?2) OR expires_at <= ?3",
        params![user_id, service, now],
    )?;
    conn.execute(
        "INSERT INTO link_states (state_hash, user_id, service, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![state_hash, user_id, service, now, now + LINK_SECONDS],
    )?;
    Ok(())
}

/// Whose linking a state is, while it lasts.
pub fn link_state_user(conn: &Connection, state_hash: &str, service: &str) -> Result<Option<User>> {
    let user_id: Option<i64> = conn
        .query_row(
            "SELECT user_id FROM link_states
             WHERE state_hash = ?1 AND service = ?2 AND expires_at > ?3",
            params![state_hash, service, now()],
            |r| r.get(0),
        )
        .optional()?;
    match user_id {
        Some(id) => user_by_id(conn, id),
        None => Ok(None),
    }
}

/// Uses a linking's state up: it never works twice.
pub fn take_link_state(conn: &Connection, state_hash: &str, service: &str) -> Result<Option<User>> {
    let user = link_state_user(conn, state_hash, service)?;
    if user.is_some() {
        conn.execute(
            "DELETE FROM link_states WHERE state_hash = ?1",
            [state_hash],
        )?;
    }
    Ok(user)
}

/// What Strava gave to act for one of its members.
#[derive(Clone, PartialEq, Eq)]
pub struct StravaTokens {
    pub access: String,
    pub refresh: String,
    /// When the access token stops working, Unix time.
    pub expires_at: i64,
}

/// The two tokens, as they are sealed.
#[derive(serde::Serialize, serde::Deserialize)]
struct SealedTokens {
    access: String,
    refresh: String,
}

fn tokens_context(user_id: i64) -> Vec<u8> {
    format!("rustine/server/strava-tokens|{user_id}").into_bytes()
}

/// Strava's tokens of an account, sealed with the server's key.
fn seal_tokens(key: &Key, user_id: i64, tokens: &StravaTokens) -> Result<Vec<u8>> {
    let plain = zeroize::Zeroizing::new(serde_json::to_vec(&SealedTokens {
        access: tokens.access.clone(),
        refresh: tokens.refresh.clone(),
    })?);
    let mut nonce = [0u8; rustine_vault::NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    Ok(key.seal(nonce, &tokens_context(user_id), &plain))
}

fn open_tokens(key: &Key, user_id: i64, sealed: &[u8]) -> Result<(String, String)> {
    let plain = key
        .open(&tokens_context(user_id), sealed)
        .map_err(|e| anyhow::anyhow!("strava tokens of {user_id}: {e}"))?;
    let tokens: SealedTokens = serde_json::from_slice(&plain)?;
    Ok((tokens.access, tokens.refresh))
}

/// Seals the tokens of the links made before they were: how many.
pub fn seal_strava_tokens(conn: &Connection, key: &Key) -> Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT user_id, access_token, refresh_token, expires_at FROM strava_links
         WHERE tokens_sealed IS NULL",
    )?;
    let clear = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                StravaTokens {
                    access: r.get(1)?,
                    refresh: r.get(2)?,
                    expires_at: r.get(3)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (user_id, tokens) in &clear {
        let sealed = seal_tokens(key, *user_id, tokens)?;
        conn.execute(
            "UPDATE strava_links SET tokens_sealed = ?2, access_token = '', refresh_token = ''
             WHERE user_id = ?1",
            params![user_id, sealed],
        )?;
    }
    Ok(clear.len())
}

/// An account's link with Strava, with what the server alone knows of it.
#[derive(Clone)]
pub struct StravaRow {
    pub link: StravaLink,
    pub tokens: StravaTokens,
}

/// An account's link with Strava, its tokens opened with the server's
/// key (`Keys::strava`).
pub fn strava_link(conn: &Connection, key: &Key, user_id: i64) -> Result<Option<StravaRow>> {
    let row = conn
        .query_row(
            "SELECT athlete_name, linked_at, auto, broken, access_token, refresh_token, expires_at,
                    tokens_sealed
             FROM strava_links WHERE user_id = ?1",
            [user_id],
            |r| {
                Ok((
                    StravaRow {
                        link: StravaLink {
                            athlete: r.get(0)?,
                            linked_at: r.get(1)?,
                            auto: r.get(2)?,
                            broken: r.get(3)?,
                        },
                        tokens: StravaTokens {
                            access: r.get(4)?,
                            refresh: r.get(5)?,
                            expires_at: r.get(6)?,
                        },
                    },
                    r.get::<_, Option<Vec<u8>>>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((mut row, sealed)) = row else {
        return Ok(None);
    };
    if let Some(sealed) = sealed {
        (row.tokens.access, row.tokens.refresh) = open_tokens(key, user_id, &sealed)?;
    }
    Ok(Some(row))
}

/// Links an account, in place of the link it had.
pub fn set_strava_link(
    conn: &Connection,
    key: &Key,
    user_id: i64,
    athlete_id: i64,
    athlete_name: &str,
    tokens: &StravaTokens,
) -> Result<()> {
    let sealed = seal_tokens(key, user_id, tokens)?;
    conn.execute(
        "INSERT OR REPLACE INTO strava_links
         (user_id, athlete_id, athlete_name, access_token, refresh_token, expires_at, auto,
          broken, linked_at, tokens_sealed)
         VALUES (?1, ?2, ?3, '', '', ?4, 1, 0, ?5, ?6)",
        params![
            user_id,
            athlete_id,
            athlete_name,
            tokens.expires_at,
            now(),
            sealed
        ],
    )?;
    Ok(())
}

/// Keeps the tokens Strava renewed.
pub fn set_strava_tokens(
    conn: &Connection,
    key: &Key,
    user_id: i64,
    tokens: &StravaTokens,
) -> Result<()> {
    let sealed = seal_tokens(key, user_id, tokens)?;
    conn.execute(
        "UPDATE strava_links SET access_token = '', refresh_token = '', expires_at = ?2,
             tokens_sealed = ?3
         WHERE user_id = ?1",
        params![user_id, tokens.expires_at, sealed],
    )?;
    Ok(())
}

pub fn set_strava_auto(conn: &Connection, user_id: i64, auto: bool) -> Result<()> {
    conn.execute(
        "UPDATE strava_links SET auto = ?2 WHERE user_id = ?1",
        params![user_id, auto],
    )?;
    Ok(())
}

/// Strava no longer takes this link: nothing more is sent with it.
pub fn break_strava_link(conn: &Connection, user_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE strava_links SET broken = 1 WHERE user_id = ?1",
        [user_id],
    )?;
    Ok(())
}

/// Unlinks an account; its rides still on their way stop there.
/// How many accounts are linked with Strava.
pub fn strava_links(conn: &Connection) -> Result<u32> {
    Ok(conn.query_row("SELECT COUNT(*) FROM strava_links", [], |r| r.get(0))?)
}

/// Whether an account is linked with Strava.
pub fn has_strava_link(conn: &Connection, user_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM strava_links WHERE user_id = ?1)",
        [user_id],
        |r| r.get(0),
    )?)
}

pub fn delete_strava_link(conn: &Connection, user_id: i64) -> Result<()> {
    conn.execute("DELETE FROM strava_links WHERE user_id = ?1", [user_id])?;
    conn.execute(
        "UPDATE activity_exports SET state = 'failed', error = 'not_linked', detail = NULL,
         updated_at = ?2
         WHERE service = 'strava' AND state = 'queued'
           AND activity_id IN (SELECT id FROM activities WHERE user_id = ?1)",
        params![user_id, now()],
    )?;
    Ok(())
}

/// Whether a ride is this rider's.
pub fn owns_activity(conn: &Connection, user_id: i64, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM activities WHERE user_id = ?1 AND id = ?2)",
        params![user_id, id],
        |r| r.get(0),
    )?)
}

/// Puts a ride on its way to Strava, again if it failed before. One that
/// is on its way or there already stays as it is.
pub fn queue_export(conn: &Connection, activity_id: i64) -> Result<()> {
    let now = now();
    conn.execute(
        "INSERT INTO activity_exports (activity_id, service, state, next_try_at, updated_at)
         VALUES (?1, 'strava', 'queued', ?2, ?2)
         ON CONFLICT (activity_id, service) DO UPDATE SET
            state = 'queued', attempts = 0, next_try_at = ?2, upload_id = NULL, error = NULL,
            detail = NULL, updated_at = ?2
         WHERE state = 'failed'",
        params![activity_id, now],
    )?;
    Ok(())
}

/// A ride whose turn it is to go to Strava, or to be asked after there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueExport {
    pub activity_id: i64,
    pub user_id: i64,
    /// The game's own name for the ride: Strava's too.
    pub client_id: String,
    pub title: String,
    /// Strava's number for the file, once it has it.
    pub upload_id: Option<i64>,
    pub attempts: u32,
}

pub fn due_exports(conn: &Connection, limit: i64) -> Result<Vec<DueExport>> {
    let mut query = conn.prepare(
        "SELECT activity_id, user_id, client_id, title, upload_id, attempts
         FROM activity_exports JOIN activities ON id = activity_id
         WHERE service = 'strava' AND state = 'queued' AND next_try_at <= ?1
         ORDER BY next_try_at LIMIT ?2",
    )?;
    let rows = query.query_map(params![now(), limit], |r| {
        Ok(DueExport {
            activity_id: r.get(0)?,
            user_id: r.get(1)?,
            client_id: r.get(2)?,
            title: r.get(3)?,
            upload_id: r.get(4)?,
            attempts: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// When the next ride on its way is due, if any is.
pub fn next_export_at(conn: &Connection) -> Result<Option<i64>> {
    Ok(conn.query_row(
        "SELECT MIN(next_try_at) FROM activity_exports
         WHERE service = 'strava' AND state = 'queued'",
        [],
        |r| r.get(0),
    )?)
}

/// Another try later: Strava has the file (`upload_id`) or not yet.
pub fn retry_export(
    conn: &Connection,
    activity_id: i64,
    upload_id: Option<i64>,
    after: i64,
) -> Result<()> {
    let now = now();
    conn.execute(
        "UPDATE activity_exports SET attempts = attempts + 1, upload_id = ?2, next_try_at = ?3,
         updated_at = ?4 WHERE activity_id = ?1 AND service = 'strava' AND state = 'queued'",
        params![activity_id, upload_id, now + after, now],
    )?;
    Ok(())
}

/// The ride is at Strava, as `remote_id`.
pub fn export_sent(conn: &Connection, activity_id: i64, remote_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE activity_exports SET state = 'sent', remote_id = ?2, error = NULL, detail = NULL,
         updated_at = ?3 WHERE activity_id = ?1 AND service = 'strava'",
        params![activity_id, remote_id, now()],
    )?;
    Ok(())
}

/// The ride will not get to Strava, and why.
pub fn export_failed(
    conn: &Connection,
    activity_id: i64,
    error: ExportError,
    detail: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE activity_exports SET state = 'failed', error = ?2, detail = ?3, updated_at = ?4
         WHERE activity_id = ?1 AND service = 'strava'",
        params![activity_id, export_error_str(error), detail, now()],
    )?;
    Ok(())
}

/// Where a ride stands at Strava.
pub fn export_of(conn: &Connection, activity_id: i64) -> Result<Option<Export>> {
    Ok(conn
        .query_row(
            "SELECT state, remote_id, error, detail FROM activity_exports
             WHERE activity_id = ?1 AND service = 'strava'",
            [activity_id],
            |r| Ok(export_from(r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .flatten())
}

const ADMIN_COLUMNS: &str = "id, username, display_name, email, state, is_admin, created_at, \
     signup_message, first_name, last_name, (SELECT at FROM avatars WHERE user_id = users.id), \
     EXISTS (SELECT 1 FROM mfa_totp WHERE user_id = users.id AND confirmed_at IS NOT NULL) \
     OR EXISTS (SELECT 1 FROM mfa_passkeys WHERE user_id = users.id), seen_at, game_version, \
     EXISTS (SELECT 1 FROM strava_links WHERE user_id = users.id)";

fn admin_user_from(row: &Row<'_>) -> rusqlite::Result<AdminUser> {
    Ok(AdminUser {
        id: row.get(0)?,
        username: row.get(1)?,
        display_name: row.get(2)?,
        email: row.get(3)?,
        state: parse_state(&row.get::<_, String>(4)?),
        is_admin: row.get(5)?,
        created_at: row.get(6)?,
        message: row.get(7)?,
        first_name: row.get(8)?,
        last_name: row.get(9)?,
        avatar: row.get(10)?,
        mfa: row.get(11)?,
        seen_at: row.get(12)?,
        game: row.get(13)?,
        strava: row.get(14)?,
        ban: None,
    })
}

/// An account was used again longer than this after it was last noted to
/// be: noted again (not at every request).
const SEEN_EVERY_S: i64 = 600;

/// Notes that an account is used `now`, and by which version of the game
/// when a game says its own (`game`): at most every few minutes, or when
/// the version changes.
pub fn seen(conn: &Connection, user_id: i64, game: Option<&str>, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET seen_at = ?2, game_version = IFNULL(?3, game_version)
         WHERE id = ?1 AND (seen_at IS NULL OR seen_at <= ?2 - ?4
             OR (?3 IS NOT NULL AND game_version IS NOT ?3))",
        params![user_id, now, game, SEEN_EVERY_S],
    )?;
    Ok(())
}

/// Accounts as administrators see them: those in `state`, or all of them,
/// the latest first.
pub fn list_users(conn: &Connection, state: Option<AccountState>) -> Result<Vec<AdminUser>> {
    let mut query = conn.prepare(&format!(
        "SELECT {ADMIN_COLUMNS} FROM users WHERE ?1 IS NULL OR state = ?1
         ORDER BY created_at DESC, id DESC"
    ))?;
    let rows = query.query_map([state.map(state_str)], admin_user_from)?;
    let mut users: Vec<AdminUser> = rows.collect::<rusqlite::Result<_>>()?;
    let mut bans: std::collections::HashMap<String, Ban> = bans(conn)?
        .into_iter()
        .map(|ban| (rustine_net::rules::email_key(&ban.email), ban))
        .collect();
    for user in &mut users {
        user.ban = user
            .email
            .as_deref()
            .and_then(|email| bans.remove(&rustine_net::rules::email_key(email)));
    }
    Ok(users)
}

/// What waits for the administrators: the accounts to approve or
/// refuse, and the reports nobody has said anything of, each counted
/// with its newest.
pub fn waiting(conn: &Connection) -> Result<rustine_net::api::AdminWaiting> {
    let (accounts, newest_account) = conn.query_row(
        "SELECT COUNT(*), MAX(id) FROM users WHERE state = ?1",
        [state_str(AccountState::Pending)],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let (reports, newest_report) = conn.query_row(
        &format!("SELECT COUNT(*), MAX(r.id) FROM reports r WHERE {REPORT_STATUS} = 'received'"),
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(rustine_net::api::AdminWaiting {
        accounts,
        newest_account,
        reports,
        newest_report,
    })
}

/// One account as administrators see it.
pub fn admin_user(conn: &Connection, id: i64) -> Result<Option<AdminUser>> {
    let Some(mut user) = conn
        .query_row(
            &format!("SELECT {ADMIN_COLUMNS} FROM users WHERE id = ?1"),
            [id],
            admin_user_from,
        )
        .optional()?
    else {
        return Ok(None);
    };
    user.ban = match &user.email {
        Some(email) => ban_of(conn, email)?,
        None => None,
    };
    Ok(Some(user))
}

const BAN_COLUMNS: &str = "id, email, username, reason, by_name, created_at, user_id";

fn ban_from(row: &Row<'_>) -> rusqlite::Result<Ban> {
    Ok(Ban {
        id: row.get(0)?,
        email: row.get(1)?,
        username: row.get(2)?,
        reason: row.get(3)?,
        by: row.get(4)?,
        at: row.get(5)?,
        user_id: row.get(6)?,
    })
}

/// The ban of an address, whatever its case, if it is banned.
pub fn ban_of(conn: &Connection, email: &str) -> Result<Option<Ban>> {
    Ok(conn
        .query_row(
            &format!("SELECT {BAN_COLUMNS} FROM bans WHERE email_key = ?1"),
            [rustine_net::rules::email_key(email)],
            ban_from,
        )
        .optional()?)
}

/// Whether an address is banned, whatever its case.
pub fn is_banned(conn: &Connection, email: &str) -> Result<bool> {
    Ok(ban_of(conn, email)?.is_some())
}

/// The addresses banned, the latest first.
pub fn bans(conn: &Connection) -> Result<Vec<Ban>> {
    let mut query = conn.prepare(&format!(
        "SELECT {BAN_COLUMNS} FROM bans ORDER BY created_at DESC, id DESC"
    ))?;
    let rows = query.query_map([], ban_from)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Bans the address `email` of the account `user_id` (named `username`),
/// for `reason`, by the administrator `by`; none when it was banned
/// already.
pub fn ban(
    conn: &Connection,
    user_id: i64,
    username: &str,
    email: &str,
    reason: &str,
    by: &str,
) -> Result<Option<Ban>> {
    let added = conn.execute(
        "INSERT OR IGNORE INTO bans (email, email_key, user_id, username, reason, by_name, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            email,
            rustine_net::rules::email_key(email),
            user_id,
            username,
            reason,
            by,
            now()
        ],
    )?;
    if added == 0 {
        return Ok(None);
    }
    ban_of(conn, email)
}

/// Lifts a ban: the one lifted, if there was one.
pub fn lift_ban(conn: &Connection, id: i64) -> Result<Option<Ban>> {
    let ban = conn
        .query_row(
            &format!("SELECT {BAN_COLUMNS} FROM bans WHERE id = ?1"),
            [id],
            ban_from,
        )
        .optional()?;
    conn.execute("DELETE FROM bans WHERE id = ?1", [id])?;
    Ok(ban)
}

/// Forgets the links mailed to an account: none of them works any more.
pub fn delete_tokens(conn: &Connection, user_id: i64) -> Result<()> {
    conn.execute("DELETE FROM email_tokens WHERE user_id = ?1", [user_id])?;
    Ok(())
}

/// How many accounts wait for something: a verified address or an
/// administrator.
pub fn waiting_accounts(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM users WHERE state IN ('unverified', 'pending')",
        [],
        |r| r.get(0),
    )?)
}

/// Removes the requests whose address was never verified after
/// `older_than` seconds: their user names become free again.
pub fn purge_unverified(conn: &Connection, older_than: i64) -> Result<usize> {
    Ok(conn.execute(
        "DELETE FROM users WHERE state = 'unverified' AND created_at <= ?1",
        [now() - older_than],
    )?)
}

/// Records a token sent to `email`, valid for `seconds`. It replaces the
/// account's earlier tokens for the same purpose: only the last mail works.
pub fn put_token(
    conn: &Connection,
    token_hash: &str,
    user_id: i64,
    purpose: Purpose,
    email: &str,
    seconds: i64,
) -> Result<()> {
    let now = now();
    conn.execute(
        "DELETE FROM email_tokens WHERE user_id = ?1 AND purpose = ?2",
        params![user_id, purpose.as_str()],
    )?;
    conn.execute(
        "INSERT INTO email_tokens (token_hash, user_id, purpose, email, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            token_hash,
            user_id,
            purpose.as_str(),
            email,
            now,
            now + seconds
        ],
    )?;
    Ok(())
}

/// Uses a token up: the account and the address it was sent to, if it
/// exists for this purpose and has not expired. It never works twice.
pub fn take_token(
    conn: &Connection,
    token_hash: &str,
    purpose: Purpose,
) -> Result<Option<(i64, String)>> {
    let found = conn
        .query_row(
            "SELECT user_id, email FROM email_tokens
             WHERE token_hash = ?1 AND purpose = ?2 AND expires_at > ?3",
            params![token_hash, purpose.as_str(), now()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if found.is_some() {
        conn.execute(
            "DELETE FROM email_tokens WHERE token_hash = ?1",
            [token_hash],
        )?;
    }
    Ok(found)
}

pub fn purge_expired_tokens(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM email_tokens WHERE expires_at <= ?1", [now()])?)
}

fn listing_state_str(state: ListingState) -> &'static str {
    match state {
        ListingState::Listed => "listed",
        ListingState::Rejected => "rejected",
        ListingState::Suspended => "suspended",
        ListingState::Pending | ListingState::Unknown => "pending",
    }
}

const LISTING_COLUMNS: &str =
    "d.id, d.handle, d.name, d.url, d.description, d.state, u.username, d.created_at, d.key";

fn listing_from(row: &Row<'_>) -> rusqlite::Result<Listing> {
    let state = match row.get::<_, String>(5)?.as_str() {
        "listed" => ListingState::Listed,
        "rejected" => ListingState::Rejected,
        "suspended" => ListingState::Suspended,
        _ => ListingState::Pending,
    };
    Ok(Listing {
        id: row.get(0)?,
        instance: Instance {
            handle: row.get(1)?,
            name: row.get(2)?,
            url: row.get(3)?,
            description: row.get(4)?,
            key: row.get(8)?,
            listing: None,
        },
        state,
        proposed_by: row.get(6)?,
        created_at: row.get(7)?,
    })
}

/// The directory as its administrators see it: every entry, the latest
/// first, or only the listed ones, in the order they came.
pub fn directory(conn: &Connection, listed_only: bool) -> Result<Vec<Listing>> {
    let filter = if listed_only {
        "WHERE d.state = 'listed' ORDER BY d.created_at, d.id"
    } else {
        "ORDER BY d.created_at DESC, d.id DESC"
    };
    let mut query = conn.prepare(&format!(
        "SELECT {LISTING_COLUMNS} FROM directory_instances d
         LEFT JOIN users u ON u.id = d.owner_id {filter}"
    ))?;
    let rows = query.query_map([], listing_from)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn listing(conn: &Connection, id: i64) -> Result<Option<Listing>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {LISTING_COLUMNS} FROM directory_instances d
                 LEFT JOIN users u ON u.id = d.owner_id WHERE d.id = ?1"
            ),
            [id],
            listing_from,
        )
        .optional()?)
}

/// Whether the directory already knows this handle or this address.
pub fn listing_exists(conn: &Connection, instance: &Instance) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM directory_instances WHERE handle = ?1 OR url = ?2)",
        params![instance.handle, instance.url],
        |r| r.get(0),
    )?)
}

/// How many instances proposed by this user still wait for a decision.
pub fn pending_listings_of(conn: &Connection, owner_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM directory_instances WHERE owner_id = ?1 AND state = 'pending'",
        [owner_id],
        |r| r.get(0),
    )?)
}

/// Records an instance proposed by a user: it waits for an administrator.
pub fn propose_instance(conn: &Connection, instance: &Instance, owner_id: i64) -> Result<i64> {
    conn.execute(
        "INSERT INTO directory_instances (handle, name, url, description, owner_id, state, created_at, key)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7)",
        params![
            instance.handle,
            instance.name,
            instance.url,
            instance.description,
            owner_id,
            now(),
            instance.key
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The key an entry of the directory is listed with; none, its address.
pub fn set_listing_key(conn: &Connection, id: i64, key: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE directory_instances SET key = ?2 WHERE id = ?1",
        params![id, key],
    )?;
    Ok(())
}

/// The directory revokes `key`: games refuse a server proving it.
pub fn revoke_key(conn: &Connection, key: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO directory_revoked (key, at) VALUES (?1, ?2)",
        params![key, now],
    )?;
    conn.execute(
        "UPDATE directory_instances SET key = NULL WHERE key = ?1",
        [key],
    )?;
    Ok(())
}

pub fn revoked_keys(conn: &Connection) -> Result<Vec<String>> {
    let mut query = conn.prepare("SELECT key FROM directory_revoked ORDER BY at, key")?;
    let keys = query
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(keys)
}

/// This server's identity gave way to another.
pub fn add_rotation(conn: &Connection, rotation: &Rotation) -> Result<()> {
    conn.execute(
        "INSERT INTO identity_rotations (from_key, to_key, at, signature) VALUES (?1, ?2, ?3, ?4)",
        params![rotation.from, rotation.to, rotation.at, rotation.signature],
    )?;
    Ok(())
}

/// The keys this server had, each signing the next, the oldest first.
pub fn rotations(conn: &Connection) -> Result<Vec<Rotation>> {
    let mut query =
        conn.prepare("SELECT from_key, to_key, at, signature FROM identity_rotations ORDER BY id")?;
    let rotations = query
        .query_map([], |row| {
            Ok(Rotation {
                from: row.get(0)?,
                to: row.get(1)?,
                at: row.get(2)?,
                signature: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rotations)
}

/// Lists the server's own instance, or brings its entry up to date.
pub fn list_own_instance(conn: &Connection, instance: &Instance) -> Result<()> {
    conn.execute(
        "INSERT INTO directory_instances (handle, name, url, description, state, created_at, key)
         VALUES (?1, ?2, ?3, ?4, 'listed', ?5, ?6)
         ON CONFLICT(handle) DO UPDATE SET name = ?2, url = ?3, description = ?4, state = 'listed',
             key = ?6",
        params![
            instance.handle,
            instance.name,
            instance.url,
            instance.description,
            now(),
            instance.key
        ],
    )
    .with_context(|| format!("cannot list this server as @{}", instance.handle))?;
    Ok(())
}

pub fn set_listing_state(conn: &Connection, id: i64, state: ListingState) -> Result<()> {
    conn.execute(
        "UPDATE directory_instances SET state = ?2, decided_at = ?3 WHERE id = ?1",
        params![id, listing_state_str(state), now()],
    )?;
    Ok(())
}

pub fn delete_listing(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM directory_instances WHERE id = ?1", [id])?;
    Ok(())
}

/// A new session of `user_id`, opened through the trusted `device` if
/// one: it ends when the device is taken back.
pub fn create_session(
    conn: &Connection,
    token_hash: &str,
    user_id: i64,
    device: Option<i64>,
) -> Result<()> {
    let now = now();
    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![token_hash, user_id, now, now + SESSION_SECONDS, device],
    )?;
    Ok(())
}

/// The user behind a session token, if the session exists, has not
/// expired, and the account may still log in.
/// Keeps a new API key of `user_id`'s (its SHA-256): its number.
pub fn create_api_key(
    conn: &Connection,
    user_id: i64,
    name: &str,
    key_hash: &str,
    scope: rustine_net::keys::Scope,
    now: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO api_keys (user_id, name, key_hash, scope, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![user_id, name, key_hash, scope.as_str(), now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The API keys there are, the latest first.
pub fn api_keys(conn: &Connection) -> Result<Vec<rustine_net::keys::ApiKey>> {
    let mut query = conn.prepare(
        "SELECT k.id, k.name, k.scope, u.username, k.created_at, k.used_at
         FROM api_keys k JOIN users u ON u.id = k.user_id ORDER BY k.id DESC",
    )?;
    let rows = query.query_map([], |r| {
        Ok(rustine_net::keys::ApiKey {
            id: r.get(0)?,
            name: r.get(1)?,
            scope: rustine_net::keys::Scope::from_text(&r.get::<_, String>(2)?),
            owner: r.get(3)?,
            created_at: r.get(4)?,
            used_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whose key `id` is, if it is.
pub fn api_key_owner(conn: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT user_id FROM api_keys WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn delete_api_key(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM api_keys WHERE id = ?1", [id])? == 1)
}

/// The administrator an API key of `scope` stands for, while they are one
/// and active; the key's use noted.
pub fn api_key_admin(
    conn: &Connection,
    key_hash: &str,
    scope: rustine_net::keys::Scope,
    now: i64,
) -> Result<Option<User>> {
    let user = conn
        .query_row(
            &format!(
                "SELECT {USER_COLUMNS} FROM api_keys k JOIN users u ON u.id = k.user_id
                 WHERE k.key_hash = ?1 AND k.scope = ?2 AND u.is_admin AND u.state = 'active'"
            ),
            params![key_hash, scope.as_str()],
            user_from,
        )
        .optional()?;
    if user.is_some() {
        conn.execute(
            "UPDATE api_keys SET used_at = ?2 WHERE key_hash = ?1",
            params![key_hash, now],
        )?;
    }
    Ok(user)
}

pub fn session_user(conn: &Connection, token_hash: &str) -> Result<Option<User>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {USER_COLUMNS} FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.state = 'active'"
            ),
            params![token_hash, now()],
            user_from,
        )
        .optional()?)
}

pub fn delete_session(conn: &Connection, token_hash: &str) -> Result<()> {
    conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash])?;
    Ok(())
}

/// Ends the user's sessions, all of them or all but one.
pub fn delete_sessions(conn: &Connection, user_id: i64, except: Option<&str>) -> Result<()> {
    conn.execute(
        "DELETE FROM sessions WHERE user_id = ?1 AND (?2 IS NULL OR token_hash <> ?2)",
        params![user_id, except],
    )?;
    Ok(())
}

pub fn purge_expired_sessions(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now()])?)
}

/// An account's authenticator app: its sealed secret, whether its first
/// code came.
pub struct TotpRow {
    pub secret: Vec<u8>,
    pub confirmed: bool,
}

pub fn totp(conn: &Connection, user_id: i64) -> Result<Option<TotpRow>> {
    Ok(conn
        .query_row(
            "SELECT secret, confirmed_at IS NOT NULL FROM mfa_totp WHERE user_id = ?1",
            [user_id],
            |row| {
                Ok(TotpRow {
                    secret: row.get(0)?,
                    confirmed: row.get(1)?,
                })
            },
        )
        .optional()?)
}

/// An app to add, its secret sealed: replaces one not confirmed yet.
pub fn put_pending_totp(conn: &Connection, user_id: i64, sealed: &[u8], now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO mfa_totp (user_id, secret, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (user_id) DO UPDATE SET secret = ?2, last_step = 0, created_at = ?3
         WHERE confirmed_at IS NULL",
        params![user_id, sealed, now],
    )?;
    Ok(())
}

/// Takes the code of `step` as served: false if a code of that step, or of
/// a later one, already did. Confirms the app with its first code.
pub fn serve_totp_step(conn: &Connection, user_id: i64, step: i64, now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE mfa_totp SET last_step = ?2, confirmed_at = IFNULL(confirmed_at, ?3)
         WHERE user_id = ?1 AND last_step < ?2",
        params![user_id, step, now],
    )? == 1)
}

/// Whether the account has a second factor: an app, or a passkey.
pub fn has_second_factor(conn: &Connection, user_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM mfa_totp WHERE user_id = ?1 AND confirmed_at IS NOT NULL)
             OR EXISTS (SELECT 1 FROM mfa_passkeys WHERE user_id = ?1)",
        [user_id],
        |row| row.get(0),
    )?)
}

/// Whether the account's app gives codes.
pub fn has_app(conn: &Connection, user_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM mfa_totp WHERE user_id = ?1 AND confirmed_at IS NOT NULL)",
        [user_id],
        |row| row.get(0),
    )?)
}

/// Takes the account's app away, and nothing else.
pub fn remove_app(conn: &Connection, user_id: i64) -> Result<()> {
    conn.execute("DELETE FROM mfa_totp WHERE user_id = ?1", [user_id])?;
    Ok(())
}

/// A passkey of an account, as kept.
pub struct PasskeyRow {
    pub id: i64,
    pub name: String,
    /// WebAuthn's credential, JSON.
    pub credential: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

pub fn add_passkey(
    conn: &Connection,
    user_id: i64,
    name: &str,
    credential: &str,
    now: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO mfa_passkeys (user_id, name, credential, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![user_id, name, credential, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The account's passkeys, the oldest first.
pub fn passkeys(conn: &Connection, user_id: i64) -> Result<Vec<PasskeyRow>> {
    let mut query = conn.prepare(
        "SELECT id, name, credential, created_at, last_used_at FROM mfa_passkeys
         WHERE user_id = ?1 ORDER BY id",
    )?;
    let rows = query
        .query_map([user_id], |row| {
            Ok(PasskeyRow {
                id: row.get(0)?,
                name: row.get(1)?,
                credential: row.get(2)?,
                created_at: row.get(3)?,
                last_used_at: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// A passkey served: its counter, as WebAuthn updated it.
pub fn passkey_used(conn: &Connection, id: i64, credential: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE mfa_passkeys SET credential = ?2, last_used_at = ?3 WHERE id = ?1",
        params![id, credential, now],
    )?;
    Ok(())
}

pub fn remove_passkey(conn: &Connection, user_id: i64, id: i64) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM mfa_passkeys WHERE id = ?1 AND user_id = ?2",
        params![id, user_id],
    )? == 1)
}

/// Whether the database holds anything sealed with the server's key.
pub fn has_sealed_secrets(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM mfa_totp) OR EXISTS (SELECT 1 FROM mfa_recovery)
             OR EXISTS (SELECT 1 FROM strava_links WHERE tokens_sealed IS NOT NULL)",
        [],
        |row| row.get(0),
    )?)
}

/// New recovery codes, as their tags: the old ones are good no more.
pub fn set_recovery_codes(conn: &Connection, user_id: i64, tags: &[[u8; 32]]) -> Result<()> {
    conn.execute("DELETE FROM mfa_recovery WHERE user_id = ?1", [user_id])?;
    for tag in tags {
        conn.execute(
            "INSERT OR IGNORE INTO mfa_recovery (user_id, tag) VALUES (?1, ?2)",
            params![user_id, tag.as_slice()],
        )?;
    }
    Ok(())
}

/// Uses the recovery code of this tag: false if it is none of the
/// account's, or was used.
pub fn use_recovery_code(
    conn: &Connection,
    user_id: i64,
    tag: &[u8; 32],
    now: i64,
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE mfa_recovery SET used_at = ?3
         WHERE user_id = ?1 AND tag = ?2 AND used_at IS NULL",
        params![user_id, tag.as_slice(), now],
    )? == 1)
}

pub fn recovery_codes_left(conn: &Connection, user_id: i64) -> Result<u32> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM mfa_recovery WHERE user_id = ?1 AND used_at IS NULL",
        [user_id],
        |row| row.get(0),
    )?)
}

/// Keeps a session opened through a trusted device when the device goes.
pub fn detach_session(conn: &Connection, token_hash: &str) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET device_id = NULL WHERE token_hash = ?1",
        [token_hash],
    )?;
    Ok(())
}

/// Takes every second factor of the account away, the recovery codes,
/// the trusted devices and the sign-ins waiting with them.
pub fn remove_second_factors(conn: &Connection, user_id: i64) -> Result<()> {
    for table in [
        "mfa_totp",
        "mfa_passkeys",
        "mfa_recovery",
        "trusted_devices",
        "sign_ins",
        "mfa_keep",
    ] {
        conn.execute(
            &format!("DELETE FROM {table} WHERE user_id = ?1"),
            [user_id],
        )?;
    }
    conn.execute(
        "UPDATE users SET mfa_reset_at = NULL WHERE id = ?1",
        [user_id],
    )?;
    Ok(())
}

/// A sign-in waiting for its second factor.
pub struct WaitingSignIn {
    pub user_id: i64,
    pub kind: String,
    pub device: Option<String>,
    pub attempts: u32,
}

#[allow(clippy::too_many_arguments)]
pub fn create_sign_in(
    conn: &Connection,
    id_hash: &str,
    user_id: i64,
    kind: &str,
    device: Option<&str>,
    moving: Option<&str>,
    now: i64,
    expires_at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO sign_ins (id_hash, user_id, kind, device, moving, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id_hash, user_id, kind, device, moving, now, expires_at],
    )?;
    Ok(())
}

/// The keys a sign-in's game gave with the password, to be taken once it
/// is over.
pub fn sign_in_moving(conn: &Connection, id_hash: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT moving FROM sign_ins WHERE id_hash = ?1",
            [id_hash],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

/// The sign-in of this hash, if it still waits; counts an attempt at it.
pub fn attempt_sign_in(
    conn: &Connection,
    id_hash: &str,
    now: i64,
) -> Result<Option<WaitingSignIn>> {
    let updated = conn.execute(
        "UPDATE sign_ins SET attempts = attempts + 1 WHERE id_hash = ?1 AND expires_at > ?2",
        params![id_hash, now],
    )?;
    if updated == 0 {
        return Ok(None);
    }
    Ok(conn
        .query_row(
            "SELECT user_id, kind, device, attempts FROM sign_ins WHERE id_hash = ?1",
            [id_hash],
            |row| {
                Ok(WaitingSignIn {
                    user_id: row.get(0)?,
                    kind: row.get(1)?,
                    device: row.get(2)?,
                    attempts: row.get(3)?,
                })
            },
        )
        .optional()?)
}

/// A game's sign-in, to be approved in a browser: the page is opened with
/// the token of `approval_hash`, and asks for `code`, which the game
/// shows. It waits a little longer.
pub fn ask_approval(
    conn: &Connection,
    id_hash: &str,
    approval_hash: &str,
    code: &str,
    remember: bool,
    expires_at: i64,
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE sign_ins SET approval_hash = ?2, approval_code = ?3, approval_attempts = 0,
             remember = ?4, expires_at = MAX(expires_at, ?5)
         WHERE id_hash = ?1 AND kind = 'game' AND approved_at IS NULL",
        params![id_hash, approval_hash, code, remember, expires_at],
    )? == 1)
}

/// A sign-in a browser is asked to approve.
pub struct Approval {
    pub id_hash: String,
    pub user_id: i64,
    pub device: Option<String>,
    pub code: String,
    pub attempts: u32,
}

/// The sign-in a browser approves with the token of `approval_hash`, if
/// it still waits; counts a try at its code.
pub fn approval(conn: &Connection, approval_hash: &str, now: i64) -> Result<Option<Approval>> {
    let updated = conn.execute(
        "UPDATE sign_ins SET approval_attempts = approval_attempts + 1
         WHERE approval_hash = ?1 AND expires_at > ?2 AND approved_at IS NULL",
        params![approval_hash, now],
    )?;
    if updated == 0 {
        return Ok(None);
    }
    Ok(conn
        .query_row(
            "SELECT id_hash, user_id, device, approval_code, approval_attempts FROM sign_ins
             WHERE approval_hash = ?1",
            [approval_hash],
            |row| {
                Ok(Approval {
                    id_hash: row.get(0)?,
                    user_id: row.get(1)?,
                    device: row.get(2)?,
                    code: row.get(3)?,
                    attempts: row.get(4)?,
                })
            },
        )
        .optional()?)
}

/// The sign-in of `id_hash` is approved: the game that waits for it gets
/// its session.
pub fn approve(conn: &Connection, id_hash: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE sign_ins SET approved_at = ?2, approval_hash = NULL WHERE id_hash = ?1",
        params![id_hash, now],
    )?;
    Ok(())
}

/// Whether the sign-in of `id_hash` is approved yet (and whether to trust
/// the computer then); none when it is no more.
pub fn approved(conn: &Connection, id_hash: &str, now: i64) -> Result<Option<(bool, bool)>> {
    Ok(conn
        .query_row(
            "SELECT approved_at IS NOT NULL, remember FROM sign_ins
             WHERE id_hash = ?1 AND expires_at > ?2",
            params![id_hash, now],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

pub fn delete_sign_in(conn: &Connection, id_hash: &str) -> Result<()> {
    conn.execute("DELETE FROM sign_ins WHERE id_hash = ?1", [id_hash])?;
    Ok(())
}

/// Trusts a device of `user_id` until `expires_at`; its id.
pub fn trust_device(
    conn: &Connection,
    user_id: i64,
    kind: DeviceKind,
    name: &str,
    token_hash: &str,
    now: i64,
    expires_at: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO trusted_devices (user_id, kind, name, token_hash, created_at, last_used_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
        params![user_id, kind.code(), name, token_hash, now, expires_at],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The trusted device of this token, if it belongs to `user_id` and has
/// not expired; marked as used.
pub fn trusted_device(
    conn: &Connection,
    token_hash: &str,
    user_id: i64,
    now: i64,
) -> Result<Option<i64>> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM trusted_devices WHERE token_hash = ?1 AND user_id = ?2 AND expires_at > ?3",
            params![token_hash, user_id, now],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = id {
        conn.execute(
            "UPDATE trusted_devices SET last_used_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
    }
    Ok(id)
}

/// The devices `user_id` trusts, the latest first.
pub fn trusted_devices(conn: &Connection, user_id: i64, now: i64) -> Result<Vec<mfa::Device>> {
    let mut query = conn.prepare(
        "SELECT id, kind, name, created_at, last_used_at, expires_at FROM trusted_devices
         WHERE user_id = ?1 AND expires_at > ?2 ORDER BY created_at DESC, id DESC",
    )?;
    let devices = query
        .query_map(params![user_id, now], |row| {
            Ok(mfa::Device {
                id: row.get(0)?,
                kind: DeviceKind::from_code(&row.get::<_, String>(1)?),
                name: row.get(2)?,
                created_at: row.get(3)?,
                last_used_at: row.get(4)?,
                expires_at: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(devices)
}

/// Takes back a device `user_id` trusted, and the sessions it opened.
pub fn forget_device(conn: &Connection, user_id: i64, id: i64) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM trusted_devices WHERE id = ?1 AND user_id = ?2",
        params![id, user_id],
    )? == 1)
}

/// Forgets the sign-ins and the trusted devices whose time is over.
pub fn purge_mfa(conn: &Connection, now: i64) -> Result<()> {
    conn.execute("DELETE FROM sign_ins WHERE expires_at <= ?1", [now])?;
    conn.execute("DELETE FROM trusted_devices WHERE expires_at <= ?1", [now])?;
    conn.execute("DELETE FROM mfa_keep WHERE expires_at <= ?1", [now])?;
    Ok(())
}

/// When the account was last asked to add a second factor.
pub fn mfa_prompted_at(conn: &Connection, user_id: i64) -> Result<Option<i64>> {
    Ok(conn.query_row(
        "SELECT mfa_prompted_at FROM users WHERE id = ?1",
        [user_id],
        |row| row.get(0),
    )?)
}

pub fn set_mfa_prompted(conn: &Connection, user_id: i64, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET mfa_prompted_at = ?2 WHERE id = ?1",
        params![user_id, now],
    )?;
    Ok(())
}

/// When the account's second factors go, as whoever runs the server
/// asked; none, they stay.
pub fn mfa_reset_at(conn: &Connection, user_id: i64) -> Result<Option<i64>> {
    Ok(conn.query_row(
        "SELECT mfa_reset_at FROM users WHERE id = ?1",
        [user_id],
        |row| row.get(0),
    )?)
}

/// Asks for the account's second factors to go at `at`, its owner able to
/// keep them with the token of `keep_hash` until then.
pub fn ask_mfa_reset(conn: &Connection, user_id: i64, at: i64, keep_hash: &str) -> Result<()> {
    conn.execute(
        "UPDATE users SET mfa_reset_at = ?2 WHERE id = ?1",
        params![user_id, at],
    )?;
    conn.execute("DELETE FROM mfa_keep WHERE user_id = ?1", [user_id])?;
    conn.execute(
        "INSERT INTO mfa_keep (token_hash, user_id, expires_at) VALUES (?1, ?2, ?3)",
        params![keep_hash, user_id, at],
    )?;
    Ok(())
}

/// The account keeps its second factors: whatever was asked is off.
/// Whether something was.
pub fn keep_second_factors(conn: &Connection, user_id: i64) -> Result<bool> {
    conn.execute("DELETE FROM mfa_keep WHERE user_id = ?1", [user_id])?;
    Ok(conn.execute(
        "UPDATE users SET mfa_reset_at = NULL WHERE id = ?1 AND mfa_reset_at IS NOT NULL",
        [user_id],
    )? == 1)
}

/// The account a mailed "keep them" token stands for, if it still does.
pub fn keeping(conn: &Connection, keep_hash: &str, now: i64) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT user_id FROM mfa_keep WHERE token_hash = ?1 AND expires_at > ?2",
            params![keep_hash, now],
            |row| row.get(0),
        )
        .optional()?)
}

/// The accounts whose second factors go now.
pub fn mfa_resets_due(conn: &Connection, now: i64) -> Result<Vec<i64>> {
    let mut query =
        conn.prepare("SELECT id FROM users WHERE mfa_reset_at IS NOT NULL AND mfa_reset_at <= ?1")?;
    let ids = query
        .query_map([now], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// Writes an event in `user_id`'s security journal.
pub fn record_event(conn: &Connection, user_id: i64, event: &Event) -> Result<()> {
    conn.execute(
        "INSERT INTO security_events (user_id, at, kind, actor, actor_name, ip)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            user_id,
            event.at,
            event.kind.code(),
            event.by.code(),
            event.by_name,
            event.ip
        ],
    )?;
    Ok(())
}

/// The latest events of `user_id`'s security journal, the latest first.
pub fn security_events(conn: &Connection, user_id: i64) -> Result<Vec<Event>> {
    let mut query = conn.prepare(
        "SELECT at, kind, actor, actor_name, ip FROM security_events
         WHERE user_id = ?1 ORDER BY at DESC, id DESC LIMIT ?2",
    )?;
    let events = query
        .query_map(params![user_id, security::EVENTS_SHOWN as i64], |row| {
            Ok(Event {
                at: row.get(0)?,
                kind: EventKind::from_code(&row.get::<_, String>(1)?),
                by: Actor::from_code(&row.get::<_, String>(2)?),
                by_name: row.get(3)?,
                ip: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(events)
}

/// When `user_id`'s journal last said `kind`, if it ever did.
pub fn last_event(conn: &Connection, user_id: i64, kind: EventKind) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT MAX(at) FROM security_events WHERE user_id = ?1 AND kind = ?2",
            params![user_id, kind.code()],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

/// Forgets the events older than a year, before `now`.
pub fn purge_old_events(conn: &Connection, now: i64) -> Result<usize> {
    Ok(conn.execute(
        "DELETE FROM security_events WHERE at < ?1",
        [now - security::KEPT_SECONDS],
    )?)
}

/// What a list says of a route, its author's name (an active member's)
/// with it.
const ROUTE_COLUMNS: &str = "r.id, r.name, r.country, r.length_m, r.climb_m, r.sha256, \
     r.size, r.updated_at, a.display_name";
const ROUTE_TABLES: &str =
    "routes r LEFT JOIN users a ON a.id = r.author_id AND a.state = 'active'";

/// The routes shared with the members, by name, with their posters.
pub fn routes(conn: &Connection) -> Result<Vec<rustine_net::routes::SharedRoute>> {
    let mut query = conn.prepare(&format!(
        "SELECT {ROUTE_COLUMNS} FROM {ROUTE_TABLES} ORDER BY r.name"
    ))?;
    let rows = query.query_map([], route_of)?;
    let mut routes: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
    let mut posters = posters_of(conn, None)?;
    for route in &mut routes {
        route.posters = posters.remove(&route.id).unwrap_or_default();
    }
    Ok(routes)
}

pub fn route(conn: &Connection, id: i64) -> Result<Option<rustine_net::routes::SharedRoute>> {
    let route = conn
        .query_row(
            &format!("SELECT {ROUTE_COLUMNS} FROM {ROUTE_TABLES} WHERE r.id = ?1"),
            [id],
            route_of,
        )
        .optional()?;
    Ok(match route {
        Some(mut route) => {
            route.posters = posters_of(conn, Some(id))?.remove(&id).unwrap_or_default();
            Some(route)
        }
        None => None,
    })
}

/// The posters of a route, or of them all, by route and language.
fn posters_of(
    conn: &Connection,
    route: Option<i64>,
) -> Result<std::collections::HashMap<i64, Vec<rustine_net::routes::Poster>>> {
    let mut query = conn.prepare(
        "SELECT route_id, lang, sha256, size FROM route_posters \
         WHERE ?1 IS NULL OR route_id = ?1 ORDER BY route_id, lang",
    )?;
    let rows = query.query_map([route], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            rustine_net::routes::Poster {
                lang: r.get(1)?,
                sha256: r.get(2)?,
                size: r.get::<_, i64>(3)?.max(0) as u64,
            },
        ))
    })?;
    let mut all = std::collections::HashMap::<i64, Vec<_>>::new();
    for row in rows {
        let (id, poster) = row?;
        all.entry(id).or_default().push(poster);
    }
    Ok(all)
}

/// Keeps what a route's poster in `lang` is, once its picture is in place.
pub fn put_poster(
    conn: &Connection,
    route: i64,
    poster: &rustine_net::routes::Poster,
    at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO route_posters (route_id, lang, sha256, size, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(route_id, lang) DO UPDATE SET sha256 = excluded.sha256, \
             size = excluded.size, updated_at = excluded.updated_at",
        params![route, poster.lang, poster.sha256, poster.size as i64, at],
    )?;
    Ok(())
}

fn home_shot_from(row: &Row<'_>) -> rusqlite::Result<crate::home::Kept> {
    use rustine_net::home::Format;
    Ok(crate::home::Kept {
        id: row.get(0)?,
        format: Format::from_text(&row.get::<_, String>(1)?),
        size: row.get::<_, i64>(2)?.max(0) as u64,
        large: row
            .get::<_, Option<String>>(3)?
            .map(|format| Format::from_text(&format)),
        alts: row.get(4)?,
        created_at: row.get(5)?,
    })
}

const HOME_SHOT_COLUMNS: &str = "id, format, size, large_format, alts, created_at";

/// The pictures an administrator gave the home page, in the order they
/// came.
pub fn home_shots(conn: &Connection) -> Result<Vec<crate::home::Kept>> {
    let mut query = conn.prepare(&format!(
        "SELECT {HOME_SHOT_COLUMNS} FROM home_shots ORDER BY id"
    ))?;
    let rows = query.query_map([], home_shot_from)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn home_shot(conn: &Connection, id: i64) -> Result<Option<crate::home::Kept>> {
    Ok(conn
        .query_row(
            &format!("SELECT {HOME_SHOT_COLUMNS} FROM home_shots WHERE id = ?1"),
            [id],
            home_shot_from,
        )
        .optional()?)
}

/// Lists a new picture of the home page: its number.
pub fn add_home_shot(
    conn: &Connection,
    format: rustine_net::home::Format,
    size: u64,
    now: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO home_shots (format, size, created_at) VALUES (?1, ?2, ?3)",
        params![format.as_str(), size as i64, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// A picture of the home page has the same twice as large, kept as
/// `format`.
pub fn set_home_shot_large(
    conn: &Connection,
    id: i64,
    format: rustine_net::home::Format,
) -> Result<()> {
    conn.execute(
        "UPDATE home_shots SET large_format = ?2 WHERE id = ?1",
        params![id, format.as_str()],
    )?;
    Ok(())
}

/// What a picture of the home page shows, by language, as JSON: whether
/// there is such a picture.
pub fn set_home_shot_alts(conn: &Connection, id: i64, alts: Option<&str>) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE home_shots SET alts = ?2 WHERE id = ?1",
        params![id, alts],
    )? > 0)
}

/// Takes a picture of the home page off the list: what it was.
pub fn delete_home_shot(conn: &Connection, id: i64) -> Result<Option<crate::home::Kept>> {
    let kept = home_shot(conn, id)?;
    conn.execute("DELETE FROM home_shots WHERE id = ?1", [id])?;
    Ok(kept)
}

/// Forgets a route's poster in `lang`: whether it had one.
pub fn delete_poster(conn: &Connection, route: i64, lang: &str) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM route_posters WHERE route_id = ?1 AND lang = ?2",
        params![route, lang],
    )? > 0)
}

fn route_of(row: &rusqlite::Row) -> rusqlite::Result<rustine_net::routes::SharedRoute> {
    Ok(rustine_net::routes::SharedRoute {
        id: row.get(0)?,
        name: row.get(1)?,
        country: row.get(2)?,
        length_m: row.get::<_, f64>(3)? as f32,
        climb_m: row.get::<_, f64>(4)? as f32,
        sha256: row.get(5)?,
        size: row.get::<_, i64>(6)?.max(0) as u64,
        updated_at: row.get(7)?,
        author: row.get(8)?,
        posters: Vec::new(),
    })
}

/// Shares a route, or replaces the one of the same name: its number. A
/// route made of a member's track says whose (`author`); replaced
/// without saying, it still does.
pub fn put_route(
    conn: &Connection,
    route: &rustine_net::routes::SharedRoute,
    by: i64,
    author: Option<i64>,
) -> Result<i64> {
    Ok(conn.query_row(
        "INSERT INTO routes (name, country, length_m, climb_m, sha256, size, added_by, updated_at,
             author_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(name) DO UPDATE SET country = excluded.country,
             length_m = excluded.length_m, climb_m = excluded.climb_m,
             sha256 = excluded.sha256, size = excluded.size,
             added_by = excluded.added_by, updated_at = excluded.updated_at,
             author_id = COALESCE(excluded.author_id, routes.author_id)
         RETURNING id",
        rusqlite::params![
            route.name,
            route.country,
            f64::from(route.length_m),
            f64::from(route.climb_m),
            route.sha256,
            route.size as i64,
            by,
            route.updated_at,
            author
        ],
        |row| row.get(0),
    )?)
}

/// What a player lets their game tell.
pub fn consent(conn: &Connection, user_id: i64) -> Result<Consent> {
    let bits: i64 = conn.query_row(
        "SELECT telemetry FROM users WHERE id = ?1",
        [user_id],
        |r| r.get(0),
    )?;
    Ok(Consent::from_bits(bits))
}

/// What a player now lets their game tell: what was kept of a kind they
/// no longer do is erased.
pub fn set_consent(conn: &Connection, user_id: i64, consent: Consent) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE users SET telemetry = ?2 WHERE id = ?1",
        params![user_id, consent.bits()],
    )?;
    if !consent.any() {
        tx.execute("DELETE FROM telemetry WHERE user_id = ?1", [user_id])?;
    } else {
        if !consent.devices {
            tx.execute(
                "UPDATE telemetry SET devices = NULL WHERE user_id = ?1",
                [user_id],
            )?;
        }
        if !consent.usage {
            tx.execute(
                "UPDATE telemetry SET settings = NULL, menus_s = 0, riding_s = 0, rides = 0 \
                 WHERE user_id = ?1",
                [user_id],
            )?;
        }
        if !consent.system {
            tx.execute(
                "UPDATE telemetry SET system = NULL WHERE user_id = ?1",
                [user_id],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// What a report brought of a computer, as it is kept: each kind as JSON
/// (none: what was kept stays), the time played to add.
pub struct Telemetry<'a> {
    pub computer: &'a str,
    pub version: &'a str,
    pub system: Option<String>,
    pub devices: Option<String>,
    pub settings: Option<String>,
    pub menus_s: u32,
    pub riding_s: u32,
    pub rides: u32,
}

/// Keeps what a report told of a computer.
pub fn keep_telemetry(
    conn: &Connection,
    user_id: i64,
    told: &Telemetry<'_>,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO telemetry (user_id, computer, version, system, devices, settings, menus_s, \
         riding_s, rides, first_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10) \
         ON CONFLICT(user_id, computer) DO UPDATE SET version = excluded.version, \
             system = COALESCE(excluded.system, telemetry.system), \
             devices = COALESCE(excluded.devices, telemetry.devices), \
             settings = COALESCE(excluded.settings, telemetry.settings), \
             menus_s = telemetry.menus_s + excluded.menus_s, \
             riding_s = telemetry.riding_s + excluded.riding_s, \
             rides = telemetry.rides + excluded.rides, \
             updated_at = excluded.updated_at",
        params![
            user_id,
            told.computer,
            told.version,
            told.system,
            told.devices,
            told.settings,
            told.menus_s,
            told.riding_s,
            told.rides,
            now
        ],
    )?;
    Ok(())
}

/// What is kept of the players' computers, the latest first: for the
/// administrators.
pub fn kept_telemetry(conn: &Connection, limit: i64) -> Result<Vec<Kept>> {
    let mut query = conn.prepare(
        "SELECT u.username, u.display_name, u.country, t.computer, t.version, t.first_at, \
         t.updated_at, t.system, t.devices, t.settings, t.menus_s, t.riding_s, t.rides \
         FROM telemetry t JOIN users u ON u.id = t.user_id \
         ORDER BY t.updated_at DESC LIMIT ?1",
    )?;
    let rows = query.query_map([limit], |r| {
        let json = |k: usize| -> rusqlite::Result<Option<String>> { r.get(k) };
        let system = json(7)?.and_then(|s| serde_json::from_str::<System>(&s).ok());
        let devices = json(8)?
            .and_then(|s| serde_json::from_str::<Vec<Device>>(&s).ok())
            .unwrap_or_default();
        let settings = json(9)?.and_then(|s| serde_json::from_str(&s).ok());
        let (menus_s, riding_s, rides): (u32, u32, u32) = (r.get(10)?, r.get(11)?, r.get(12)?);
        let usage = (settings.is_some() || menus_s + riding_s + rides > 0).then(|| Usage {
            menus_s,
            riding_s,
            rides,
            settings: settings.unwrap_or_default(),
        });
        Ok(Kept {
            rider: rider_from(r, 0)?,
            computer: r.get(3)?,
            version: r.get(4)?,
            first_at: r.get(5)?,
            updated_at: r.get(6)?,
            system,
            devices,
            usage,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

const PROPOSAL_COLUMNS: &str = "p.id, p.name, p.note, p.points, p.length_m, p.created_at, \
     p.state, p.decided_at, r.name, p.answer, u.username, u.display_name, u.country, p.user_id";
const PROPOSAL_TABLES: &str =
    "proposals p JOIN users u ON u.id = p.user_id LEFT JOIN routes r ON r.id = p.route_id";

/// A proposal, and whose it is (its member's number).
fn proposal_of(row: &Row<'_>) -> rusqlite::Result<(Proposal, i64)> {
    Ok((
        Proposal {
            id: row.get(0)?,
            name: row.get(1)?,
            note: row.get(2)?,
            points: row.get(3)?,
            length_m: row.get::<_, f64>(4)? as f32,
            created_at: row.get(5)?,
            state: ProposalState::from_text(&row.get::<_, String>(6)?),
            decided_at: row.get(7)?,
            route: row.get(8)?,
            answer: row.get(9)?,
            from: Some(rider_from(row, 10)?),
        },
        row.get(13)?,
    ))
}

/// What a member proposes: its track `gpx`, gzipped. Its number.
#[allow(clippy::too_many_arguments)]
pub fn keep_proposal(
    conn: &Connection,
    user_id: i64,
    name: &str,
    note: &str,
    points: u32,
    length_m: f64,
    gpx: &[u8],
    now: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO proposals (user_id, name, note, points, length_m, gpx, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![user_id, name, note, points, length_m, gpx, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// How many proposals of a member wait for a decision.
pub fn waiting_proposals(conn: &Connection, user_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM proposals WHERE user_id = ?1 AND state = 'waiting'",
        [user_id],
        |r| r.get(0),
    )?)
}

/// A member's proposals, the latest first, as they see them.
pub fn proposals_of(conn: &Connection, user_id: i64) -> Result<Vec<Proposal>> {
    let mut query = conn.prepare(&format!(
        "SELECT {PROPOSAL_COLUMNS} FROM {PROPOSAL_TABLES} WHERE p.user_id = ?1 \
         ORDER BY p.created_at DESC, p.id DESC"
    ))?;
    let rows = query.query_map([user_id], proposal_of)?;
    rows.map(|row| {
        row.map(|(proposal, _)| Proposal {
            from: None,
            ..proposal
        })
    })
    .collect::<rusqlite::Result<_>>()
    .map_err(Into::into)
}

/// Every proposal, those waiting first, then the latest, with who
/// proposed it: for the administrators.
pub fn all_proposals(conn: &Connection, limit: i64) -> Result<Vec<Proposal>> {
    let mut query = conn.prepare(&format!(
        "SELECT {PROPOSAL_COLUMNS} FROM {PROPOSAL_TABLES} \
         ORDER BY p.state <> 'waiting', p.created_at DESC, p.id DESC LIMIT ?1"
    ))?;
    let rows = query.query_map([limit], |row| proposal_of(row).map(|(p, _)| p))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// One proposal, and whose it is.
pub fn proposal(conn: &Connection, id: i64) -> Result<Option<(Proposal, i64)>> {
    Ok(conn
        .query_row(
            &format!("SELECT {PROPOSAL_COLUMNS} FROM {PROPOSAL_TABLES} WHERE p.id = ?1"),
            [id],
            proposal_of,
        )
        .optional()?)
}

/// A proposal's track, gzipped, while it is kept.
pub fn proposal_gpx(conn: &Connection, id: i64) -> Result<Option<Vec<u8>>> {
    Ok(conn
        .query_row("SELECT gpx FROM proposals WHERE id = ?1", [id], |r| {
            r.get::<_, Option<Vec<u8>>>(0)
        })
        .optional()?
        .flatten())
}

/// An administrator decided: the proposal is published as `route_id`, or
/// declined with `answer`; its track is let go. Whether it was waiting.
pub fn decide_proposal(
    conn: &Connection,
    id: i64,
    state: ProposalState,
    route_id: Option<i64>,
    answer: Option<&str>,
    now: i64,
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE proposals SET state = ?2, route_id = ?3, answer = ?4, decided_at = ?5, \
         gpx = NULL WHERE id = ?1 AND state = 'waiting'",
        params![id, state.as_str(), route_id, answer, now],
    )? > 0)
}

/// Stops sharing a route: whether there was one.
pub fn delete_route(conn: &Connection, id: i64) -> Result<bool> {
    // Its number may serve another one day: that one is new then.
    conn.execute("DELETE FROM route_news WHERE route_id = ?1", [id])?;
    Ok(conn.execute("DELETE FROM routes WHERE id = ?1", [id])? > 0)
}

/// What ranks a ride's best lap on a board: its hundredths of a second,
/// or for a ride kept before they were, its tenths, or before those its
/// seconds, made hundredths.
pub const LAP_KEY: &str = "COALESCE(a.best_cs, a.best_ds * 10, a.best_s * 100)";

/// Each active rider's best time on a route since `since`, the fastest
/// first, `limit` of them.
fn best_times(conn: &Connection, room: &str, since: i64, limit: i64) -> Result<Vec<Time>> {
    // The ride's seconds and start are the ones of the row its rider's
    // best was in.
    let mut query = conn.prepare(&format!(
        "SELECT u.username, u.display_name, u.country, MIN({LAP_KEY}), a.best_s, a.best_ds, \
         a.started_at, a.best_cs \
         FROM activities a JOIN users u ON u.id = a.user_id AND u.state = 'active' \
         WHERE a.room = ?1 AND a.best_s IS NOT NULL AND a.started_at >= ?2 \
         GROUP BY a.user_id ORDER BY MIN({LAP_KEY}), a.started_at, u.username LIMIT ?3"
    ))?;
    let rows = query.query_map(params![room, since, limit], |r| {
        Ok((
            rider_from(r, 0)?,
            r.get::<_, u32>(4)?,
            r.get::<_, Option<u32>>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, Option<u32>>(7)?,
        ))
    })?;
    let mut times = Vec::new();
    for (k, row) in rows.enumerate() {
        let (rider, time_s, time_ds, at, time_cs) = row?;
        times.push(Time {
            rank: k as u32 + 1,
            rider,
            time_s,
            at,
            time_ds,
            time_cs,
        });
    }
    Ok(times)
}

/// A rider's own best time on a route since `since`, and where it stands
/// among every active rider's.
fn own_time(conn: &Connection, room: &str, user_id: i64, since: i64) -> Result<Option<Time>> {
    let best = conn
        .query_row(
            &format!(
                "SELECT u.username, u.display_name, u.country, MIN({LAP_KEY}), a.best_s, \
                 a.best_ds, a.started_at, a.best_cs \
                 FROM activities a JOIN users u ON u.id = a.user_id AND u.state = 'active' \
                 WHERE a.room = ?1 AND a.user_id = ?2 AND a.best_s IS NOT NULL \
                 AND a.started_at >= ?3 GROUP BY a.user_id"
            ),
            params![room, user_id, since],
            |r| {
                Ok((
                    rider_from(r, 0)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, u32>(4)?,
                    r.get::<_, Option<u32>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<u32>>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((rider, key, time_s, time_ds, at, time_cs)) = best else {
        return Ok(None);
    };
    let faster: u32 = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM (SELECT MIN({LAP_KEY}) AS best FROM activities a \
             JOIN users u ON u.id = a.user_id AND u.state = 'active' \
             WHERE a.room = ?1 AND a.best_s IS NOT NULL AND a.started_at >= ?2 \
             AND a.user_id <> ?3 GROUP BY a.user_id) WHERE best < ?4"
        ),
        params![room, since, user_id, key],
        |r| r.get(0),
    )?;
    Ok(Some(Time {
        rank: faster + 1,
        rider,
        time_s,
        at,
        time_ds,
        time_cs,
    }))
}

/// What a route's riders think of it: their stars, counted and averaged
/// (active riders only), and `user_id`'s own.
pub fn rating(conn: &Connection, room: &str, user_id: i64) -> Result<Rating> {
    let (count, average): (u32, Option<f64>) = conn.query_row(
        "SELECT COUNT(*), AVG(r.stars) FROM ratings r \
         JOIN users u ON u.id = r.user_id AND u.state = 'active' WHERE r.room = ?1",
        [room],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mine = conn
        .query_row(
            "SELECT stars FROM ratings WHERE room = ?1 AND user_id = ?2",
            params![room, user_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Rating {
        count,
        average: average.unwrap_or(0.0) as f32,
        mine,
    })
}

/// A route's board, as `user_id` sees it at `now`.
pub fn board(conn: &Connection, room: &str, user_id: i64, now: i64) -> Result<Board> {
    let recent = now - RECENT_DAYS * 86_400;
    let size = BOARD_SIZE as i64;
    Ok(Board {
        recent: best_times(conn, room, recent, size)?,
        ever: best_times(conn, room, i64::MIN, size)?,
        mine_recent: own_time(conn, room, user_id, recent)?,
        mine_ever: own_time(conn, room, user_id, i64::MIN)?,
        rating: rating(conn, room, user_id)?,
        climbs: climbers(conn, room, user_id, recent)?,
    })
}

/// A route's climbs, each with the fastest active rider up it since
/// `since` and `user_id`'s own best, along the road.
fn climbers(conn: &Connection, room: &str, user_id: i64, since: i64) -> Result<Vec<ClimbBoard>> {
    // Each rider's best up each climb, the fastest first.
    let mut query = conn.prepare(
        "SELECT c.from_m, c.to_m, a.user_id, u.username, u.display_name, u.country, \
         MIN(c.time_s), a.started_at \
         FROM climb_times c JOIN activities a ON a.id = c.activity_id \
         JOIN users u ON u.id = a.user_id AND u.state = 'active' \
         WHERE c.room = ?1 AND a.started_at >= ?2 \
         GROUP BY c.from_m, c.to_m, a.user_id \
         ORDER BY c.from_m, c.to_m, MIN(c.time_s), a.started_at, u.username",
    )?;
    let rows = query.query_map(params![room, since], |r| {
        Ok((
            Climb {
                from_m: r.get(0)?,
                to_m: r.get(1)?,
            },
            r.get::<_, i64>(2)?,
            rider_from(r, 3)?,
            r.get::<_, u32>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let mut boards: Vec<ClimbBoard> = Vec::new();
    let mut rank = 0;
    for row in rows {
        let (climb, who, rider, time_s, at) = row?;
        if boards.last().is_none_or(|board| board.climb != climb) {
            rank = 0;
        }
        rank += 1;
        let time = Time {
            rank,
            rider,
            time_s,
            at,
            time_ds: None,
            time_cs: None,
        };
        match boards.last_mut() {
            Some(board) if board.climb == climb => {
                if who == user_id {
                    board.mine = Some(time);
                }
            }
            _ => {
                let mine = (who == user_id).then(|| time.clone());
                boards.push(ClimbBoard {
                    climb,
                    leader: time,
                    mine,
                });
            }
        }
    }
    Ok(boards)
}

/// The stars `user_id` gives a route: their last word counts.
pub fn rate(conn: &Connection, user_id: i64, room: &str, stars: u8, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO ratings (room, user_id, stars, rated_at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(room, user_id) DO UPDATE SET stars = excluded.stars, \
         rated_at = excluded.rated_at",
        params![room, user_id, stars, now],
    )?;
    Ok(())
}

/// Where a report stands: as an administrator said, else as `done` says
/// (a report kept before there were statuses).
const REPORT_STATUS: &str = "COALESCE(r.status, CASE WHEN r.done THEN 'done' ELSE 'received' END)";

/// How many columns `report_columns` names: where what a query adds
/// starts.
const REPORT_COLUMN_COUNT: usize = 18;

fn report_columns() -> String {
    format!(
        "r.id, r.kind, u.username, u.display_name, u.country, r.created_at, r.text, \
         r.version, r.system, r.route, r.problem, r.log IS NOT NULL, r.done, {REPORT_STATUS}, \
         r.answer, r.answered_at, r.place, \
         EXISTS (SELECT 1 FROM report_pictures p WHERE p.report_id = r.id)"
    )
}

/// A place as it is kept; none where it does not read.
fn place_from(json: Option<String>) -> Option<Place> {
    json.and_then(|json| serde_json::from_str(&json).ok())
}

fn report_from(row: &Row<'_>) -> rusqlite::Result<Report> {
    Ok(Report {
        id: row.get(0)?,
        kind: ReportKind::from_text(&row.get::<_, String>(1)?),
        from: rider_from(row, 2)?,
        created_at: row.get(5)?,
        text: row.get(6)?,
        version: row.get(7)?,
        system: row.get(8)?,
        route: row.get(9)?,
        problem: row.get(10)?,
        has_log: row.get(11)?,
        log: None,
        done: row.get(12)?,
        status: ReportStatus::from_text(&row.get::<_, String>(13)?),
        answer: row.get(14)?,
        answered_at: row.get(15)?,
        place: place_from(row.get(16)?),
        has_picture: row.get(17)?,
    })
}

/// Keeps what a player tells the administrators, with the end of their
/// game's log as `log`, compressed: its number.
pub fn keep_report(
    conn: &Connection,
    user_id: i64,
    report: &NewReport,
    log: Option<&[u8]>,
    now: i64,
) -> Result<i64> {
    let place = report
        .place
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    conn.execute(
        "INSERT INTO reports (user_id, kind, text, version, system, route, problem, log, \
         created_at, place) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            user_id,
            report.kind.as_str(),
            report.text,
            report.version,
            report.system,
            report.route,
            report.problem,
            log,
            now,
            place
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// What became of a picture sent for a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKept {
    Kept,
    /// No report of this number from this player.
    NoReport,
    /// It has one already.
    Already,
}

/// Keeps the picture of `user_id`'s report `id`, of `media_type`: only
/// theirs, and only once.
pub fn keep_report_picture(
    conn: &Connection,
    id: i64,
    user_id: i64,
    media_type: &str,
    data: &[u8],
    now: i64,
) -> Result<PictureKept> {
    let theirs: Option<i64> = conn
        .query_row(
            "SELECT id FROM reports WHERE id = ?1 AND user_id = ?2",
            params![id, user_id],
            |row| row.get(0),
        )
        .optional()?;
    if theirs.is_none() {
        return Ok(PictureKept::NoReport);
    }
    let added = conn.execute(
        "INSERT INTO report_pictures (report_id, media_type, data, kept_at) \
         VALUES (?1, ?2, ?3, ?4) ON CONFLICT(report_id) DO NOTHING",
        params![id, media_type, data, now],
    )?;
    Ok(if added > 0 {
        PictureKept::Kept
    } else {
        PictureKept::Already
    })
}

/// The picture of report `id`, its media type and its bytes: for
/// `user_id` only, when said (its sender), else for whoever asks (an
/// administrator).
pub fn report_picture(
    conn: &Connection,
    id: i64,
    user_id: Option<i64>,
) -> Result<Option<(String, Vec<u8>)>> {
    Ok(conn
        .query_row(
            "SELECT p.media_type, p.data FROM report_pictures p \
             JOIN reports r ON r.id = p.report_id \
             WHERE p.report_id = ?1 AND (?2 IS NULL OR r.user_id = ?2)",
            params![id, user_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// What an administrator says of report `id`: where it stands, and a word
/// to its sender (none taking back the one said before). Its sender's
/// number, if there is such a report.
pub fn answer_report(
    conn: &Connection,
    id: i64,
    status: ReportStatus,
    answer: Option<&str>,
    now: i64,
) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "UPDATE reports SET status = ?2, done = ?3, answer = ?4, answered_at = ?5 \
             WHERE id = ?1 RETURNING user_id",
            params![id, status.as_str(), status.closed(), answer, now],
            |row| row.get(0),
        )
        .optional()?)
}

/// The reports `user_id` sent, the latest first, as they read them again.
pub fn reports_of(conn: &Connection, user_id: i64, limit: i64) -> Result<Vec<OwnReport>> {
    let mut query = conn.prepare(&format!(
        "SELECT r.id, r.kind, r.created_at, r.text, r.route, r.place, {REPORT_STATUS}, \
         r.answer, r.answered_at, \
         EXISTS (SELECT 1 FROM report_pictures p WHERE p.report_id = r.id) \
         FROM reports r WHERE r.user_id = ?1 \
         ORDER BY r.created_at DESC, r.id DESC LIMIT ?2"
    ))?;
    let rows = query.query_map(params![user_id, limit], |row| {
        Ok(OwnReport {
            id: row.get(0)?,
            kind: ReportKind::from_text(&row.get::<_, String>(1)?),
            created_at: row.get(2)?,
            text: row.get(3)?,
            route: row.get(4)?,
            road_m: place_from(row.get(5)?).map(|place| place.road_m),
            status: ReportStatus::from_text(&row.get::<_, String>(6)?),
            answer: row.get(7)?,
            answered_at: row.get(8)?,
            has_picture: row.get(9)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The reports, the latest first, without their logs.
pub fn reports(conn: &Connection, limit: i64) -> Result<Vec<Report>> {
    let mut query = conn.prepare(&format!(
        "SELECT {} FROM reports r JOIN users u ON u.id = r.user_id \
         ORDER BY r.created_at DESC, r.id DESC LIMIT ?1",
        report_columns()
    ))?;
    let rows = query.query_map([limit], report_from)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// One report, and its log as it is kept.
pub fn report(conn: &Connection, id: i64) -> Result<Option<(Report, Option<Vec<u8>>)>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {}, r.log FROM reports r \
                 JOIN users u ON u.id = r.user_id WHERE r.id = ?1",
                report_columns()
            ),
            [id],
            |row| Ok((report_from(row)?, row.get(REPORT_COLUMN_COUNT)?)),
        )
        .optional()?)
}

/// Marks a report dealt with, or not: whether there is one.
pub fn set_report_done(conn: &Connection, id: i64, done: bool) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE reports SET done = ?2, status = CASE WHEN ?2 THEN 'done' ELSE status END \
         WHERE id = ?1",
        params![id, done],
    )? > 0)
}

/// Forgets a report: whether there was one.
pub fn delete_report(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM reports WHERE id = ?1", [id])? > 0)
}
#[cfg(test)]
mod tests {
    use super::*;

    /// An account as the setup makes it: active, without an address.
    fn plain(username: &str, is_admin: bool) -> NewUser<'_> {
        NewUser {
            username,
            display_name: "Seb",
            password_hash: "phc",
            is_admin,
            email: None,
            state: AccountState::Active,
            message: None,
            lang: None,
        }
    }

    fn request<'a>(username: &'a str, email: &'a str) -> NewUser<'a> {
        NewUser {
            username,
            display_name: username,
            password_hash: "phc",
            is_admin: false,
            email: Some(email),
            state: AccountState::Unverified,
            message: Some("C'est moi."),
            lang: None,
        }
    }

    #[test]
    fn accounts_asked_for() {
        let conn = open_in_memory().unwrap();
        let admin = create_user(&conn, &plain("seb", true)).unwrap();
        let lea = create_user(&conn, &request("lea", "Lea@Example.org")).unwrap();
        assert_eq!(lea.state, AccountState::Unverified);
        // One account per address, whatever its case.
        assert!(create_user(&conn, &request("lea2", "lea@example.ORG")).is_err());
        assert_eq!(
            user_by_email(&conn, "LEA@example.org").unwrap().unwrap().id,
            lea.id
        );
        assert!(user_by_email(&conn, "other@example.org").unwrap().is_none());
        // Accounts without an address do not collide.
        create_user(&conn, &plain("tom", false)).unwrap();

        assert_eq!(waiting_accounts(&conn).unwrap(), 1);
        let pending = list_users(&conn, Some(AccountState::Unverified)).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].username, "lea");
        assert_eq!(pending[0].email.as_deref(), Some("Lea@Example.org"));
        assert_eq!(pending[0].message.as_deref(), Some("C'est moi."));
        assert_eq!(list_users(&conn, None).unwrap().len(), 3);

        // Only an active account has sessions that count.
        create_session(&conn, "h", lea.id, None).unwrap();
        assert_eq!(session_user(&conn, "h").unwrap(), None);
        set_state(&conn, lea.id, AccountState::Active).unwrap();
        assert_eq!(
            session_user(&conn, "h").unwrap().unwrap().state,
            AccountState::Active
        );
        set_state(&conn, lea.id, AccountState::Disabled).unwrap();
        assert_eq!(session_user(&conn, "h").unwrap(), None);

        assert_eq!(active_admins(&conn).unwrap(), 1);
        assert!(admin_mailboxes(&conn).unwrap().is_empty());
        set_email(&conn, admin.id, "seb@example.org").unwrap();
        assert_eq!(
            admin_mailboxes(&conn).unwrap(),
            vec![("Seb".to_string(), "seb@example.org".to_string(), None)]
        );

        // Deleting an account takes its sessions and tokens along.
        put_token(&conn, "t", lea.id, Purpose::Reset, "lea@example.org", 60).unwrap();
        delete_user(&conn, lea.id).unwrap();
        assert!(take_token(&conn, "t", Purpose::Reset).unwrap().is_none());
        assert!(user_by_id(&conn, lea.id).unwrap().is_none());
    }

    #[test]
    fn virtual_riders_ride_again_only_rides_kept_as_they_came() {
        use rustine_net::activity::Samples;
        let conn = open_in_memory().unwrap();
        let lea = create_user(&conn, &plain("lea", false)).unwrap();
        let ride = |id: u32, source: Source, seconds: u32| NewActivity {
            together: false,
            workout: None,
            souvenirs: Vec::new(),
            climbs: Vec::new(),
            sealed: None,
            id: format!("{id:032x}"),
            started_at: 1_794_000_000 + i64::from(id),
            utc_offset_s: None,
            title: "Tour du lac".to_string(),
            route: Some("Tour du lac".to_string()),
            country: None,
            source,
            route_length_m: Some(2_000),
            route_from_m: Some(700),
            samples: Samples {
                distance_dm: (0..seconds).map(|k| k * 90).collect(),
                speed_cms: vec![900; seconds as usize],
                power_w: vec![200; seconds as usize],
                cadence_rpm: vec![90; seconds as usize],
                ..Samples::default()
            },
        };
        let lapped = Lapped {
            room: Some("room".to_string()),
            ..Lapped::default()
        };
        let keep = |ride: &NewActivity, stored| {
            keep_activity(
                &conn,
                lea.id,
                ride,
                &ride.samples.totals(),
                &lapped,
                &Bests::default(),
                stored,
            )
            .unwrap();
        };
        keep(&ride(1, Source::Trainer, 600), Stored::Clear(b"clear"));
        // Sealed (its copy for Strava none the less), from the keys, too
        // short: never.
        keep(
            &ride(2, Source::Trainer, 600),
            Stored::Sealed {
                envelope: b"sealed",
                digest: [0; 32],
                for_strava: Some(b"copy"),
            },
        );
        keep(&ride(3, Source::Keyboard, 600), Stored::Clear(b"keys"));
        keep(&ride(4, Source::Trainer, 100), Stored::Clear(b"short"));
        assert_eq!(
            virtual_rides(&conn, "room", 300, 10).unwrap(),
            vec![(Some(700), b"clear".to_vec())]
        );
        assert!(virtual_rides(&conn, "other", 300, 10).unwrap().is_empty());
        // Nor an account's that is not active.
        set_state(&conn, lea.id, AccountState::Disabled).unwrap();
        assert!(virtual_rides(&conn, "room", 300, 10).unwrap().is_empty());
    }

    #[test]
    fn tokens_work_once_for_their_purpose_and_their_time() {
        let conn = open_in_memory().unwrap();
        let lea = create_user(&conn, &request("lea", "lea@example.org")).unwrap();
        put_token(&conn, "old", lea.id, Purpose::Verify, "lea@example.org", 60).unwrap();
        // A second mail makes the first one's link useless.
        put_token(&conn, "new", lea.id, Purpose::Verify, "lea@example.org", 60).unwrap();
        assert!(take_token(&conn, "old", Purpose::Verify).unwrap().is_none());
        assert!(take_token(&conn, "new", Purpose::Reset).unwrap().is_none());
        assert_eq!(
            take_token(&conn, "new", Purpose::Verify).unwrap(),
            Some((lea.id, "lea@example.org".to_string()))
        );
        assert!(take_token(&conn, "new", Purpose::Verify).unwrap().is_none());

        put_token(&conn, "late", lea.id, Purpose::Reset, "lea@example.org", 0).unwrap();
        assert!(take_token(&conn, "late", Purpose::Reset).unwrap().is_none());
        assert_eq!(purge_expired_tokens(&conn).unwrap(), 1);
    }

    #[test]
    fn requests_never_verified_go_away() {
        let conn = open_in_memory().unwrap();
        let lea = create_user(&conn, &request("lea", "lea@example.org")).unwrap();
        let tom = create_user(&conn, &request("tom", "tom@example.org")).unwrap();
        set_state(&conn, tom.id, AccountState::Pending).unwrap();
        conn.execute("UPDATE users SET created_at = created_at - 1000", [])
            .unwrap();
        assert_eq!(purge_unverified(&conn, 2000).unwrap(), 0);
        assert_eq!(purge_unverified(&conn, 500).unwrap(), 1);
        assert!(user_by_id(&conn, lea.id).unwrap().is_none());
        assert!(user_by_id(&conn, tom.id).unwrap().is_some());
    }

    #[test]
    fn a_database_from_before_accounts_keeps_its_users() {
        // What version 0.4 and earlier wrote: the first migration only.
        let dir = crate::testutil::temp_dir("accounts-migration");
        let path = dir.join("rustine.db");
        let conn = prepare(Connection::open(&path).unwrap(), &MIGRATIONS[..1], None).unwrap();
        conn.execute(
            "INSERT INTO users (username, display_name, password_hash, is_admin, created_at)
             VALUES ('seb', 'Seb', 'phc', 1, 100)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO sessions VALUES ('h', 1, 100, 99999999999)", [])
            .unwrap();
        drop(conn);

        let conn = open(&path, &dir.join("backups")).unwrap();
        let (user, phc) = find_user(&conn, "seb").unwrap().unwrap();
        assert_eq!(phc.phc, "phc");
        assert!(user.is_admin);
        assert_eq!(user.state, AccountState::Active);
        assert_eq!(user.email, None);
        // Their session still works.
        assert_eq!(session_user(&conn, "h").unwrap().unwrap().id, user.id);
        assert_eq!(std::fs::read_dir(dir.join("backups")).unwrap().count(), 1);
        drop(conn);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn accounts_of_0_57_keep_their_sessions_and_get_no_second_factor() {
        // What 0.57 wrote, before the security journal and two-step
        // verification: a player, an administrator, their sessions.
        let dir = crate::testutil::temp_dir("mfa-migration");
        let path = dir.join("rustine.db");
        // 0.57.0 had nineteen.
        let before = 19;
        let conn = prepare(
            Connection::open(&path).unwrap(),
            &MIGRATIONS[..before],
            None,
        )
        .unwrap();
        let lea = create_user(&conn, &plain("lea", false)).unwrap();
        let seb = create_user(&conn, &plain("seb", true)).unwrap();
        for (hash, id) in [("h-lea", lea.id), ("h-seb", seb.id)] {
            conn.execute(
                "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
                 VALUES (?1, ?2, 100, 99999999999)",
                params![hash, id],
            )
            .unwrap();
        }
        // Léa's link with Strava, its tokens as 0.57 kept them.
        conn.execute(
            "INSERT INTO strava_links (user_id, athlete_id, athlete_name, access_token,
                 refresh_token, expires_at, linked_at)
             VALUES (?1, 42, 'Léa M.', 'access-lea', 'refresh-lea', 5000, 100)",
            [lea.id],
        )
        .unwrap();
        drop(conn);

        let conn = open(&path, &dir.join("backups")).unwrap();
        // Copied before, as every migration is.
        let copies: Vec<_> = std::fs::read_dir(dir.join("backups"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(copies.len(), 1);
        assert!(
            copies[0].starts_with(&format!("rustine-schema{before}-")),
            "{copies:?}"
        );
        for (hash, user) in [("h-lea", &lea), ("h-seb", &seb)] {
            assert_eq!(session_user(&conn, hash).unwrap().unwrap().id, user.id);
            assert!(!has_second_factor(&conn, user.id).unwrap());
            assert!(passkeys(&conn, user.id).unwrap().is_empty());
            assert_eq!(recovery_codes_left(&conn, user.id).unwrap(), 0);
            assert!(security_events(&conn, user.id).unwrap().is_empty());
            assert_eq!(mfa_reset_at(&conn, user.id).unwrap(), None);
        }
        assert!(!has_sealed_secrets(&conn).unwrap());
        // Its tokens sealed at the server's start, the link as it was.
        let key = Key::from_bytes([3u8; 32]);
        assert_eq!(seal_strava_tokens(&conn, &key).unwrap(), 1);
        assert_eq!(seal_strava_tokens(&conn, &key).unwrap(), 0);
        let row = strava_link(&conn, &key, lea.id).unwrap().unwrap();
        assert_eq!(
            (row.tokens.access.as_str(), row.tokens.refresh.as_str()),
            ("access-lea", "refresh-lea")
        );
        assert_eq!(
            (row.tokens.expires_at, row.link.athlete.as_str()),
            (5000, "Léa M.")
        );
        let column: String = conn
            .query_row("SELECT access_token FROM strava_links", [], |r| r.get(0))
            .unwrap();
        assert_eq!(column, "");
        assert!(has_sealed_secrets(&conn).unwrap());
        drop(conn);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn notices_from_before_digests_are_never_mailed_again() {
        // What 0.40 wrote: notices mailed as soon as they were told (the
        // twelfth migration brought digests).
        let conn = prepare(
            Connection::open_in_memory().unwrap(),
            &MIGRATIONS[..11],
            None,
        )
        .unwrap();
        let lea = create_user(&conn, &plain("lea", false)).unwrap();
        let tom = create_user(&conn, &plain("tom", false)).unwrap();
        conn.execute(
            "INSERT INTO notices (user_id, kind, from_id, created_at) VALUES (?1, 'asked', ?2, 1)",
            params![lea.id, tom.id],
        )
        .unwrap();
        let conn = prepare(conn, MIGRATIONS, None).unwrap();
        assert!(unmailed_notices(&conn).unwrap().is_empty());
        assert_eq!(notices(&conn, lea.id, 10).unwrap().unseen, 1);

        // A new one is to be mailed; taken back, it is not, nor shown.
        tell(&conn, tom.id, Told::Accepted, lea.id, None, 2).unwrap();
        let unmailed = unmailed_notices(&conn).unwrap();
        assert_eq!(unmailed.len(), 1);
        assert_eq!(
            (unmailed[0].user_id, unmailed[0].kind, unmailed[0].at),
            (tom.id, Told::Accepted, 2)
        );
        assert_eq!(unmailed[0].from_username, "lea");
        untell(&conn, tom.id, Told::Accepted, lea.id, None).unwrap();
        assert!(unmailed_notices(&conn).unwrap().is_empty());
        assert_eq!(notices(&conn, tom.id, 10).unwrap(), Notices::default());
        // Not seen while it was gone: back, it is to be seen and mailed.
        see_notices(&conn, tom.id).unwrap();
        tell(&conn, tom.id, Told::Accepted, lea.id, None, 3).unwrap();
        assert_eq!(notices(&conn, tom.id, 10).unwrap().unseen, 1);
        assert_eq!(unmailed_notices(&conn).unwrap().len(), 1);
        // Seen, nothing is left to mail; mailed, nothing either.
        see_notices(&conn, tom.id).unwrap();
        assert!(unmailed_notices(&conn).unwrap().is_empty());
        tell(&conn, lea.id, Told::Accepted, tom.id, None, 4).unwrap();
        let id = unmailed_notices(&conn).unwrap()[0].id;
        mark_mailed(&conn, &[id]).unwrap();
        assert!(unmailed_notices(&conn).unwrap().is_empty());
    }

    #[test]
    fn users_and_sessions() {
        let conn = open_in_memory().unwrap();
        assert!(!has_admin(&conn).unwrap());
        let admin = create_user(&conn, &plain("seb", true)).unwrap();
        assert!(has_admin(&conn).unwrap());
        assert!(create_user(&conn, &plain("seb", false)).is_err());

        let (found, phc) = find_user(&conn, "seb").unwrap().unwrap();
        assert_eq!(found, admin);
        assert_eq!(phc.phc, "phc");
        assert!(find_user(&conn, "nobody").unwrap().is_none());

        create_session(&conn, "h1", admin.id, None).unwrap();
        assert_eq!(session_user(&conn, "h1").unwrap(), Some(admin));
        assert_eq!(session_user(&conn, "h2").unwrap(), None);
        delete_session(&conn, "h1").unwrap();
        assert_eq!(session_user(&conn, "h1").unwrap(), None);
    }

    #[test]
    fn expired_sessions_do_not_count() {
        let conn = open_in_memory().unwrap();
        let user = create_user(&conn, &plain("seb", false)).unwrap();
        conn.execute(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES ('old', ?1, 0, 1)",
            [user.id],
        )
        .unwrap();
        assert_eq!(session_user(&conn, "old").unwrap(), None);
        assert_eq!(purge_expired_sessions(&conn).unwrap(), 1);
    }

    #[test]
    fn migrations_are_idempotent() {
        let dir = crate::testutil::temp_dir("db");
        let path = dir.join("rustine.db");
        let backups = dir.join("backups");
        drop(open(&path, &backups).unwrap());
        let conn = open(&path, &backups).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
        // Nothing was migrated, so nothing was copied.
        assert!(!backups.exists());
        drop(conn);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The badges of 2026-12-14: each tier kept before, on the new
    /// scales.
    #[test]
    fn the_tiers_kept_go_on_the_new_scales() {
        // The schema as it was before that migration, whatever came since.
        let badges = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ADD COLUMN gold"))
            .unwrap();
        let conn = prepare(
            Connection::open_in_memory().unwrap(),
            &MIGRATIONS[..badges],
            None,
        )
        .unwrap();
        let lea = crate::testutil::user(&conn, "lea");
        let before = [
            ("kilometres", 1),
            ("energy", 3),
            ("everest_month", 1),
            ("popular", 1),
            ("track_laps", 4),
            ("regular", 3),
            ("sessions", 4),
            ("lurenberg", 2),
            ("century", 1),
            ("rainbow", 2),
            ("peak", 6),
        ];
        for (key, tier) in before {
            conn.execute(
                "INSERT INTO achievements (user_id, key, tier, at) VALUES (?1, ?2, ?3, 7)",
                params![lea, key, tier],
            )
            .unwrap();
        }
        let conn = prepare(conn, MIGRATIONS, None).unwrap();
        let after: Vec<(String, i64, bool)> = conn
            .prepare("SELECT key, tier, gold FROM achievements ORDER BY key")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let after: Vec<(&str, i64, bool)> =
            after.iter().map(|(k, t, g)| (k.as_str(), *t, *g)).collect();
        assert_eq!(
            after,
            [
                ("century", 1, false),
                // 50 kWh, the third tier then, the fourth now.
                ("energy", 4, false),
                ("everest_month", 2, false),
                // The col under an hour: its first star, in gold. And
                // the kilometres' 100 km, none of the new 250 km, gone.
                ("lurenberg", 1, true),
                ("peak", 6, false),
                ("popular", 2, false),
                ("rainbow", 2, false),
                ("regular", 4, false),
                ("sessions", 3, false),
                ("track_laps", 2, false),
            ]
        );
        // Each tier kept proves what it says on the new scale.
        use rustine_net::achievements::Key;
        for (key, tier, _) in &after {
            let def = Key::from_text(key).def().unwrap();
            assert!(usize::try_from(*tier).unwrap() <= def.tiers.len(), "{key}");
        }
    }

    #[test]
    fn a_database_is_copied_before_it_is_migrated() {
        let dir = crate::testutil::temp_dir("migrate");
        let path = dir.join("rustine.db");
        let backups = dir.join("backups");
        let migrations = ["CREATE TABLE a (x INTEGER)", "CREATE TABLE b (x INTEGER)"];

        let conn = prepare(
            Connection::open(&path).unwrap(),
            &migrations[..1],
            Some(&backups),
        )
        .unwrap();
        conn.execute("INSERT INTO a VALUES (42)", []).unwrap();
        drop(conn);
        assert!(!backups.exists());

        let conn = prepare(
            Connection::open(&path).unwrap(),
            &migrations,
            Some(&backups),
        )
        .unwrap();
        conn.execute("INSERT INTO b VALUES (1)", []).unwrap();
        drop(conn);

        let copies: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(copies.len(), 1);
        let name = copies[0].file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("rustine-schema1-") && name.ends_with(".db"));
        // The copy is the database as the previous release left it.
        let copy = open_existing(&copies[0]).unwrap();
        let version: i64 = copy
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let x: i64 = copy.query_row("SELECT x FROM a", [], |r| r.get(0)).unwrap();
        assert_eq!(x, 42);
        assert!(copy.query_row("SELECT x FROM b", [], |_| Ok(())).is_err());
        drop(copy);

        // A database from a newer release is refused.
        assert!(prepare(Connection::open(&path).unwrap(), &migrations[..1], None).is_err());
        assert!(open_existing(&dir.join("missing.db")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A version this server ran, with what it brought (`news.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// When this server first ran it.
    pub at: i64,
    /// What it brought, by language: JSON.
    pub notes: String,
}

/// This server runs `version` (what it brought: `notes`), from `now` if
/// it never ran it before.
pub fn keep_release(conn: &Connection, version: &str, notes: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO releases (version, at, notes) VALUES (?1, ?2, ?3)",
        params![version, now, notes],
    )?;
    Ok(())
}

/// The route of this name, if one is shared.
pub fn route_named(conn: &Connection, name: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT id FROM routes WHERE name = ?1", [name], |r| {
            r.get(0)
        })
        .optional()?)
}

/// A route is shared new, `at`: the mail that tells what is new names it.
pub fn announce_route(conn: &Connection, route_id: i64, at: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO route_news (route_id, at) VALUES (?1, ?2)",
        params![route_id, at],
    )?;
    Ok(())
}

/// A route shared new, as the mail that tells what is new names it.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRoute {
    pub id: i64,
    pub name: String,
    pub length_m: f64,
    pub climb_m: f64,
    /// Whose track it was, while they are active.
    pub author: Option<String>,
    pub at: i64,
}

/// The routes shared new after `after` and up to `until`, still shared,
/// the oldest first.
pub fn route_news(conn: &Connection, after: i64, until: i64) -> Result<Vec<NewRoute>> {
    let mut query = conn.prepare(
        "SELECT r.id, r.name, r.length_m, r.climb_m,
             CASE WHEN u.state = 'active' THEN u.display_name END, n.at
         FROM route_news n JOIN routes r ON r.id = n.route_id
         LEFT JOIN users u ON u.id = r.author_id
         WHERE n.at > ?1 AND n.at <= ?2 ORDER BY n.at, r.id",
    )?;
    let rows = query.query_map(params![after, until], |r| {
        Ok(NewRoute {
            id: r.get(0)?,
            name: r.get(1)?,
            length_m: r.get(2)?,
            climb_m: r.get(3)?,
            author: r.get(4)?,
            at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The versions this server first ran after `after` and up to `until`,
/// the oldest first.
pub fn releases(conn: &Connection, after: i64, until: i64) -> Result<Vec<Release>> {
    let mut query = conn.prepare(
        "SELECT version, at, notes FROM releases WHERE at > ?1 AND at <= ?2 ORDER BY at, version",
    )?;
    let rows = query.query_map(params![after, until], |r| {
        Ok(Release {
            version: r.get(0)?,
            at: r.get(1)?,
            notes: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The riders to tell what is new: active, with an address, wanting it;
/// each with the latest they were told of (or when they joined).
pub fn news_readers(conn: &Connection) -> Result<Vec<(User, i64)>> {
    let mut query = conn.prepare(&format!(
        "SELECT {USER_COLUMNS}, IFNULL(u.news_until, u.created_at) FROM users u \
         WHERE u.state = 'active' AND u.email IS NOT NULL AND u.mail_news ORDER BY u.id"
    ))?;
    let rows = query.query_map([], |r| Ok((user_from(r)?, r.get(USER_COLUMN_COUNT)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// `user_id` was told what is new up to `until`.
pub fn told_news(conn: &Connection, user_id: i64, until: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET news_until = ?2 WHERE id = ?1",
        params![user_id, until],
    )?;
    Ok(())
}

/// The administrators to tell what the versions change for whoever runs
/// the server: active, with an address, wanting it; each with the latest
/// they were told of (before the first such mail, the latest the
/// players' mail told them of, which said it too; else when they
/// joined).
pub fn admin_news_readers(conn: &Connection) -> Result<Vec<(User, i64)>> {
    let mut query = conn.prepare(&format!(
        "SELECT {USER_COLUMNS}, COALESCE(u.admin_news_until, u.news_until, u.created_at) \
         FROM users u WHERE u.state = 'active' AND u.is_admin AND u.email IS NOT NULL \
         AND u.mail_admin_news ORDER BY u.id"
    ))?;
    let rows = query.query_map([], |r| Ok((user_from(r)?, r.get(USER_COLUMN_COUNT)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Administrator `user_id` was told what the versions change for whoever
/// runs the server up to `until`.
pub fn told_admin_news(conn: &Connection, user_id: i64, until: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET admin_news_until = ?2 WHERE id = ?1",
        params![user_id, until],
    )?;
    Ok(())
}

/// Whether `user_id` wants the administrators' mail of what is new.
pub fn admin_mails(conn: &Connection, user_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT mail_admin_news FROM users WHERE id = ?1",
        [user_id],
        |r| r.get(0),
    )?)
}

/// `user_id` wants the administrators' mail of what is new, or not.
pub fn set_admin_mails(conn: &Connection, user_id: i64, news: bool) -> Result<()> {
    conn.execute(
        "UPDATE users SET mail_admin_news = ?2 WHERE id = ?1",
        params![user_id, news],
    )?;
    Ok(())
}
