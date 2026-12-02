// The administrators' page: the accounts asked for, to approve or refuse,
// and the others, chosen and folded, to switch off, on, ban, or remove,
// and the addresses banned; what the players told
// the administrators; the routes shared with the members, to add, replace
// or remove; the home page's pictures, framed here (crop.js); what the
// server mails its administrators as such.
//
// Everything a person typed (names, messages) is put in the page as text,
// never as HTML.
"use strict";

// A state in the reader's words, or as the server names it when this page
// does not know it yet.
const named = (prefix, state) =>
  (window.RUSTINE_TEXTS || {})[prefix + state] !== undefined ? t(prefix + state) : state;

function when(seconds) {
  return new Date(seconds * 1000).toLocaleDateString(LOCALE, { dateStyle: "medium" });
}

// A button doing one thing to one account or one instance, then showing
// the lists anew.
function button(label, className, name, request, confirmation) {
  const node = element("button", className, label);
  node.type = "button";
  node.addEventListener("click", async () => {
    if (confirmation && !confirm(confirmation)) return;
    node.disabled = true;
    hide("problem");
    try {
      const answer = await request();
      if (answer.status >= 400) {
        const problem = document.getElementById("problem");
        problem.textContent = t("admin.problem", { name, problem: refusal(answer) });
        show("problem");
      }
    } catch {
      // The lists below say what is true now.
    }
    await lists();
  });
  return node;
}

const action = (label, className, user, method, path, confirmation) =>
  button(label, className, user.username, () => api(method, `/admin/users/${user.id}${path}`), confirmation);

const listingAction = (label, className, listing, method, path, confirmation) =>
  button(label, className, `@${listing.handle}`, () => directory(method, `/admin/instances/${listing.id}${path}`), confirmation);


// The page's sections, one shown at a time.
const choose = sections(document.querySelector("#panel .sections"));

// How many a section of the menu holds: in the accent's colour when they
// wait for an administrator.
function counted(id, n, waiting) {
  const badge = document.querySelector(`.sections a[href="#${id}"] .count`);
  badge.textContent = n ? n.toLocaleString(LOCALE) : "";
  badge.classList.toggle("due", Boolean(waiting && n));
}

// When something happened: its day and its hour.
function moment(seconds) {
  return new Date(seconds * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" });
}

// A place on Earth, as a link to the map there.
function onTheMap(label, [lat, lon]) {
  const where = `${lat.toFixed(5)}, ${lon.toFixed(5)}`;
  const link = element("a", null, `${label} ${where}`);
  link.href = `https://www.openstreetmap.org/?mlat=${lat.toFixed(6)}&mlon=${lon.toFixed(6)}#map=18/${lat.toFixed(6)}/${lon.toFixed(6)}`;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  link.title = t("admin.report_map");
  return link;
}

// Where a report of a route was seen: how far along it, on the map, and
// what the camera saw it through.
function place(report) {
  const box = element("div", "report-place");
  const where = element("p", "meta");
  const km = (report.place.road_m / 1000).toLocaleString(LOCALE, { minimumFractionDigits: 3, maximumFractionDigits: 3 });
  where.append(t("admin.report_km", { km }));
  for (const [label, at] of [
    [t("admin.report_rider"), report.place.rider],
    [t("admin.report_camera"), report.place.camera],
    [t("admin.report_looked_at"), report.place.looked_at],
  ]) {
    if (at) where.append(" · ", onTheMap(label, at));
  }
  box.append(where);
  const hours = Math.floor(report.place.hour);
  const minutes = Math.round((report.place.hour - hours) * 60);
  const lens = t("admin.report_lens", {
    mm: Math.round(report.place.focal_mm),
    hour: `${hours}:${String(minutes).padStart(2, "0")}`,
    weather: named("admin.weather.", report.place.weather || "-"),
    season: named("admin.season.", report.place.season || "-"),
  });
  box.append(element("p", "meta", lens));
  const xyz = (v) => v.map((n) => n.toFixed(1)).join(", ");
  box.append(element("p", "meta", t("admin.report_frame", { eye: xyz(report.place.eye), target: xyz(report.place.target) })));
  return box;
}

// A report's picture, opened whole in a tab of its own.
function reportPicture(report) {
  const address = `/api/v1/admin/feedback/${report.id}/picture`;
  const link = element("a", "report-picture");
  link.href = address;
  link.target = "_blank";
  link.rel = "noopener";
  const picture = element("img");
  picture.src = address;
  picture.alt = t("admin.report_picture", { name: report.from.display_name });
  picture.loading = "lazy";
  link.append(picture);
  return link;
}

// Where a report stands and a word for its sender: saved, its sender is
// told by mail.
function answerForm(report) {
  const form = element("form", "answer-form");
  const status = element("select");
  status.name = "status";
  status.setAttribute("aria-label", t("admin.report_status"));
  for (const code of ["received", "in_progress", "done", "declined"]) {
    const option = element("option", null, t(`admin.status.${code}`));
    option.value = code;
    option.selected = code === report.status;
    status.append(option);
  }
  const words = element("textarea");
  words.name = "answer";
  words.rows = 2;
  words.maxLength = 4000;
  words.value = report.answer || "";
  words.setAttribute("aria-label", t("admin.report_answer"));
  words.placeholder = t("admin.report_answer");
  const send = element("button", "button quiet", t("admin.report_send"));
  send.type = "submit";
  form.append(status, words, send);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    send.disabled = true;
    hide("problem");
    const answer = await api("POST", `/admin/feedback/${report.id}/answer`, {
      status: status.value,
      answer: words.value,
    });
    if (answer.status >= 400) {
      const problem = document.getElementById("problem");
      problem.textContent = t("admin.problem", { name: report.from.username, problem: refusal(answer) });
      show("problem");
    }
    await lists();
  });
  return form;
}

