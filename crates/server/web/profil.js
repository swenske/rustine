// "Mon profil": what a member finds of themselves on the website. Their
// card as the other members see it, their rides (what each adds up to, as
// the server keeps it: never their seconds, which may be sealed), those
// they follow and who follows them, and what they achieved. All of it
// through the API the game uses, with this site's session; what people
// typed goes in as text.
"use strict";

const section = (id) => document.getElementById(id);

// The profile's sections, one shown at a time.
const choose = sections(document.querySelector("#profile .sections"));

// Who is logged in, as the server says.
let me = null;

const day = (seconds) => new Date(seconds * 1000).toLocaleDateString(LOCALE, { dateStyle: "long" });
const whole = (n) => Math.round(n).toLocaleString(LOCALE);
// Whether the page's language has this text.
const known = (key) => (window.RUSTINE_TEXTS || {})[key] !== undefined;

// Shows the login form or the profile, from who is logged in.
async function start() {
  hide("login", "code-form", "enrol-first", "profile");
  opened(false);
  const answer = await api("GET", "/me");
  navAdmin(answer.status === 200 && answer.body.is_admin);
  if (answer.status !== 200) return show("login");
  me = answer.body;
  // The server requires a second factor, and this account has none yet:
  // nothing but adding one, on the account's page.
  if (me.enrol && me.enrol.restricted) return show("enrol-first");
  const served = await api("GET", "/server");
  const info = served.status === 200 ? served.body : {};
  // What this server does not do has no section.
  section("friends").hidden = !info.social;
  section("achievements").hidden = !info.achievements;
  show("profile");
  opened(true);
  choose();
  await Promise.all([
    card(info),
    rides(true),
    info.social ? friends() : null,
    info.achievements ? achievements() : null,
  ]);
  return null;
}

// The names of the countries, in the page's language, as the browser
// knows them.
const regions = (() => {
  try {
    return new Intl.DisplayNames([LOCALE], { type: "region" });
  } catch {
    return null;
  }
})();

function country(code) {
  if (!code) return null;
  try {
    return (regions && regions.of(code)) || code;
  } catch {
    return code;
  }
}

// A rider's picture, round: their initial on a colour of their own, then
// the picture once it came. `has` says whether they have one, when the
// page knows; else it is asked for, and a rider without one keeps their
// initial.
function portrait(node, rider, has) {
  const initial = [...(rider.display_name || rider.username)][0] || "?";
  node.replaceChildren(initial.toUpperCase());
  let tint = 0;
  for (const letter of rider.username) tint = (tint * 31 + letter.codePointAt(0)) % 6;
  node.classList.add("tint-" + tint);
  if (has === false) return;
  const picture = new Image();
  picture.alt = "";
  picture.addEventListener("load", () => node.replaceChildren(picture));
  const stamp = typeof has === "number" ? "?at=" + has : "";
  picture.src = `/api/v1/riders/${encodeURIComponent(rider.username)}/avatar${stamp}`;
}

// A rider's page at Strava, as the server keeps them: nothing else is
// ever made a link.
const athletePage = (url) => typeof url === "string" && /^https:\/\/www\.strava\.com\/athletes\/\d+$/.test(url);
// A ride's page at Strava.
const stravaPage = (url) => typeof url === "string" && url.startsWith("https://www.strava.com/");

// The member's card: what the other members see of them, and under it
// what only they see, their FTP and highest heart rate.
async function card(info) {
  section("name").textContent = me.display_name;
  section("username").textContent = `(${me.username})`;
  portrait(section("portrait"), me, me.avatar || false);
  const where = [country(me.country), me.region].filter(Boolean);
  section("where").textContent = where.join(" · ");
  section("where").hidden = where.length === 0;
  const page = athletePage(me.strava_url);
  if (page) section("strava-page").href = me.strava_url;
  section("strava-line").hidden = !page;
  section("fitness").hidden = true;
  if (!info.fitness) return;
  const answer = await api("GET", "/me/fitness");
  if (answer.status !== 200) return;
  const marks = [];
  if (answer.body.ftp) marks.push(t("profile.ftp", { w: answer.body.ftp.value }));
  if (answer.body.max_heart) marks.push(t("profile.max_heart", { bpm: answer.body.max_heart.value }));
  if (marks.length === 0) return;
  section("fitness").textContent = t("profile.only_you", { figures: marks.join(" · ") });
  section("fitness").hidden = false;
}

