//! SQLite storage: users and sessions.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use rustine_net::api::UserInfo;

/// Sessions last 30 days.
pub const SESSION_SECONDS: i64 = 30 * 24 * 3600;

/// Schema migrations, applied in order; `PRAGMA user_version` records how
/// many ran.
const MIGRATIONS: &[&str] = &[r"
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
"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
}

impl User {
    /// What the API says about this user.
    pub fn info(&self) -> UserInfo {
        UserInfo {
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            is_admin: self.is_admin,
        }
    }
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
pub fn open_in_memory() -> Result<Connection> {
    prepare(Connection::open_in_memory()?, MIGRATIONS, None)
}

fn prepare(conn: Connection, migrations: &[&str], backups: Option<&Path>) -> Result<Connection> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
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

pub fn create_user(
    conn: &Connection,
    username: &str,
    display_name: &str,
    password_hash: &str,
    is_admin: bool,
) -> Result<User> {
    conn.execute(
        "INSERT INTO users (username, display_name, password_hash, is_admin, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![username, display_name, password_hash, is_admin, now()],
    )?;
    Ok(User {
        id: conn.last_insert_rowid(),
        username: username.to_string(),
        display_name: display_name.to_string(),
        is_admin,
    })
}

/// The user and their password hash.
pub fn find_user(conn: &Connection, username: &str) -> Result<Option<(User, String)>> {
    Ok(conn
        .query_row(
            "SELECT id, username, display_name, is_admin, password_hash FROM users WHERE username = ?1",
            [username],
            |r| {
                Ok((
                    User {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        display_name: r.get(2)?,
                        is_admin: r.get(3)?,
                    },
                    r.get(4)?,
                ))
            },
        )
        .optional()?)
}

pub fn create_session(conn: &Connection, token_hash: &str, user_id: i64) -> Result<()> {
    let now = now();
    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
        params![token_hash, user_id, now, now + SESSION_SECONDS],
    )?;
    Ok(())
}

/// The user behind a session token, if the session exists and has not
/// expired.
pub fn session_user(conn: &Connection, token_hash: &str) -> Result<Option<User>> {
    Ok(conn
        .query_row(
            "SELECT u.id, u.username, u.display_name, u.is_admin
             FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ?1 AND s.expires_at > ?2",
            params![token_hash, now()],
            |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    display_name: r.get(2)?,
                    is_admin: r.get(3)?,
                })
            },
        )
        .optional()?)
}

pub fn delete_session(conn: &Connection, token_hash: &str) -> Result<()> {
    conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash])?;
    Ok(())
}

pub fn purge_expired_sessions(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now()])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn users_and_sessions() {
        let conn = open_in_memory().unwrap();
        assert!(!has_admin(&conn).unwrap());
        let admin = create_user(&conn, "seb", "Seb", "phc", true).unwrap();
        assert!(has_admin(&conn).unwrap());
        assert!(create_user(&conn, "seb", "Other", "phc", false).is_err());

        let (found, phc) = find_user(&conn, "seb").unwrap().unwrap();
        assert_eq!(found, admin);
        assert_eq!(phc, "phc");
        assert!(find_user(&conn, "nobody").unwrap().is_none());

        create_session(&conn, "h1", admin.id).unwrap();
        assert_eq!(session_user(&conn, "h1").unwrap(), Some(admin));
        assert_eq!(session_user(&conn, "h2").unwrap(), None);
        delete_session(&conn, "h1").unwrap();
        assert_eq!(session_user(&conn, "h1").unwrap(), None);
    }

    #[test]
    fn expired_sessions_do_not_count() {
        let conn = open_in_memory().unwrap();
        let user = create_user(&conn, "seb", "Seb", "phc", false).unwrap();
        conn.execute("INSERT INTO sessions VALUES ('old', ?1, 0, 1)", [user.id])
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
