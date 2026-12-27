// The companion as a web app (/app/): a rider's pages on their phone,
// installed on its home screen. Their rides, the riders they follow and
// what they achieved are the profile page's own (profil.js, which this
// page loads before this script and which finds here the elements it
// fills); this script adds what a phone is for: who rides now, what the
// rider is told of, and where to find the rest.
"use strict";

// An app for a phone or a tablet: on a computer the page says so
// instead (app.css), with its address to scan, and asks for nothing.
const onComputer = window.matchMedia("(hover: hover) and (pointer: fine)");
section("app-qr").addEventListener("error", (event) => { event.currentTarget.hidden = true; });

// How often the first page is read again while it shows, milliseconds.
const HOME_EVERY_MS = 30000;
// How long what the rider is told of shows before it counts as seen.
const SEEN_AFTER_MS = 2500;

// What the server signed in to does, as it says.
let served = {};
// The routes it shares, by the room riding together names each by.
let places = null;
let reading = null;
let seeing = null;

// Whether the page runs as an app of its own, installed on the phone.
const installed = () =>
  (window.matchMedia && window.matchMedia("(display-mode: standalone)").matches) ||
  navigator.standalone === true;

// The roads this server can name by the rooms riding together names
// them by (Listenbourg's own, the routes it shares), read once: where a
// friend rides, and what a ride with friends may be on.
let roads = null;
async function knownRoads() {
  if (roads) return roads;
  roads = [];
  if (!served.meetups) return roads;
  const answer = await api("GET", "/meetups/roads");
  if (answer.status === 200) roads = answer.body;
  return roads;
}

// Their names by their rooms; the track has its own in every language.
async function knownPlaces() {
  if (places) return places;
  places = new Map();
  for (const road of await knownRoads()) {
    if (road.route) places.set(road.room, road.route);
  }
  return places;
}