// A list whose lines fold down to their first (`details.fold`, its id in
// `data-id`): what an administrator folded or unfolded by hand stays so
// while the list is shown anew, and a button unfolds them all, or folds
// them all once they are all unfolded.
function foldable(list, button) {
  const folded = new Map();
  const says = () => {
    const folds = [...list.querySelectorAll("details.fold")];
    button.hidden = folds.length === 0;
    button.textContent = t(folds.every((fold) => fold.open) ? "admin.fold_all" : "admin.unfold_all");
  };
  button.addEventListener("click", () => {
    const folds = [...list.querySelectorAll("details.fold")];
    const open = !folds.every((fold) => fold.open);
    for (const fold of folds) {
      fold.open = open;
      folded.set(Number(fold.dataset.id), open);
    }
    says();
  });
  return {
    // A line, open or folded as it was, or as `open` says at first.
    fold(id, open) {
      const fold = element("details", "fold");
      fold.dataset.id = id;
      fold.open = folded.has(id) ? folded.get(id) : open;
      fold.addEventListener("toggle", says);
      return fold;
    },
    // Its first line: a click on it is what the administrator chose.
    summary(fold, line) {
      line.addEventListener("click", () => folded.set(Number(fold.dataset.id), !fold.open));
      fold.append(line);
    },
    says,
  };
}

const reportFolds = foldable(document.getElementById("reports"), document.getElementById("fold-reports"));

// What the players told the administrators: the problems their games met,
// their comments, and what they saw wrong on a route, the latest first;
// where each stands, and what was answered; a problem's stack and the
// game's log are fetched when asked for. Each folds down to its line (who,
// what, where it stands, when, and its first words): those dealt with are
// folded at first, the others not.
async function feedback() {
  const answer = await api("GET", "/admin/feedback");
  const list = document.getElementById("reports");
  list.replaceChildren();
  if (answer.status !== 200) return;
  for (const report of answer.body) {
    const row = element("li", report.done ? "done" : null);
    const item = reportFolds.fold(report.id, !report.done);
    const title = element("summary", "who");
    title.append(
      element("strong", null, report.from.display_name),
      ` (${report.from.username}) · ${named("admin.report.", report.kind)}`,
      ` · ${named("admin.status.", report.status || (report.done ? "done" : "received"))}`,
      element("span", "meta", ` · ${when(report.created_at)}`),
    );
    if (report.text) title.append(element("span", "excerpt", report.text));
    reportFolds.summary(item, title);
    const facts = [moment(report.created_at), t("admin.report_version", { version: report.version })];
    if (report.system) facts.push(report.system);
    if (report.route) facts.push(t("admin.report_route", { name: report.route }));
    item.append(element("p", "meta", facts.join(" · ")));
    if (report.text) item.append(element("p", "message", report.text));
    if (report.place) item.append(place(report));
    if (report.has_picture) item.append(reportPicture(report));
    else if (report.kind === "route") item.append(element("p", "meta", t("admin.report_no_picture")));
    if (report.answer) {
      const said = element("div", "answer");
      if (report.answered_at) said.append(element("p", "meta", t("admin.report_answered", { date: moment(report.answered_at) })));
      said.append(element("p", "message", report.answer));
      item.append(said);
    }
    if (report.problem || report.has_log) {
      const details = element("details");
      details.append(element("summary", null, t("admin.report_details")));
      if (report.problem) details.append(element("pre", null, report.problem));
      if (report.has_log) {
        const log = element("pre", null, "…");
        details.append(element("p", "meta", t("admin.report_log")), log);
        let fetched = false;
        details.addEventListener("toggle", async () => {
          if (!details.open || fetched) return;
          fetched = true;
          const one = await api("GET", `/admin/feedback/${report.id}`);
          log.textContent = one.status === 200 ? one.body.log || "" : refusal(one);
        });
      }
      item.append(details);
    }
    const name = report.from.username;
    item.append(answerForm(report));
    item.append(buttons(button(t("admin.delete"), "button quiet", name,
      () => api("DELETE", `/admin/feedback/${report.id}`), t("admin.confirm_report_delete"))));
    row.append(item);
    list.append(row);
  }
  reportFolds.says();
  document.getElementById("no-feedback").hidden = list.children.length > 0;
  counted("feedback", answer.body.filter((report) => !report.done).length, true);
}

// The routes shared with the members, when this server shares some.
async function routes() {
  const answer = await api("GET", "/routes");
  const section = document.getElementById("routes");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  const list = document.getElementById("shared-routes");
  list.replaceChildren();
  for (const route of answer.body) {
    const item = element("li");
    const title = element("p", "who");
    title.append(element("strong", null, route.name));
    if (route.country) title.append(` · ${route.country}`);
    if (route.author) title.append(` · ${t("admin.route_by", { name: route.author })}`);
    const facts = t("admin.route_facts", {
      km: (route.length_m / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 1 }),
      climb: Math.round(route.climb_m).toLocaleString(LOCALE),
      size: (route.size / 1048576).toLocaleString(LOCALE, { maximumFractionDigits: 1 }),
      date: when(route.updated_at),
    });
    item.append(title, element("p", "meta", facts), posters(route));
    const removals = (route.posters || []).map((poster) => {
      const lang = poster.lang.toUpperCase();
      return button(t("admin.poster_remove", { lang }), "button quiet", route.name,
        () => api("DELETE", `/admin/routes/${route.id}/poster?lang=${poster.lang}`),
        t("admin.confirm_poster_remove", { lang, name: route.name }));
    });
    item.append(
      buttons(
        button(t("admin.route_remove"), "button quiet", route.name,
          () => api("DELETE", `/admin/routes/${route.id}`),
          t("admin.confirm_route_remove", { name: route.name })),
        ...removals,
      ),
      posterForm(route),
    );
    list.append(lined(item));
  }
  document.getElementById("no-routes").hidden = list.children.length > 0;
  counted("routes", list.children.length, false);
}

