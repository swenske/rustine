// The companion as a web app (/app/): a rider's pages on their phone,
// installed on its home screen. Their rides, the riders they follow and
// what they achieved are the profile page's own (profil.js, which this
// page loads before this script and which finds here the elements it
// fills); this script adds what a phone is for: who rides now, what the
// rider is told of, and where to find the rest.
"use strict";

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

// The room of a route, as riding together names it: the SHA-256 of its
// name and of its length in whole metres (crates/net's `route_room`).
// None where the browser digests nothing (a page not served over HTTPS).
async function roomOf(name, length) {
  if (!window.crypto || !window.crypto.subtle) return null;
  const said = new TextEncoder().encode(`${name.trim()}\n${Math.round(length)}`);
  const digest = await window.crypto.subtle.digest("SHA-256", said);
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

// The shared routes' names by their rooms, read once.
async function knownPlaces() {
  if (places) return places;
  places = new Map();
  if (!served.routes) return places;
  const answer = await api("GET", "/routes");
  if (answer.status !== 200) return places;
  for (const route of answer.body) {
    const room = await roomOf(route.name, route.length_m);
    if (room) places.set(room, route.name);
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

// Who asks to follow the rider: how many, and the way to them.
async function requests() {
  section("home-requests").hidden = true;
  if (!served.social) return;
  const answer = await api("GET", "/social");
  const asking = answer.status === 200 ? answer.body.requests.length : 0;
  section("home-requests-link").textContent = t("app.requests", { n: asking });
  section("home-requests").hidden = asking === 0;
  section("requests-count").textContent = asking || "";
}

// The first page, read again.
async function home() {
  if (section("profile").hidden || !me) return;
  section("hello").textContent = t("app.hello", { name: me.display_name });
  await Promise.all([requests(), riding(), notices()]);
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
  const roads = await knownPlaces();
  const said = { texts, places: Object.fromEntries(roads) };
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
  const answer = await api("GET", "/server");
  served = answer.status === 200 ? answer.body : {};
  places = null;
  section("about").textContent = served.version ? t("app.version", { version: served.version }) : "";
  section("to-achievements").hidden = !served.achievements;
  installHint();
  await home();
  await pushState().catch(() => pushError(t("app.push_failed")));
  clearInterval(reading);
  reading = setInterval(() => {
    if (!document.hidden) home().catch(() => {});
  }, HOME_EVERY_MS);
}

// The profile page's script shows the pages once signed in, and hides
// them when not: that is when this one starts and stops.
new MutationObserver(() => {
  if (section("profile").hidden) clearInterval(reading);
  else entered().catch(() => {});
}).observe(section("profile"), { attributes: true, attributeFilter: ["hidden"] });

// Back on the app, or on its first page: read again.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) home().catch(() => {});
});
window.addEventListener("hashchange", () => {
  if (location.hash === "" || location.hash === "#home") home().catch(() => {});
  window.scrollTo(0, 0);
});

// Signing out: this phone is told nothing more of the account.
section("logout").addEventListener("click", async () => {
  await pushOff().catch(() => {});
  await api("POST", "/web/logout");
  location.reload();
});