// Who of those followed rides now: where, how far along, how fast.
async function riding() {
  section("riding").hidden = !served.riding_now;
  if (!served.riding_now) return;
  const [answer, known] = await Promise.all([api("GET", "/social/riding"), knownPlaces()]);
  const some = answer.status === 200 ? answer.body : [];
  section("riding-list").replaceChildren(...some.map((now) => {
    const km = (now.distance_m / 1000).toLocaleString(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    const kmh = Math.round(now.speed_mps * 3.6);
    const place = now.room ? known.get(now.room) : t("app.velodrome");
    const where = place
      ? t("app.riding_on", { place, km, kmh })
      : t("app.riding_elsewhere", { km, kmh });
    return riderItem(now.rider, [where], []);
  }));
  section("riding-none").hidden = some.length > 0;
}

// What the rider is told of, the latest first; shown a moment, it is
// seen, and the server mails no more of it.
async function notices() {
  section("notices").hidden = !served.social;
  if (!served.social) return;
  const answer = await api("GET", "/social/notices");
  const told = answer.status === 200 ? answer.body : { unseen: 0, notices: [] };
  const lines = [];
  for (const notice of told.notices) {
    // Worded by its kind; one a newer server tells that this page cannot
    // word is left out.
    const key = "app.notice." + notice.kind;
    if (!known(key)) continue;
    const item = element("li", notice.seen ? null : "unseen");
    item.append(element("p", "who", t(key, {
      who: notice.rider.display_name,
      ride: notice.ride ? notice.ride[1] : "",
      route: notice.route || "",
    })));
    item.append(element("p", "meta", new Date(notice.at * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" })));
    lines.push(lined(item));
  }
  section("notice-list").replaceChildren(...lines);
  section("notices-none").hidden = lines.length > 0;
  section("home-count").textContent = told.unseen || "";
  clearTimeout(seeing);
  if (told.unseen > 0 && location.hash.replace("#home", "") === "" && !document.hidden) {
    seeing = setTimeout(async () => {
      await api("POST", "/social/notices/seen");
      section("home-count").textContent = "";
    }, SEEN_AFTER_MS);
  }
}

// Who follows whom, as the server last said: who may be asked along.
let circle = { following: [], followers: [] };

// Who asks to follow the rider: how many, and the way to them.
async function requests() {
  section("home-requests").hidden = true;
  if (!served.social) return;
  const answer = await api("GET", "/social");
  if (answer.status === 200) circle = answer.body;
  const asking = answer.status === 200 ? answer.body.requests.length : 0;
  section("home-requests-link").textContent = t("app.requests", { n: asking });
  section("home-requests").hidden = asking === 0;
  section("requests-count").textContent = asking || "";
}

// The rides with friends to come (crates/net's `meetups`): those the
// rider hosts or is asked along to. They are agreed on here and ridden
// from the game, whose home page has the way there a little before.

// From how long before its hour, and for how long after, a game offers to
// go to one, seconds.
const OPENS_BEFORE_S = 600;
const OPEN_FOR_S = 7200;

function meetupsError(text) {
  const error = section("meetups-error");
  error.textContent = text || "";
  error.hidden = !text;
}

function meetupItem(meetup) {
  const item = element("li");
  item.append(element("p", "who", meetup.title));
  const when = new Date(meetup.starts_at * 1000).toLocaleString(LOCALE, {
    weekday: "long", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit",
  });
  item.append(element("p", null, `${when} · ${meetup.route || t("app.velodrome")}`));
  // The host comes, and who said yes.
  const coming = 1 + meetup.guests.filter((guest) => guest.answer === "yes").length;
  const about = [
    meetup.yours ? t("app.meetup_yours") : t("app.meetup_by", { name: meetup.host.display_name }),
    t("app.meetup_coming", { n: coming }),
  ];
  if (meetup.together) about.push(t("app.meetup_together"));
  item.append(element("p", "meta", about.join(" · ")));
  const now = Date.now() / 1000;
  const open = now >= meetup.starts_at - OPENS_BEFORE_S && now <= meetup.starts_at + OPEN_FOR_S;
  if (open && (meetup.yours || meetup.answer === "yes")) {
    item.append(element("p", "who", t("app.meetup_open")));
  }
  const row = element("p", "actions");
  // What came of it: the list again, or why not.
  const ask = async (method, path, body) => {
    meetupsError("");
    const answer = await api(method, path, body);
    if (answer.status >= 300) meetupsError(refusal(answer));
    await meetups();
  };
  if (meetup.yours) {
    row.append(button(t("app.meetup_call_off"), async () => {
      if (window.confirm(t("app.meetup_call_off_ask", { title: meetup.title }))) {
        await ask("DELETE", `/meetups/${meetup.id}`);
      }
    }));
  } else {
    // The answer given stands out; the other may still be.
    for (const said of ["yes", "no"]) {
      const given = meetup.answer === said;
      const label = said === "yes"
        ? t(given ? "app.meetup_said_yes" : "app.meetup_yes")
        : t(given ? "app.meetup_said_no" : "app.meetup_no");
      const one = button(label, () => ask("PUT", `/meetups/${meetup.id}/answer`, { answer: said }), !given);
      one.setAttribute("aria-pressed", given ? "true" : "false");
      row.append(one);
    }
  }
  item.append(row);
  return lined(item);
}

async function meetups() {
  const offered = Boolean(served.meetups && served.social);
  section("meetups").hidden = !offered;
  if (!offered) return;
  const answer = await api("GET", "/meetups");
  if (answer.status !== 200) return;
  section("meetup-list").replaceChildren(...answer.body.map(meetupItem));
  section("meetups-none").hidden = answer.body.length > 0;
}

// The page that plans one: tomorrow at six in the evening, on the track,
// until said otherwise; what was typed stays while the page is left and
// come back to.
const twoDigits = (n) => String(n).padStart(2, "0");
const dayOf = (date) => `${date.getFullYear()}-${twoDigits(date.getMonth() + 1)}-${twoDigits(date.getDate())}`;

async function plan() {
  const today = new Date();
  const day = section("plan-day");
  day.min = dayOf(today);
  if (!day.value) day.value = dayOf(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1));
  if (!section("plan-hour").value) section("plan-hour").value = "18:00";
  const road = section("plan-road");
  if (!road.options.length) {
    const known = await knownRoads();
    road.replaceChildren(...known.map((one) => {
      const option = element("option", null, one.route || t("app.velodrome"));
      option.value = one.room;
      return option;
    }));
  }
  // Whoever the rider follows, or who follows them, once each.
  const friends = new Map();
  for (const rider of [...circle.following, ...circle.followers]) friends.set(rider.username, rider);
  const ticked = new Set([...section("plan-guests").querySelectorAll("input:checked")].map((box) => box.value));
  section("plan-guests").replaceChildren(...[...friends.values()].map((rider) => {
    const label = element("label", "tick");
    const box = element("input");
    box.type = "checkbox";
    box.name = "guest";
    box.value = rider.username;
    box.checked = ticked.has(rider.username);
    label.append(box, " " + rider.display_name);
    return label;
  }));
  section("plan-no-friends").hidden = friends.size > 0;
}

onSubmit(section("plan-form"), async (form) => {
  const guests = form.getAll("guest");
  if (guests.length === 0) return t("app.meetup_nobody");
  // The day and the hour of this phone's clock.
  const startsAt = Math.floor(new Date(`${form.get("day")}T${form.get("hour")}`).getTime() / 1000);
  if (!(startsAt > Date.now() / 1000)) return t("app.meetup_past");
  const road = (await knownRoads()).find((one) => one.room === form.get("road"));
  if (!road) return t("app.meetup_failed");
  const answer = await api("POST", "/meetups", {
    title: form.get("title").trim(),
    room: road.room,
    route: road.route,
    starts_at: startsAt,
    together: form.get("together") === "on",
    guests,
  });
  if (answer.status !== 201) return answer.status === 400 ? t("app.meetup_failed") : refusal(answer);
  section("plan-form").reset();
  location.hash = "#home";
  return null;
});

// The first page, read again.
async function home() {
  if (section("profile").hidden || !me) return;
  section("hello").textContent = t("app.hello", { name: me.display_name });
  await Promise.all([requests(), meetups(), riding(), notices()]);
}

// Notifications on this phone, where the rider's server pushes any: the
// browser's own, which its push service (Apple's, Google's, Mozilla's)
// carries without being able to read them. Nothing is subscribed before
// the rider ticked the box here.

// The texts the worker words a notification with (sw.js), which runs
// when the app is closed and reads no page: left for it in the browser's
// cache each time the app opens, in the language it is in, with the names
// of the roads by their rooms.
const PUSH_TEXTS = [
  "app.velodrome",
  "app.notice.asked", "app.notice.accepted", "app.notice.bravo", "app.notice.first_lost",
  "app.push.asked", "app.push.accepted", "app.push.bravo", "app.push.first_lost",
  "app.push.riding", "app.push.riding_on", "app.push.riding_somewhere",
  "app.push.meetup_invited", "app.push.meetup_soon", "app.push.meetup_called_off",
  "app.push.meetup_invited_text", "app.push.meetup_soon_text", "app.push.meetup_called_off_text",
];

async function leaveTexts() {
  if (!window.caches) return;
  const texts = {};
  for (const key of PUSH_TEXTS) texts[key] = (window.RUSTINE_TEXTS || {})[key];
  const named = await knownPlaces();
  const said = { texts, places: Object.fromEntries(named) };
  const cache = await caches.open("rustine-app");
  await cache.put("/app/said.json", new Response(JSON.stringify(said), { headers: { "Content-Type": "application/json" } }));
}

// Whether this browser shows pushed notifications at all. An iPhone's
// does only for an app on its home screen.
const pushable = () => "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;

const worker = () => navigator.serviceWorker.register("/app/sw.js", { scope: "/app/" });

// The server's key, as a browser takes it.
function keyBytes(key) {
  const padded = key.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (key.length % 4)) % 4);
  return Uint8Array.from(atob(padded), (c) => c.charCodeAt(0));
}

// The phone, as its owner would know it again among their devices.
function deviceName() {
  const agent = navigator.userAgent;
  const device = /iPhone/.test(agent) ? "iPhone"
    : /iPad/.test(agent) ? "iPad"
      : /Android/.test(agent) ? "Android"
        : /Mac/.test(agent) ? "Mac"
          : /Windows/.test(agent) ? "Windows"
            : /Linux/.test(agent) ? "Linux" : "";
  const browser = /Firefox\//.test(agent) ? "Firefox"
    : /Edg\//.test(agent) ? "Edge"
      : /Chrome\//.test(agent) ? "Chrome"
        : /Safari\//.test(agent) ? "Safari" : "";
  return [device, browser].filter(Boolean).join(" · ") || null;
}

function pushError(text) {
  const error = section("push-error");
  error.textContent = text || "";
  error.hidden = !text;
}

// The server is told this phone's address, and what to encrypt for it.
async function tell(subscription) {
  const said = subscription.toJSON();
  const answer = await api("PUT", "/me/push/subscription", {
    endpoint: said.endpoint,
    p256dh: said.keys.p256dh,
    auth: said.keys.auth,
    device: deviceName(),
  });
  return answer.status === 204 || answer.status === 200;
}

// Of what the rider's phones are told, a kind at a time: every phone of
// the account's.
async function pushKinds() {
  const answer = await api("GET", "/me/push");
  const kinds = section("push-kinds");
  kinds.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  for (const box of kinds.querySelectorAll("input")) box.checked = Boolean(answer.body[box.name]);
  section("push-meetups").hidden = !served.meetups;
}

// Whether this phone is subscribed, as the browser says; a phone that is
// tells the server its address again, which its push service may have
// changed.
async function pushState() {
  section("push").hidden = !served.push;
  if (!served.push) return;
  const box = section("push-on");
  pushError("");
  if (!pushable()) {
    // On an iPhone, only once the app is on the home screen.
    const apple = /iPhone|iPad|iPod/.test(navigator.userAgent);
    box.disabled = true;
    box.checked = false;
    section("push-kinds").hidden = true;
    pushError(t(apple && !installed() ? "app.push_install" : "app.push_unsupported"));
    return;
  }
  box.disabled = false;
  const registration = await worker();
  await leaveTexts();
  const subscription = await registration.pushManager.getSubscription();
  box.checked = Boolean(subscription) && Notification.permission === "granted";
  if (box.checked) {
    await tell(subscription);
    await pushKinds();
  } else {
    section("push-kinds").hidden = true;
  }
}

async function pushOn() {
  // Asked on the rider's touch: a browser asks its own leave then.
  const leave = await Notification.requestPermission();
  if (leave !== "granted") return t("app.push_denied");
  const registration = await worker();
  await navigator.serviceWorker.ready;
  await leaveTexts();
  const subscription = await registration.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: keyBytes(served.push),
  });
  if (!(await tell(subscription))) {
    await subscription.unsubscribe();
    return t("app.push_failed");
  }
  await pushKinds();
  return null;
}