// A route's posters, a language each, small; or that it has none yet.
function posters(route) {
  const row = element("p", "meta posters");
  if (!route.posters || !route.posters.length) {
    row.textContent = t("admin.route_no_poster");
    return row;
  }
  row.append(t("admin.route_posters"));
  for (const poster of route.posters) {
    const picture = element("img");
    // Its fingerprint in the address: a new poster is not the one kept.
    picture.src = `/api/v1/routes/${route.id}/poster?lang=${poster.lang}&v=${poster.sha256.slice(0, 12)}`;
    picture.alt = t("admin.poster_alt", { lang: poster.lang.toUpperCase() });
    picture.loading = "lazy";
    row.append(" ", poster.lang.toUpperCase(), " ", picture);
  }
  return row;
}

// Gives a route its poster in a language, or replaces it: a WebP picture.
function posterForm(route) {
  const form = element("form", "poster-form");
  const lang = element("select");
  lang.name = "lang";
  lang.setAttribute("aria-label", t("admin.poster_lang"));
  for (const code of ["fr", "en", "de"]) {
    const option = element("option", null, code.toUpperCase());
    option.value = code;
    lang.append(option);
  }
  const file = element("input");
  file.type = "file";
  file.name = "poster";
  file.accept = "image/webp";
  file.setAttribute("aria-label", t("admin.poster_file"));
  const send = element("button", "button quiet", t("admin.poster_send"));
  send.type = "submit";
  form.append(lang, file, send);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    hide("problem");
    const chosen = file.files[0];
    const problem = document.getElementById("problem");
    if (!chosen) {
      problem.textContent = t("admin.poster_choose");
      show("problem");
      return;
    }
    send.disabled = true;
    try {
      const response = await fetch(`/api/v1/admin/routes/${route.id}/poster?lang=${lang.value}`, {
        method: "PUT",
        credentials: "same-origin",
        headers: { "Accept-Language": LANG, "Content-Type": "image/webp" },
        body: chosen,
      });
      if (response.status >= 400) {
        let body = null;
        try {
          body = await response.json();
        } catch {
          // Not JSON: the refusal says so in general terms.
        }
        problem.textContent = t("admin.problem", { name: route.name, problem: refusal({ status: response.status, body }) });
        show("problem");
      }
    } catch {
      problem.textContent = t("admin.problem", { name: route.name, problem: t("no_answer") });
      show("problem");
    }
    send.disabled = false;
    await routes();
  });
  return form;
}

// What the players let their games tell, a computer each: its system,
// its devices, the time played and the settings in use.
async function telemetry() {
  const answer = await api("GET", "/admin/telemetry");
  const section = document.getElementById("telemetry");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  const list = document.getElementById("computers");
  list.replaceChildren();
  const hours = (seconds) => (seconds / 3600).toLocaleString(LOCALE, { maximumFractionDigits: 1 });
  for (const kept of answer.body) {
    const item = element("li");
    const title = element("p", "who");
    title.append(
      element("strong", null, kept.rider.display_name),
      ` (${kept.rider.username}) · ${t("admin.telemetry_computer", { id: kept.computer.slice(0, 6) })}`,
    );
    item.append(title);
    item.append(element("p", "meta", t("admin.telemetry_seen", {
      first: when(kept.first_at), last: moment(kept.updated_at), version: kept.version,
    })));
    const system = kept.system;
    if (system) {
      const parts = [
        `${system.os} ${system.os_version}`.trim(),
        system.cpu && `${system.cpu} (${system.threads})`,
        system.ram_mb && t("admin.telemetry_ram", { gb: (system.ram_mb / 1024).toLocaleString(LOCALE, { maximumFractionDigits: 1 }) }),
        system.gpu,
        system.graphics_api,
        system.screen,
        system.fps && t("admin.telemetry_fps", { fps: Math.round(system.fps) }),
        system.bluetooth && t("admin.telemetry_bluetooth", { name: system.bluetooth }),
      ];
      item.append(element("p", "message", parts.filter(Boolean).join(" · ")));
    }
    for (const device of kept.devices || []) {
      const parts = [
        named("admin.device.", device.kind),
        device.name,
        [device.manufacturer, device.model].filter(Boolean).join(" "),
        device.firmware && t("admin.telemetry_firmware", { version: device.firmware }),
        device.hardware && t("admin.telemetry_hardware", { version: device.hardware }),
        device.protocol,
      ];
      item.append(element("p", "meta", parts.filter(Boolean).join(" · ")));
    }
    const usage = kept.usage;
    if (usage) {
      item.append(element("p", "meta", t("admin.telemetry_usage", {
        riding: hours(usage.riding_s), menus: hours(usage.menus_s), n: usage.rides,
      })));
      const settings = Object.entries(usage.settings || {});
      if (settings.length) {
        const details = element("details");
        details.append(element("summary", null, t("admin.telemetry_settings")));
        details.append(element("pre", null, settings.map(([key, value]) => `${key} = ${value}`).join("\n")));
        item.append(details);
      }
    }
    list.append(lined(item));
  }
  document.getElementById("no-telemetry").hidden = list.children.length > 0;
  counted("telemetry", list.children.length, false);
}