// A button of a list: what it does once per click.
function button(label, action, quiet) {
  const node = element("button", quiet === false ? "button" : "button quiet", label);
  node.type = "button";
  node.addEventListener("click", async () => {
    node.disabled = true;
    try {
      await action();
    } finally {
      node.disabled = false;
    }
  });
  return node;
}

// The rides.

// As many as are asked for at once.
const PAGE = 30;
// When the oldest ride listed started: the next page starts before it.
let oldest = null;

// How long, as people say it.
function lasted(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours > 0
    ? t("profile.hours", { h: hours, min: String(minutes).padStart(2, "0") })
    : t("profile.minutes", { min: minutes });
}

// When a ride started, at its rider's clock of then.
function started(ride) {
  const how = { dateStyle: "medium", timeStyle: "short" };
  if (typeof ride.utc_offset_s !== "number") return new Date(ride.started_at * 1000).toLocaleString(LOCALE, how);
  return new Date((ride.started_at + ride.utc_offset_s) * 1000).toLocaleString(LOCALE, { ...how, timeZone: "UTC" });
}

// What a ride adds up to, in a line: the member's own, or one of those
// they follow (which says less).
function figures(ride) {
  const km = (ride.distance_m / 1000).toLocaleString(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  // A figure and its unit stay on one line.
  const bound = (text) => text.replace(/ /g, "\u00a0");
  const said = [started(ride)];
  if (ride.route && ride.route !== ride.title) said.push(ride.route);
  said.push(bound(t("profile.km", { km })), bound(lasted(ride.moving_s)));
  if (ride.climb_m >= 1) said.push(bound(t("profile.climb", { m: whole(ride.climb_m) })));
  if (ride.avg_power_w) said.push(bound(t("profile.watts", { w: ride.avg_power_w })));
  if (ride.avg_heart_bpm) said.push(bound(t("profile.heart", { bpm: ride.avg_heart_bpm })));
  if (ride.energy_kj) said.push(bound(t("profile.energy", { kj: whole(ride.energy_kj) })));
  return said.join(" · ");
}

// One of the member's rides: its title, what it adds up to, what else
// the server knows of it (where its power came from when not a trainer,
// the session it followed, its bravos, where it stands at Strava), and
// its file where the server can make it.
function rideItem(ride) {
  const item = element("li");
  item.append(element("p", "who", ride.title));
  item.append(element("p", "meta", figures(ride)));
  const more = [];
  const source = "profile.source." + ride.source;
  if (ride.source !== "trainer" && known(source)) more.push(t(source));
  if (ride.session) more.push(t("profile.session", { score: ride.session.score }));
  if (ride.bravos) more.push(t("profile.bravos", { n: ride.bravos }));
  const export_ = ride.strava;
  if (export_ && export_.state === "queued") more.push(t("profile.strava_queued"));
  const line = element("p", "meta", more.join(" · "));
  if (export_ && export_.state === "sent" && stravaPage(export_.url)) {
    const link = element("a", null, t("profile.strava_sent"));
    link.href = export_.url;
    link.target = "_blank";
    link.rel = "noopener";
    if (more.length) line.append(" · ");
    line.append(link);
  }
  if (line.childNodes.length) item.append(line);
  if (ride.sealed) {
    // Its seconds are sealed in the member's vault: only their game
    // makes its file.
    item.classList.add("sealed");
  } else {
    const file = element("a", "button quiet", t("profile.fit"));
    file.href = `/api/v1/activities/${ride.id}/fit`;
    file.download = "";
    const row = element("p", "actions");
    row.append(file);
    item.append(row);
  }
  return lined(item);
}

// The member's rides, the latest first: the first page, or the next.
async function rides(first) {
  const list = section("ride-list");
  if (first) {
    list.replaceChildren();
    oldest = null;
  }
  const before = oldest === null ? "" : "&before=" + oldest;
  const answer = await api("GET", `/activities?limit=${PAGE}${before}`);
  const some = answer.status === 200 ? answer.body : [];
  list.append(...some.map(rideItem));
  if (some.length) oldest = some[some.length - 1].started_at;
  section("more-rides").hidden = some.length < PAGE;
  section("no-rides").hidden = list.children.length > 0;
  section("sealed-note").hidden = !list.querySelector(".sealed");
}

section("more-rides").addEventListener("click", async (event) => {
  const more = event.currentTarget;
  more.disabled = true;
  try {
    await rides(false);
  } finally {
    more.disabled = false;
  }
});

// Friends: who the member follows, who follows them, who waits for
// their word, and the latest rides of those they follow.

// What was last searched for, to show again once something changed.
let searched = null;

// A rider in a list: their picture and name, their user name and their
// country, what else is to say of them, and what can be done.
function riderItem(rider, facts, buttons) {
  const item = element("li");
  const who = element("p", "who");
  const face = element("span", "portrait");
  portrait(face, rider);
  who.append(face, rider.display_name);
  item.append(who);
  item.append(element("p", "meta", [rider.username, country(rider.country), ...facts].filter(Boolean).join(" · ")));
  if (buttons.length) {
    const row = element("p", "actions");
    row.append(...buttons);
    item.append(row);
  }
  return lined(item);
}

// The member follows or no longer follows `rider` (`following`), or lets
// them follow or no longer (`followers`): the server answers who follows
// whom now.
async function relate(method, side, rider) {
  const error = section("friends-error");
  error.hidden = true;
  const answer = await api(method, `/social/${side}/${encodeURIComponent(rider.username)}`);
  if (answer.status !== 200) {
    error.textContent = refusal(answer);
    error.hidden = false;
    return;
  }
  showCircle(answer.body);
  await Promise.all([searched === null ? null : search(), feed()]);
}

function showCircle(circle) {
  const fill = (id, riders, buttons) => {
    section(id).replaceChildren(...riders.map((rider) => riderItem(rider, [], buttons(rider))));
  };
  fill("request-list", circle.requests, (rider) => [
    button(t("profile.accept"), () => relate("PUT", "followers", rider), false),
    button(t("profile.refuse"), () => relate("DELETE", "followers", rider)),
  ]);
  section("requests").hidden = circle.requests.length === 0;
  section("requests-count").textContent = circle.requests.length || "";
  section("following-heading").textContent = t("profile.following", { n: circle.following.length });
  fill("following", circle.following, (rider) => [
    button(t("profile.unfollow"), () => relate("DELETE", "following", rider)),
  ]);
  section("asked").hidden = circle.asked.length === 0;
  section("asked-heading").textContent = t("profile.asked_list", { n: circle.asked.length });
  fill("asked-list", circle.asked, (rider) => [
    button(t("profile.cancel"), () => relate("DELETE", "following", rider)),
  ]);
  section("followers-heading").textContent = t("profile.followers", { n: circle.followers.length });
  fill("followers", circle.followers, (rider) => [
    button(t("profile.remove"), () => relate("DELETE", "followers", rider)),
  ]);
}

// The riders a search found, and where the member stands with each.
async function search() {
  const answer = await api("GET", "/social/riders?q=" + encodeURIComponent(searched));
  if (answer.status !== 200) return refusal(answer);
  section("found").replaceChildren(...answer.body.map((found) => {
    const facts = [];
    if (found.relation === "asked") facts.push(t("profile.asked"));
    if (found.follows_you) facts.push(t("profile.follows_you"));
    const act = found.relation === "following"
      ? button(t("profile.unfollow"), () => relate("DELETE", "following", found))
      : found.relation === "asked"
        ? button(t("profile.cancel"), () => relate("DELETE", "following", found))
        : button(t("profile.follow"), () => relate("PUT", "following", found), false);
    return riderItem(found, facts, [act]);
  }));
  const none = section("found-none");
  // What was typed: as text.
  none.textContent = t("profile.found_none", { typed: searched });
  none.hidden = answer.body.length > 0;
  return null;
}

onSubmit(section("search"), async (form) => {
  searched = form.get("q").trim();
  return search();
});

// The latest rides of those the member follows: what each adds up to,
// and a bravo to give or take back.
async function feed() {
  const answer = await api("GET", "/social/feed?limit=20");
  const some = answer.status === 200 ? answer.body : [];
  section("feed").replaceChildren(...some.map((ride) => {
    const item = element("li");
    item.append(element("p", "who", t("profile.feed_ride", { name: ride.rider.display_name, ride: ride.title })));
    item.append(element("p", "meta", figures(ride)));
    let bravos = ride.bravos || { count: 0 };
    const bravo = button("", async () => {
      const told = await api(bravos.given ? "DELETE" : "PUT", `/activities/${ride.id}/bravo`);
      if (told.status === 200) {
        bravos = told.body;
        say();
      }
    });
    const say = () => {
      bravo.textContent = t(bravos.given ? "profile.bravo_given" : "profile.bravo", { n: bravos.count });
      bravo.setAttribute("aria-pressed", bravos.given ? "true" : "false");
    };
    say();
    const row = element("p", "actions");
    row.append(bravo);
    item.append(row);
    return lined(item);
  }));
  section("feed-block").hidden = some.length === 0;
}

async function friends() {
  const circle = await api("GET", "/social");
  if (circle.status === 200) showCircle(circle.body);
  await feed();
}

// What the member achieved: every achievement there is, a badge each, an
// embroidered patch in the colour of its family and the metal of its tier
// once reached (its stars under it for one done again), grey with how far
// along before; three of those reached go on their card, for every member.

// The catalogue, as the server lists it: keys and the values their tiers
// are reached at.
let catalogue = [];
// The member's own: reached, how far along, on their card, who sees.
let mine = null;
// As many as a card shows.
const SHOWCASE = 3;

// A badge's family, by what it is about, and what it says in its middle:
// the game's own (crates/godot's screens/achievements.rs), but symbols the
// game's fonts lack and a browser draws in colour.
const FAMILIES = {
  first_ride: "distance", kilometres: "distance", century: "distance", vertical_km: "distance",
  everest: "mountains", everest_month: "mountains", everesting: "mountains", lurenberg: "mountains",
  listenbourg: "mountains", track_laps: "mountains",
  explorer: "discovery", pioneer: "discovery", builder: "discovery",
  peak: "power", twenty_minutes: "power", hour_power: "power", energy: "power", red_zone: "power",
  rise: "power",
  supporter: "community", popular: "community", first: "community", climber: "climber",
  rainbow: "souvenirs", shooting_star: "souvenirs", storm: "souvenirs", snowfall: "souvenirs",
  night_ride: "souvenirs",
};
const GLYPHS = {
  first_ride: "1", kilometres: "km", century: "100", vertical_km: "1000",
  everest: "8849", everest_month: "8849", everesting: "8849", lurenberg: "1616",
  listenbourg: "L", track_laps: "250", explorer: "◎", pioneer: "#1", first: "#1",
  climber: "▲", builder: "GPX", regular: "52", test: "FTP", red_zone: "Z6", rise: "+W",
  peak: "3 s", twenty_minutes: "20'", hour_power: "60'", energy: "kWh",
  sessions: "4×8", on_target: "95%", hard_minutes: "Z5", plan_done: "✓",
  supporter: "×", popular: "×",
  rainbow: "✦", shooting_star: "☄", storm: "↯", snowfall: "❄", night_ride: "☾",
};
// Those whose way to the next tier is counted: `now / of`.
const COUNTED = new Set([
  "kilometres", "vertical_km", "track_laps", "everest", "everest_month", "regular", "supporter",
  "popular", "hard_minutes", "listenbourg", "peak", "twenty_minutes", "hour_power", "energy",
]);
// As many stars as one done again has.
const STARS = 3;
const SVG = "http://www.w3.org/2000/svg";

// A drawing of `path` in a box of `size`.
function drawing(className, size, path) {
  const node = document.createElementNS(SVG, "svg");
  node.setAttribute("class", className);
  node.setAttribute("viewBox", `0 0 ${size} ${size}`);
  const line = document.createElementNS(SVG, "path");
  line.setAttribute("d", path);
  node.append(line);
  return node;
}

// The metal a badge is cast in, 0 locked to 5 the legendary: its tier's,
// as the server lists it, and gold at least for the col under an hour.
function metal(def, got) {
  if (!def || !got || got.tier < 1) return 0;
  const listed = (def.metals || [])[got.tier - 1];
  const cast = listed !== undefined ? listed : Math.min(got.tier, 5);
  return got.gold ? Math.max(cast, 3) : cast;
}

// A patch, its glyph in its middle, its stars under it for one done
// again.
function badge(key, got, secret) {
  const def = catalogue.find((d) => d.key === key);
  const cast = metal(def, got);
  const at = Math.max(0, catalogue.indexOf(def));
  const node = element("span", `badge m${cast} ${FAMILIES[key] || "training"}`);
  if (key === "climber") node.classList.add("dots");
  // Badges side by side shine one after the other.
  node.classList.add(`late${at % 10}`);
  node.setAttribute("aria-hidden", "true");
  const patch = element("span", "patch");
  const said = secret ? "?" : GLYPHS[key] || "?";
  const length = [...said].length;
  const glyph = element("span", `glyph g${Math.min(length, 4)}`, said);
  const shine = element("span", "shine");
  shine.append(element("span"));
  patch.append(element("span", "rim"), element("span", "cloth"), element("span", "stitch"), glyph, shine);
  node.append(patch);
  for (let k = 0; k < 3; k++) {
    node.append(drawing(`sparkle k${k}`, 20, "M10 0 L12 8 L20 10 L12 12 L10 20 L8 12 L0 10 L8 8 Z"));
  }
  if (def && def.stars) {
    const stars = element("span", "stars");
    for (let k = 1; k <= STARS; k++) {
      stars.append(drawing(k <= (got ? got.tier : 0) ? "won" : "", 24,
        "M12 2.2l2.95 6.2 6.75.85-4.95 4.7 1.3 6.75L12 17.35 5.95 20.7l1.3-6.75L2.3 9.25l6.75-.85z"));
    }
    node.append(stars);
  }
  return node;
}

// What one is called at its tier `tier` (0 before the first): the same at
// every tier, but the peak of power's, a machine that draws as much each.
function named(key, tier) {
  const own = "achievement." + key + "_" + tier;
  if (key === "peak" && tier > 0 && known(own)) return t(own);
  const name = "achievement." + key;
  return known(name) ? t(name) : key;
}

// The height of Everest, metres.
const EVEREST_M = 8849;

// What its tier `tier` (1 the first) takes, in words.
function takes(def, tier) {
  const at = def.tiers[tier - 1] || 0;
  let words = def.key + "_takes";
  if (def.key === "explorer" && tier >= 2) words = "explorer_all";
  if (def.key === "listenbourg" && at >= 5) words = "listenbourg_all";
  const key = "achievement." + words;
  const text = (window.RUSTINE_TEXTS || {})[key];
  if (text === undefined) return "";
  // A text about a number chooses its form by it; the others say it as
  // people read it.
  // Everest's, the times its height.
  const counted = def.key === "everest" ? Math.round(at / EVEREST_M) : at;
  const n = typeof text === "object" ? counted : whole(at);
  return t(key, { n, km: whole(at), m: whole(at) });
}

// How far along the next tier the member is, where it is counted.
function progress(def, next) {
  const counted = COUNTED.has(def.key) || ((def.key === "sessions" || def.stars) && next > 1);
  const of = def.tiers[Math.max(next, 1) - 1];
  const now = mine.progress.find((p) => p.key === def.key);
  if (!counted || of === undefined || !now) return null;
  return t("profile.progress", { now: whole(Math.floor(Math.min(now.value, of))), of: whole(of) });
}

// The member chooses what their card shows and who sees the rest: the
// server answers what it kept.
async function chosen(showcase, audience) {
  const error = section("achievements-error");
  error.hidden = true;
  const answer = await api("PUT", "/me/achievements", { showcase, audience });
  if (answer.status === 200) return showAchievements(answer.body);
  error.textContent = refusal(answer);
  error.hidden = false;
  return showAchievements(mine);
}

// One of them on the page.
function cell(def) {
  const got = mine.got.find((g) => g.key === def.key);
  const tier = got ? got.tier : 0;
  const tiers = def.tiers.length;
  const secret = Boolean(def.secret) && !got;
  const item = element("li", got ? "reached" : null);
  item.append(badge(def.key, got, secret));
  const said = element("div", "said");
  said.append(element("p", "who", secret ? t("achievement.secret") : named(def.key, tier)));
  // What it took; else what it takes, and how far along.
  const next = tier >= tiers ? tier : tier + 1;
  said.append(element("p", "meta", secret ? t("achievement.secret_takes") : takes(def, Math.max(next, 1))));
  // The col's gold, its own way up.
  if (def.key === "lurenberg" && !(got && got.gold)) {
    said.append(element("p", "meta", t("achievement.lurenberg_hour")));
  }
  if (got && def.stars) said.append(element("p", "tier", t("profile.stars", { n: tier, of: tiers })));
  else if (tiers > 1 && got) said.append(element("p", "tier", t("profile.tier", { n: tier, of: tiers })));
  const along = tier < tiers && !secret ? progress(def, next) : null;
  if (along) said.append(element("p", "meta", along));
  if (got) {
    said.append(element("p", "meta", t("profile.reached", { date: day(got.at) })));
    const on = mine.showcase.includes(def.key);
    const full = mine.showcase.length >= SHOWCASE;
    const put = button(t(on ? "profile.on_card" : "profile.to_card"), () => {
      const showcase = on ? mine.showcase.filter((key) => key !== def.key) : [...mine.showcase, def.key];
      return chosen(showcase, mine.audience);
    }, on ? false : undefined);
    put.setAttribute("aria-pressed", on ? "true" : "false");
    if (!on && full) {
      put.disabled = true;
      put.title = t("profile.card_full");
    }
    const row = element("p", "actions");
    row.append(put);
    said.append(row);
  }
  item.append(said);
  return item;
}

function showAchievements(told) {
  mine = told;
  for (const radio of document.querySelectorAll("#audience input")) radio.checked = radio.value === mine.audience;
  const [badges, souvenirs] = [section("badges"), section("souvenirs")];
  badges.replaceChildren();
  souvenirs.replaceChildren();
  for (const def of catalogue) (def.souvenir ? souvenirs : badges).append(cell(def));
  // On the card, at the top of the page.
  section("showcase").replaceChildren(...mine.showcase.map((key) => {
    const item = element("li", "reached");
    const got = mine.got.find((g) => g.key === key);
    item.append(badge(key, got, false), element("span", "who", named(key, got ? got.tier : 0)));
    return item;
  }));
  return null;
}

for (const radio of document.querySelectorAll("#audience input")) {
  radio.addEventListener("change", () => {
    if (radio.checked && mine) chosen(mine.showcase, radio.value);
  });
}

async function achievements() {
  const [listed, got] = await Promise.all([api("GET", "/achievements"), api("GET", "/me/achievements")]);
  if (listed.status !== 200 || got.status !== 200) return;
  catalogue = listed.body;
  showAchievements(got.body);
}

loginForms(section("login"), section("code-form"), start);

start().catch(() => show("login"));