// This phone is told no more: the server first, then the browser.
async function pushOff() {
  if (!pushable()) return;
  const registration = await navigator.serviceWorker.getRegistration("/app/");
  const subscription = registration ? await registration.pushManager.getSubscription() : null;
  if (!subscription) return;
  await api("POST", "/me/push/unsubscribe", { endpoint: subscription.endpoint });
  await subscription.unsubscribe();
}

section("push-on").addEventListener("change", async (event) => {
  const box = event.currentTarget;
  box.disabled = true;
  pushError("");
  try {
    if (box.checked) {
      const refused = await pushOn();
      if (refused) {
        box.checked = false;
        pushError(refused);
      }
    } else {
      await pushOff();
      section("push-kinds").hidden = true;
    }
  } catch {
    box.checked = false;
    pushError(t("app.push_failed"));
  }
  box.disabled = false;
});

section("push-kinds").addEventListener("change", async (event) => {
  const box = event.target;
  if (!box.name) return;
  const answer = await api("PUT", "/me/push", { [box.name]: box.checked });
  if (answer.status !== 200) box.checked = !box.checked;
});

// The remote: while its page shows, a line to the server on which the
// rider's game, signed in to the same account, says what its ride shows,
// and this phone what the Ride's pad would ask (crates/net's `remote`).
// The server relays between an account's own game and phones, and keeps
// nothing.