// The tracks members propose for routes: one is downloaded, its route
// made with the importer, then published from here (the route then says
// whose track it was), or declined with a word for its member.
async function proposals() {
  const answer = await api("GET", "/admin/proposals");
  const section = document.getElementById("proposals");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  const list = document.getElementById("proposal-list");
  list.replaceChildren();
  for (const proposal of answer.body) {
    const waiting = proposal.state === "waiting";
    const item = element("li", waiting ? null : "done");
    const title = element("p", "who");
    title.append(element("strong", null, proposal.name));
    if (proposal.from) title.append(` · ${proposal.from.display_name} (${proposal.from.username})`);
    item.append(title);
    const km = (proposal.length_m / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 1 });
    const facts = [
      when(proposal.created_at),
      t("admin.proposal_facts", { km, points: proposal.points.toLocaleString(LOCALE) }),
      named("admin.proposal.", proposal.state),
    ];
    if (proposal.route) facts.push(t("admin.proposal_route", { name: proposal.route }));
    item.append(element("p", "meta", facts.join(" · ")));
    if (proposal.note) item.append(element("p", "message", proposal.note));
    if (proposal.answer) item.append(element("p", "message", proposal.answer));
    if (waiting) {
      const download = element("a", "button quiet", t("admin.proposal_download"));
      download.href = `/api/v1/admin/proposals/${proposal.id}/gpx`;
      download.setAttribute("download", "");
      // Publishing takes the route file made of it.
      const file = element("input");
      file.type = "file";
      file.accept = ".json,application/json";
      file.hidden = true;
      const publish = element("button", "button", t("admin.proposal_publish"));
      publish.type = "button";
      publish.addEventListener("click", () => file.click());
      file.addEventListener("change", async () => {
        if (!file.files.length) return;
        publish.disabled = true;
        hide("problem");
        let problem;
        try {
          problem = await sendRoute(file.files[0], proposal.id);
        } catch {
          problem = t("no_answer");
        }
        if (problem) {
          document.getElementById("problem").textContent = t("admin.problem", { name: proposal.name, problem });
          show("problem");
        }
        await lists();
      });
      const decline = button(t("admin.refuse"), "button quiet", proposal.name, () => {
        const word = prompt(t("admin.proposal_decline_word", { name: proposal.name }));
        return word === null
          ? Promise.resolve({ status: 200 })
          : api("POST", `/admin/proposals/${proposal.id}/decline`, { answer: word });
      });
      item.append(buttons(download, publish, decline), file);
    }
    list.append(lined(item));
  }
  document.getElementById("no-proposals").hidden = list.children.length > 0;
  counted("proposals", answer.body.filter((proposal) => proposal.state === "waiting").length, true);
}

// Sends a route file as it is: it is shared, or replaces the one of its
// name; made of a member's proposal (`proposal`), it says whose track it
// was. Says why not when it is refused.
async function sendRoute(file, proposal) {
  const query = proposal ? `?proposal=${proposal}` : "";
  const response = await fetch("/api/v1/admin/routes" + query, {
    method: "POST",
    credentials: "same-origin",
    headers: { "Accept-Language": LANG, "Content-Type": "application/json" },
    body: file,
  });
  let body = null;
  try {
    body = await response.json();
  } catch {
    // Not JSON: the refusal says so in general terms.
  }
  return response.status >= 400 ? refusal({ status: response.status, body }) : null;
}

// Sends a route its poster in a language: a WebP picture. Says why not
// when it is refused.
async function sendPoster(route, lang, file) {
  const response = await fetch(`/api/v1/admin/routes/${route.id}/poster?lang=${lang}`, {
    method: "PUT",
    credentials: "same-origin",
    headers: { "Accept-Language": LANG, "Content-Type": "image/webp" },
    body: file,
  });
  if (response.status < 400) return null;
  let body = null;
  try {
    body = await response.json();
  } catch {
    // Not JSON: the refusal says so in general terms.
  }
  return refusal({ status: response.status, body });
}

// The route and the language a poster's file is named for:
// `Chaussée Jules-César.fr.webp`, as the route is named.
function posterOf(name, routes) {
  const found = /^(.+)\.(fr|en|de)\.webp$/i.exec(name.normalize("NFC"));
  if (!found) return { problem: "admin.poster_badname" };
  const wanted = found[1].trim().toLowerCase();
  const route = routes.find((route) => route.name.normalize("NFC").trim().toLowerCase() === wanted);
  return route ? { route, lang: found[2].toLowerCase() } : { problem: "admin.poster_unknown" };
}

// Sends the posters chosen, each to the route its file is named for, a
// line each saying how it went.
onSubmit(document.getElementById("posters-form"), async (form) => {
  const files = form.getAll("poster").filter((file) => file && file.size);
  if (!files.length) return t("admin.posters_choose");
  const listed = await api("GET", "/routes");
  if (listed.status !== 200) return refusal(listed);
  const progress = document.getElementById("posters-progress");
  progress.replaceChildren();
  progress.hidden = false;
  let refused = 0;
  for (const file of files) {
    const line = element("li", null, t("admin.poster_sending", { name: file.name }));
    progress.append(line);
    const meant = posterOf(file.name, listed.body);
    let problem = meant.problem ? t(meant.problem) : null;
    if (!problem) {
      try {
        problem = await sendPoster(meant.route, meant.lang, file);
      } catch {
        problem = t("no_answer");
      }
    }
    if (problem) refused += 1;
    line.textContent = problem
      ? t("admin.route_refused", { name: file.name, problem })
      : t("admin.poster_sent", { name: file.name, lang: meant.lang.toUpperCase(), route: meant.route.name });
  }
  await routes();
  if (refused) return t("admin.posters_refused", { n: refused, count: files.length });
  document.getElementById("posters-form").reset();
  return null;
});

