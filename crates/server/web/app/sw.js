// The companion's worker (/app/sw.js): shows what the rider's server
// pushes to this phone, the app open or not. The server says what
// happened, never words (crates/net's `Pushed`), encrypted for this
// browser, which opens it before it comes here; it is worded here in the
// rider's language, with the texts the app left for that the last time
// it was open (app.js, `leaveTexts`).
"use strict";

// Where the app leaves its texts and the names of the roads.
const SAID = "/app/said.json";

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

// A text with its values: `{name}` in it is `values.name`.
function word(texts, key, values) {
  const text = texts[key];
  if (typeof text !== "string") return "";
  return text.replace(/\{(\w+)\}/g, (whole, name) => (name in values ? String(values[name]) : whole));
}

// What a notification says: a few words above, what happened, and what
// replaces what (a rider who rides is said once). Nothing for what this
// worker cannot word.
function worded(pushed, said) {
  const texts = said.texts || {};
  if (pushed.push === "notice" && pushed.notice) {
    const notice = pushed.notice;
    const title = word(texts, "app.push." + notice.kind, {});
    const body = word(texts, "app.notice." + notice.kind, {
      who: notice.rider.display_name,
      ride: notice.ride ? notice.ride[1] : "",
      route: notice.route || "",
    });
    return title && body ? { title, body, tag: "notice-" + notice.id } : null;
  }
  if (pushed.push === "riding" && pushed.riding) {
    const riding = pushed.riding;
    const place = riding.room ? (said.places || {})[riding.room] : texts["app.velodrome"];
    const name = riding.rider.display_name;
    const body = place
      ? word(texts, "app.push.riding_on", { name, place })
      : word(texts, "app.push.riding_somewhere", { name });
    const title = word(texts, "app.push.riding", {});
    return title && body ? { title, body, tag: "riding-" + riding.rider.username } : null;
  }
  if (pushed.push === "meetup" && pushed.meetup) {
    const values = { host: pushed.meetup.host.display_name, title: pushed.meetup.title };
    const title = word(texts, "app.push.meetup_" + pushed.news, {});
    const body = word(texts, "app.push.meetup_" + pushed.news + "_text", values);
    return title && body ? { title, body, tag: "meetup-" + pushed.meetup.id } : null;
  }
  return null;
}

async function shown(event) {
  let pushed = {};
  try {
    pushed = event.data.json();
  } catch {
    // Not what this server sends.
  }
  let said = {};
  try {
    const kept = await caches.match(SAID);
    if (kept) said = await kept.json();
  } catch {
    // Nothing left by the app: the name alone.
  }
  // Something is always shown: a browser takes the subscription back from
  // an app that gets a message and shows nothing.
  const says = worded(pushed, said) || { title: "Rustine", body: "", tag: "rustine" };
  await self.registration.showNotification(says.title, {
    body: says.body,
    tag: says.tag,
    icon: "/app/icon-192.png",
    badge: "/app/icon-192.png",
  });
}

self.addEventListener("push", (event) => event.waitUntil(shown(event)));

// A notification touched: the app, brought to the front or opened.
self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil((async () => {
    const open = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    const app = open.find((client) => new URL(client.url).pathname.includes("/app/"));
    if (app) return app.focus();
    return self.clients.openWindow("/app/");
  })());
});