// The signs a rider makes to the others, and the cameras this page can
// name, among those the game says it has.
const SIGNS = { thumbs_up: "👍", wave: "👋", fire: "🔥", strong: "💪", phew: "😅", cheers: "🎉" };
const CAMERAS = ["behind", "close", "speed", "side", "front", "drone", "orbit"];
// How long a second press is waited for, to leave a session's step, and
// how long what came of an ask stays said, milliseconds.
const SKIP_WITHIN_MS = 3000;
const SAID_FOR_MS = 4000;
// How long before a line that closed is opened again.
const LINE_AGAIN_MS = 3000;

let line = null;
let lineAgain = null;
let skipping = null;
let saying = null;
let awake = null;

const remoteShown = () => location.hash === "#remote" && !document.hidden && !section("profile").hidden;

// A figure as people read it.
const figure = (value, digits) => value.toLocaleString(LOCALE, { minimumFractionDigits: digits, maximumFractionDigits: digits });

function remoteSay(text) {
  const said = section("remote-said");
  clearTimeout(saying);
  said.textContent = text;
  said.hidden = false;
  saying = setTimeout(() => { said.hidden = true; }, SAID_FOR_MS);
}

// No ride on the line: why, and what to do about it.
function remoteNone(key) {
  section("remote-state").textContent = t(key);
  section("remote-hint").hidden = key !== "app.remote_none";
  section("remote-none").hidden = false;
  section("remote-ride").hidden = true;
  if (awake) awake.release().catch(() => {});
  awake = null;
}