// Sends the route files chosen, one after the other, a line each saying
// how it went.
onSubmit(document.getElementById("route-form"), async (form) => {
  const files = form.getAll("file").filter((file) => file && file.size);
  if (!files.length) return t("admin.route_choose");
  const progress = document.getElementById("route-progress");
  progress.replaceChildren();
  progress.hidden = false;
  let refused = 0;
  for (const [index, file] of files.entries()) {
    const line = element("li", null, t("admin.route_sending", { name: file.name, n: index + 1, count: files.length }));
    progress.append(line);
    let problem;
    try {
      problem = await sendRoute(file);
    } catch {
      problem = t("no_answer");
    }
    if (problem) refused += 1;
    line.textContent = problem
      ? t("admin.route_refused", { name: file.name, problem })
      : t("admin.route_sent", { name: file.name });
  }
  await routes();
  if (refused) return t("admin.routes_refused", { n: refused, count: files.length });
  document.getElementById("route-form").reset();
  return null;
});

// The home page's pictures an administrator gave, each to take back: the
// page shows two of them drawn at random, and the game's own without any.
async function homeShots() {
  const answer = await api("GET", "/admin/home/shots");
  const section = document.getElementById("home");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  const list = document.getElementById("shots");
  list.replaceChildren();
  for (const shot of answer.body) {
    const item = element("li");
    const alts = shot.alts || {};
    const words = alts[LANG] || Object.values(alts)[0];
    const picture = element("img");
    picture.src = shot.src;
    picture.alt = words || t("admin.home_picture", { id: shot.id });
    picture.width = 248;
    picture.height = 140;
    picture.loading = "lazy";
    const facts = t(shot.large ? "admin.home_added_large" : "admin.home_added", {
      date: when(shot.created_at),
      size: Math.round(shot.size / 1024).toLocaleString(LOCALE),
    });
    item.append(
      picture,
      element("p", "meta", facts),
      element("p", "meta", words || t("admin.home_no_alt")),
      buttons(button(t("admin.home_remove"), "button quiet", t("admin.home_picture", { id: shot.id }),
        () => api("DELETE", `/admin/home/shots/${shot.id}`), t("admin.home_confirm_remove"))),
    );
    list.append(lined(item));
  }
  document.getElementById("no-shots").hidden = list.children.length > 0;
  counted("home", answer.body.length, false);
}

// The picture chosen, framed as the home page will show it (crop.js).
const shotForm = document.getElementById("shot-form");
const cropFacts = document.getElementById("crop-facts");
// The size the home page shows a picture at, and the same for a screen
// with twice the pixels, sent too when the frame holds enough of them.
const SHOT = [1240, 698];
const LARGE_SHOT = [2480, 1396];
const LARGE_FROM = 1860;
const frame = cropper(document.getElementById("crop"), shotForm.elements.zoom, () => {
  const size = frame.size();
  if (!size) return;
  const key = size.frame < SHOT[0] ? "admin.home_small" : size.frame >= LARGE_FROM ? "admin.home_facts_large" : "admin.home_facts";
  cropFacts.textContent = t(key, { width: size.width, height: size.height, crop: size.frame });
});

shotForm.elements.file.addEventListener("change", async () => {
  const error = shotForm.querySelector(".error");
  error.hidden = true;
  const file = shotForm.elements.file.files[0];
  if (!file) {
    frame.clear();
    hide("cropper");
    return;
  }
  try {
    await frame.load(file);
    show("cropper");
  } catch {
    frame.clear();
    hide("cropper");
    error.textContent = t("admin.home_unreadable");
    error.hidden = false;
  }
});

// Sends a picture as it is. Resolves with { status, body } whatever the
// status.
async function sendPicture(method, path, picture) {
  const response = await fetch("/api/v1" + path, {
    method,
    credentials: "same-origin",
    headers: { "Accept-Language": LANG, "Content-Type": picture.type },
    body: picture,
  });
  let body = null;
  try {
    body = await response.json();
  } catch {
    // Not JSON: the refusal says so in general terms.
  }
  return { status: response.status, body };
}

// Adds what the frame holds to the home page: the picture, the same twice
// as large when the frame holds the pixels for it, then what it shows.
onSubmit(shotForm, async (form) => {
  if (!frame.size()) return t("admin.home_choose");
  const picture = await frame.render(...SHOT);
  if (!picture) return t("admin.home_encoder");
  const sent = await sendPicture("POST", "/admin/home/shots", picture);
  if (sent.status !== 201) return refusal(sent);
  let problem = null;
  if (frame.size().frame >= LARGE_FROM) {
    const large = await frame.render(...LARGE_SHOT);
    const answer = large && await sendPicture("PUT", `/admin/home/shots/${sent.body.id}/large`, large);
    if (answer && answer.status >= 400) problem = refusal(answer);
  }
  const alts = {};
  for (const lang of ["fr", "en", "de"]) {
    const words = form.get(`alt_${lang}`).trim();
    if (words) alts[lang] = words;
  }
  if (Object.keys(alts).length) {
    const answer = await api("PUT", `/admin/home/shots/${sent.body.id}/alt`, { alts });
    if (answer.status >= 400) problem = refusal(answer);
  }
  shotForm.reset();
  frame.clear();
  hide("cropper");
  await homeShots();
  return problem;
});