function send(command) {
  if (line && line.readyState === WebSocket.OPEN) line.send(JSON.stringify({ type: "command", ...command }));
}

// A choice among a few: one of them on, perhaps.
function picks(id, some, press) {
  section(id).replaceChildren(...some.map(({ key, label, on }) => {
    const pick = element("button", null, label);
    pick.type = "button";
    if (on !== undefined) pick.setAttribute("aria-pressed", on ? "true" : "false");
    pick.addEventListener("click", () => press(key));
    return pick;
  }));
}

// What the ride shows now.
function remoteRide(status) {
  section("remote-none").hidden = true;
  section("remote-ride").hidden = false;
  const whole = (value) => (typeof value === "number" ? String(value) : "–");
  section("remote-route").textContent = status.route || t("app.velodrome");
  section("remote-power").textContent = whole(status.power_w);
  section("remote-heart").textContent = whole(status.heart_bpm);
  section("remote-cadence").textContent = whole(status.cadence_rpm);
  section("remote-speed").textContent = figure((status.speed_mps || 0) * 3.6, 1);
  section("remote-distance").textContent = figure((status.distance_m || 0) / 1000, 2);
  section("remote-grade").textContent = figure((status.grade_pm || 0) / 10, 1);
  const step = status.step;
  section("remote-step").hidden = !step;
  if (step) {
    section("remote-step-now").textContent = [step.step, step.target, step.left].filter(Boolean).join(" · ");
    section("remote-step-next").textContent = step.next ? t("app.remote_next", { step: step.next }) : "";
  }
  section("remote-gear").hidden = !status.gear;
  if (status.gear) section("remote-gear-now").textContent = `${status.gear.at} / ${status.gear.of}`;
  const cameras = (status.cameras || []).filter((view) => CAMERAS.includes(view));
  picks("remote-cameras", cameras.map((view) => {
    const name = "app.camera." + view;
    return { key: view, label: t(name), on: view === status.camera };
  }), (view) => send({ do: "camera", view }));
  // The screen stays on while a ride shows, where the browser lets it.
  if (!awake && navigator.wakeLock) {
    navigator.wakeLock.request("screen").then((lock) => { awake = lock; }).catch(() => {});
  }
}

function took(word) {
  if (word.type === "there" && !word.game) remoteNone("app.remote_none");
  else if (word.type === "status") remoteRide(word);
  else if (word.type === "done") {
    const said = "app.remote_done." + word.done;
    if (known(said)) remoteSay(t(said));
    if (word.done === "ended") remoteNone("app.remote_none");
  }
}

function remoteOpen() {
  if (line || !served.remote || !remoteShown()) return;
  remoteNone("app.remote_connecting");
  const scheme = location.protocol === "https:" ? "wss://" : "ws://";
  line = new WebSocket(`${scheme}${location.host}/api/v1/remote/ws?as=phone`);
  line.addEventListener("message", (event) => {
    try {
      took(JSON.parse(event.data));
    } catch {
      // Not a word of the remote's.
    }
  });
  line.addEventListener("close", () => {
    line = null;
    if (!remoteShown()) return;
    remoteNone("app.remote_connecting");
    clearTimeout(lineAgain);
    lineAgain = setTimeout(remoteOpen, LINE_AGAIN_MS);
  });
}

// The remote shows no more: the line is let go.
function remoteClose() {
  clearTimeout(lineAgain);
  if (awake) awake.release().catch(() => {});
  awake = null;
  if (!line) return;
  const closing = line;
  line = null;
  closing.close();
}

function remoteFollow() {
  if (remoteShown()) remoteOpen();
  else remoteClose();
}

picks("remote-signs", Object.entries(SIGNS).map(([key, label]) => ({ key, label })), (emote) => send({ do: "emote", emote }));
section("remote-easier").addEventListener("click", () => send({ do: "shift", by: -1 }));
section("remote-harder").addEventListener("click", () => send({ do: "shift", by: 1 }));
section("remote-photo").addEventListener("click", () => send({ do: "photo" }));
// A step is left at a second press: a thumb on the bars slips.
section("remote-skip").addEventListener("click", (event) => {
  const skip = event.currentTarget;
  if (skipping) {
    clearTimeout(skipping);
    skipping = null;
    skip.textContent = t("app.remote_skip");
    send({ do: "skip" });
    return;
  }
  skip.textContent = t("app.remote_skip_confirm");
  skipping = setTimeout(() => {
    skipping = null;
    skip.textContent = t("app.remote_skip");
  }, SKIP_WITHIN_MS);
});
section("remote-end").addEventListener("click", () => {
  if (window.confirm(t("app.remote_end_ask"))) send({ do: "end" });
});

// How to put the app on the phone's home screen, until it is there: a
// browser does not offer it by itself on an iPhone.
function installHint() {
  const apple = /iPhone|iPad|iPod/.test(navigator.userAgent);
  section("install-how").textContent = t(apple ? "app.install_ios" : "app.install_other");
  section("install").hidden = installed();
}

// Signed in: what the server does, then the first page, now and again
// while it shows.
async function entered() {
  if (onComputer.matches) return;
  const answer = await api("GET", "/server");
  served = answer.status === 200 ? answer.body : {};
  places = null;
  roads = null;
  section("about").textContent = served.version ? t("app.version", { version: served.version }) : "";
  section("to-achievements").hidden = !served.achievements;
  // Its page, and its tab, where the server relays it.
  section("remote").hidden = !served.remote;
  section("plan").hidden = !(served.meetups && served.social);
  choose();
  remoteFollow();
  installHint();
  await home();
  if (location.hash === "#plan") await plan();
  await pushState().catch(() => pushError(t("app.push_failed")));
  clearInterval(reading);
  reading = setInterval(() => {
    if (!document.hidden) home().catch(() => {});
  }, HOME_EVERY_MS);
}

// The profile page's script shows the pages once signed in, and hides
// them when not: that is when this one starts and stops.
new MutationObserver(() => {
  if (section("profile").hidden) {
    clearInterval(reading);
    remoteClose();
  } else entered().catch(() => {});
}).observe(section("profile"), { attributes: true, attributeFilter: ["hidden"] });

// Back on the app, or on its first page: read again.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) home().catch(() => {});
  remoteFollow();
});

// Another page shows: a tab touched (which changes the address without a
// word to the page), a link inside a page, or the gesture back.
let turning = null;
function turned() {
  clearTimeout(turning);
  turning = setTimeout(() => {
    if (location.hash === "" || location.hash === "#home") home().catch(() => {});
    if (location.hash === "#plan") plan().catch(() => {});
    remoteFollow();
    window.scrollTo(0, 0);
  }, 0);
}
document.querySelector("#profile .sections").addEventListener("click", turned);
window.addEventListener("popstate", turned);
window.addEventListener("hashchange", turned);

// Signing out: this phone is told nothing more of the account.
section("logout").addEventListener("click", async () => {
  await pushOff().catch(() => {});
  await api("POST", "/web/logout");
  location.reload();
});