// The directory's entries, when this server keeps one.
async function instances() {
  const answer = await directory("GET", "/admin/instances");
  const section = document.getElementById("directory");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  const list = document.getElementById("listings");
  list.replaceChildren();
  for (const listing of answer.body) {
    const item = element("li");
    const title = element("p", "who");
    title.append(element("strong", null, `@${listing.handle}`), ` · ${listing.name}`);
    item.append(title);
    const by = listing.proposed_by ? t("admin.proposed_by", { name: listing.proposed_by }) : t("admin.this_server");
    item.append(element("p", "meta", `${listing.url} · ${by} · ${named("admin.listing.", listing.state)}`));
    // Its key, which its listing proved, or none: vouched for by its
    // address alone.
    const key = listing.key ? t("admin.listing_key", { key: listing.key }) : t("admin.listing_no_key");
    item.append(element("p", "meta", key));
    if (listing.description) item.append(element("p", "message", listing.description));
    const row = [];
    if (listing.state !== "listed") row.push(listingAction(t("admin.accept"), "button", listing, "POST", "/accept"));
    if (listing.state === "pending") row.push(listingAction(t("admin.refuse"), "button quiet", listing, "POST", "/reject"));
    if (listing.state === "listed") {
      row.push(listingAction(t("admin.suspend"), "button quiet", listing, "POST", "/suspend", t("admin.confirm_suspend", { name: `@${listing.handle}` })));
    }
    if (listing.key) {
      row.push(listingAction(t("admin.revoke_key"), "button quiet", listing, "DELETE", "/key", t("admin.confirm_revoke_key", { name: `@${listing.handle}` })));
    }
    row.push(button(t("admin.new_listing"), "button quiet", `@${listing.handle}`, () => {
      const pasted = prompt(t("admin.paste_listing", { name: `@${listing.handle}` }));
      if (!pasted) return Promise.resolve({ status: 204 });
      let body;
      try {
        body = JSON.parse(pasted.trim().replace(/^listing:\s*/, ""));
      } catch {
        return Promise.resolve({ status: 400, body: { code: "invalid_url" } });
      }
      return directory("POST", `/admin/instances/${listing.id}/key`, body);
    }));
    row.push(listingAction(t("admin.delete"), "button quiet", listing, "DELETE", "", t("admin.confirm_delete_listing", { name: `@${listing.handle}` })));
    item.append(buttons(...row));
    list.append(lined(item));
  }
  counted("directory", answer.body.filter((listing) => listing.state === "pending").length, true);
}

// The API keys administrators made for their tools: never the keys
// themselves, which are shown once, when made.
async function keys() {
  const answer = await api("GET", "/admin/keys");
  const section = document.getElementById("keys");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  const list = document.getElementById("key-list");
  list.replaceChildren();
  for (const key of answer.body) {
    const item = element("li");
    const title = element("p", "who");
    title.append(element("strong", null, key.name), ` · ${named("admin.scope.", key.scope)}`);
    item.append(title);
    const used = key.used_at ? t("admin.key_used", { date: moment(key.used_at) }) : t("admin.key_unused");
    item.append(element("p", "meta", `${t("admin.key_made", { name: key.owner, date: when(key.created_at) })} · ${used}`));
    item.append(buttons(button(t("admin.key_revoke"), "button quiet", key.name,
      () => api("DELETE", `/admin/keys/${key.id}`), t("admin.confirm_key_revoke", { name: key.name }))));
    list.append(lined(item));
  }
  document.getElementById("no-keys").hidden = answer.body.length > 0;
  counted("keys", answer.body.length, false);
}

document.getElementById("key-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target;
  const error = form.querySelector(".error");
  error.hidden = true;
  const answer = await api("POST", "/admin/keys", {
    name: form.elements.name.value,
    scope: form.elements.scope.value,
  });
  if (answer.status !== 201) {
    error.textContent = refusal(answer);
    error.hidden = false;
    return;
  }
  form.reset();
  // Shown this once: copied by whoever made it.
  document.getElementById("made-key-value").textContent = answer.body.api_key;
  show("made-key");
  await keys();
});

// What the server mails this administrator as one: what each version
// changes for whoever runs it, on the Monday after.
async function mails() {
  const answer = await api("GET", "/admin/mails");
  const section = document.getElementById("mails");
  section.hidden = answer.status !== 200;
  if (answer.status !== 200) return;
  document.getElementById("admin-news").checked = answer.body.news !== false;
}

document.getElementById("admin-news").addEventListener("change", async (event) => {
  const box = event.currentTarget;
  const error = document.getElementById("mails-error");
  error.hidden = true;
  box.disabled = true;
  try {
    const answer = await api("PUT", "/admin/mails", { news: box.checked });
    if (answer.status !== 200) {
      box.checked = !box.checked;
      error.textContent = refusal(answer);
      error.hidden = false;
    }
  } catch {
    box.checked = !box.checked;
  } finally {
    box.disabled = false;
  }
});

// The labels beside an account's name: where it stands when it cannot log
// in (banned in red, the other states in grey), an administrator's, one
// linked with Strava (which counts the athletes of this server's
// application, in Strava's colour), a second factor.
const STATE_TAGS = {
  unverified: "admin.tag_unverified",
  rejected: "admin.tag_rejected",
  disabled: "admin.tag_disabled",
};

function tags(title, user) {
  const tag = (className, text, hint) => {
    const label = element("span", className, text);
    if (hint) label.title = hint;
    title.append(" ", label);
  };
  if (user.ban) tag("tag banned", t("admin.tag_banned"));
  else if (STATE_TAGS[user.state]) tag("tag off", t(STATE_TAGS[user.state]));
  if (user.is_admin) tag("tag admin", t("admin.administrator"));
  if (user.strava) tag("tag strava", "Strava");
  if (user.mfa) tag("tag", t("admin.mfa_on"), t("admin.mfa_title"));
}

// What is known of an account: their names, which only they and the
// administrators read, their address, when they asked, what they wrote.
function about(item, user) {
  const names = [user.first_name, user.last_name].filter(Boolean).join(" ");
  if (names) item.append(element("p", "meta", names));
  const details = [user.email || t("admin.no_email"), t("admin.asked_on", { date: when(user.created_at) })];
  item.append(element("p", "meta facts", details.join(" · ")));
  if (user.message) item.append(element("p", "message", user.message));
}

// An account asked for, on its line.
function person(user) {
  const item = element("li");
  const title = element("p", "who");
  title.append(element("strong", null, user.display_name), ` (${user.username})`);
  tags(title, user);
  item.append(title);
  about(item, user);
  return item;
}

// The accounts (but those asked for), as the server last gave them, and
// those of them shown: of the state chosen (all of them at first), with
// what is ticked, and whose names or address hold what is searched for.
let accounts = [];
const filter = { state: "", has: new Set(), search: "" };

const IN_STATE = {
  "": () => true,
  active: (user) => user.state === "active",
  disabled: (user) => user.state === "disabled" && !user.ban,
  banned: (user) => Boolean(user.ban),
  rejected: (user) => user.state === "rejected",
  unverified: (user) => user.state === "unverified",
};

const HAS = {
  strava: (user) => user.strava,
  mfa: (user) => user.mfa,
  admin: (user) => user.is_admin,
};

function shown(user) {
  if (!(IN_STATE[filter.state] || IN_STATE[""])(user)) return false;
  for (const has of filter.has) if (!HAS[has](user)) return false;
  if (!filter.search) return true;
  return [user.display_name, user.username, user.email, user.first_name, user.last_name]
    .some((text) => text && text.toLowerCase().includes(filter.search));
}

for (const chip of document.querySelectorAll("#account-states .chip")) {
  chip.addEventListener("click", () => {
    filter.state = chip.dataset.state;
    for (const other of document.querySelectorAll("#account-states .chip")) {
      other.setAttribute("aria-pressed", String(other === chip));
    }
    drawAccounts();
  });
}

for (const chip of document.querySelectorAll("#account-has .chip")) {
  chip.addEventListener("click", () => {
    const on = !filter.has.has(chip.dataset.has);
    if (on) filter.has.add(chip.dataset.has);
    else filter.has.delete(chip.dataset.has);
    chip.setAttribute("aria-pressed", String(on));
    drawAccounts();
  });
}

document.getElementById("account-search").addEventListener("input", (event) => {
  filter.search = event.target.value.trim().toLowerCase();
  drawAccounts();
});

const accountFolds = foldable(document.getElementById("account-list"), document.getElementById("fold-accounts"));

// The accounts shown, each folded down to its line (its picture, its
// names, its labels, its address) at first.
function drawAccounts() {
  const list = document.getElementById("account-list");
  list.replaceChildren();
  const me = document.getElementById("who").textContent;
  const showing = accounts.filter(shown);
  for (const user of showing) list.append(account(user, me));
  accountFolds.says();
  document.getElementById("account-count").textContent =
    showing.length === accounts.length
      ? t("admin.accounts_all", { n: accounts.length })
      : t("admin.accounts_shown", { n: showing.length, count: accounts.length });
  document.getElementById("no-accounts").hidden = showing.length > 0 || accounts.length === 0;
}

function account(user, me) {
  const row = element("li");
  const item = accountFolds.fold(user.id, false);
  const title = element("summary", "who");
  // A picture members should not see.
  if (user.avatar) {
    const picture = element("img", "avatar");
    picture.alt = "";
    picture.width = 40;
    picture.height = 40;
    picture.src = `/api/v1/riders/${encodeURIComponent(user.username)}/avatar?v=${user.avatar}`;
    title.append(picture);
  }
  title.append(element("strong", null, user.display_name), ` (${user.username})`);
  tags(title, user);
  if (user.email) title.append(element("span", "excerpt", user.email));
  accountFolds.summary(item, title);
  about(item, user);
  item.append(lastSeen(user));
  if (user.ban) {
    item.append(element("p", "meta", t("admin.banned_on", { date: when(user.ban.at), name: user.ban.by })));
    item.append(element("p", "message", user.ban.reason));
  }
  const actions = [];
  if (user.state === "active") {
    actions.push(action(t("admin.disable"), "button quiet", user, "POST", "/disable", t("admin.confirm_disable", { name: user.username })));
  }
  if ((user.state === "disabled" || user.state === "rejected") && !user.ban) {
    actions.push(action(t("admin.enable"), "button quiet", user, "POST", "/enable"));
  }
  if (user.ban) {
    actions.push(button(t("admin.lift_ban"), "button quiet", user.username,
      () => api("DELETE", `/admin/bans/${user.ban.id}`), t("admin.confirm_lift_ban", { email: user.ban.email })));
  } else if (user.email && user.username !== me) {
    const ban = element("button", "button quiet", t("admin.ban"));
    ban.type = "button";
    ban.addEventListener("click", () => askBan(user));
    actions.push(ban);
  }
  if (user.avatar) {
    actions.push(action(t("admin.remove_avatar"), "button quiet", user, "DELETE", "/avatar", t("admin.confirm_remove_avatar", { name: user.username })));
  }
  // Its link with Strava, which takes a place of the application's.
  if (user.strava) {
    actions.push(action(t("admin.revoke_strava"), "button quiet", user, "DELETE", "/strava", t("admin.confirm_revoke_strava", { name: user.username })));
  }
  actions.push(action(t("admin.delete"), "button quiet", user, "DELETE", "", t("admin.confirm_delete", { name: user.username })));
  item.append(buttons(...actions));
  row.append(item);
  return row;
}

// Banning an account's address: its user name typed again, and why. The
// button bans once both are there.
const banDialog = document.getElementById("ban-dialog");
const banForm = document.getElementById("ban-form");
const banButton = banForm.querySelector("button[type=submit]");
let banning = null;

function banReady() {
  const typed = banForm.elements.username.value.trim().toLowerCase();
  const reason = banForm.elements.reason.value.trim();
  banButton.disabled = !(banning && typed === banning.username && reason);
}

function askBan(user) {
  banning = user;
  banForm.reset();
  banForm.querySelector(".error").hidden = true;
  document.getElementById("ban-title").textContent = t("admin.ban_title", { name: user.display_name });
  document.getElementById("ban-retype").textContent = t("admin.ban_retype", { username: user.username });
  banReady();
  banDialog.showModal();
  banForm.elements.reason.focus();
}

banForm.addEventListener("input", banReady);
document.getElementById("ban-cancel").addEventListener("click", () => banDialog.close());

banForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (!banning) return;
  banButton.disabled = true;
  const error = banForm.querySelector(".error");
  error.hidden = true;
  const answer = await api("POST", `/admin/users/${banning.id}/ban`, {
    username: banForm.elements.username.value.trim(),
    reason: banForm.elements.reason.value,
  });
  if (answer.status !== 200) {
    error.textContent = refusal(answer);
    error.hidden = false;
    banReady();
    return;
  }
  banDialog.close();
  await lists();
});

// The addresses banned, those whose account is gone too: the latest
// first, each with why, and what lifts it.
async function bans() {
  const list = document.getElementById("ban-list");
  list.replaceChildren();
  const answer = await api("GET", "/admin/bans");
  if (answer.status !== 200) return;
  for (const ban of answer.body) {
    const item = element("li");
    const title = element("p", "who");
    title.append(element("strong", null, ban.email), ` (${ban.username})`);
    if (!ban.user_id) title.append(" ", element("span", "tag off", t("admin.tag_gone")));
    item.append(title);
    item.append(element("p", "meta", t("admin.banned_on", { date: when(ban.at), name: ban.by })));
    item.append(element("p", "message", ban.reason));
    item.append(buttons(button(t("admin.lift_ban"), "button quiet", ban.email,
      () => api("DELETE", `/admin/bans/${ban.id}`), t("admin.confirm_lift_ban", { email: ban.email }))));
    list.append(lined(item));
  }
  document.getElementById("no-bans").hidden = answer.body.length > 0;
}

// When an account was last used, by its game or on this site, and the
// version of the game it last played with, once a game said.
function lastSeen(user) {
  const parts = [user.seen_at ? t("admin.seen", { date: moment(user.seen_at) }) : t("admin.never_seen")];
  if (user.game) parts.push(t("admin.game", { version: user.game }));
  return element("p", "meta", parts.join(" · "));
}

function buttons(...nodes) {
  const row = element("p", "actions");
  row.append(...nodes);
  return row;
}

async function lists() {
  const answer = await api("GET", "/admin/users");
  if (answer.status === 401 || answer.status === 403) return start();
  if (answer.status !== 200) {
    const problem = document.getElementById("problem");
    problem.textContent = refusal(answer);
    show("problem");
    return;
  }
  const users = answer.body;

  const requests = document.getElementById("request-list");
  requests.replaceChildren();
  for (const user of users.filter((u) => u.state === "pending")) {
    const item = person(user);
    item.append(
      buttons(
        action(t("admin.approve"), "button", user, "POST", "/approve"),
        action(t("admin.refuse"), "button quiet", user, "POST", "/reject", t("admin.confirm_refuse", { name: user.username })),
      ),
    );
    requests.append(lined(item));
  }
  document.getElementById("no-requests").hidden = requests.children.length > 0;
  counted("requests", requests.children.length, true);

  accounts = users.filter((u) => u.state !== "pending");
  drawAccounts();
  counted("accounts", accounts.length, false);
  await bans();
  await stravaCapacity();
  await feedback();
  await telemetry();
  await proposals();
  await routes();
  await homeShots();
  await instances();
  await keys();
  await mails();
  choose();
}

// How many accounts are linked with Strava, of how many its application
// takes where the server was told: in the accent's colour once full.
async function stravaCapacity() {
  const line = document.getElementById("strava-capacity");
  const answer = await api("GET", "/admin/strava");
  if (answer.status !== 200) {
    line.hidden = true;
    return;
  }
  const { linked, athletes } = answer.body;
  line.textContent = athletes
    ? t("admin.strava_capacity", { n: linked, athletes })
    : t("admin.strava_linked", { n: linked });
  line.classList.toggle("due", Boolean(athletes && linked >= athletes));
  line.hidden = false;
}

// Shows the login form, the refusal or the lists, from who is logged in.
async function start() {
  hide("login", "code-form", "denied", "enrol-first", "panel");
  opened(false);
  const me = await api("GET", "/me");
  navAdmin(me.status === 200 && me.body.is_admin);
  if (me.status !== 200) return show("login");
  if (!me.body.is_admin) return show("denied");
  // The server requires a second factor, and this account has none yet:
  // nothing but adding one, on the account page.
  if (me.body.enrol && me.body.enrol.restricted) return show("enrol-first");
  document.getElementById("who").textContent = me.body.username;
  show("panel");
  opened(true);
  // A mail's link to the reports or the proposals opens on them.
  await lists();
}

loginForms(document.getElementById("login"), document.getElementById("code-form"), start);

document.getElementById("logout").addEventListener("click", async () => {
  await api("POST", "/web/logout");
  await start();
});

start().catch(() => show("login"));
