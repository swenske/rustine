// "Mon compte": logging in, then changing one's password, address or
// language,
// linking the services rides go on to, proposing a track for a route,
// reading again what one reported and proposed and what the
// administrators answered, reading what happened to the account, or
// deleting it.
"use strict";

const section = (id) => document.getElementById(id);

// Who is logged in: what a password typed again is proven for.
let username = null;
// The password typed in `form` (its field `name`), as the server takes it
// for this account (vault.js), with what else goes with it.
const typed = async (form, name, rest) => ({ ...(await secretOf(username, form.get(name), name === "password" ? null : name)), ...rest });

// The account's sections, one shown at a time.
const choose = sections(document.querySelector("#account .sections"));

// Shows the login form or the account, from who is logged in.
async function start() {
  hide("login", "code-form", "account", "deleted");
  opened(false);
  const me = await api("GET", "/me");
  navAdmin(me.status === 200 && me.body.is_admin);
  if (me.status !== 200) return show("login");
  section("name").textContent = me.body.display_name;
  section("username").textContent = me.body.username;
  username = me.body.username;
  section("address").textContent = me.body.email || t("account.no_email");
  showLanguage(me.body.lang);
  show("account");
  opened(true);
  await Promise.all([proposals(), reports(), events(), mfa(), services()]);
  choose();
}

// Whether this server and this browser can use security keys.
let keysHere = false;
// The key about to be taken away.
let removing = null;

// Two-step verification: off, being added, or on with what goes with it:
// an app, security keys, recovery codes, trusted devices.
async function mfa() {
  hide("mfa-asked", "mfa-reset", "mfa-off", "mfa-setup", "mfa-codes", "mfa-on", "keys", "mfa-more",
    "app-on", "app-off", "app-remove", "key-remove");
  const [answer, server] = await Promise.all([api("GET", "/me/mfa"), api("GET", "/server")]);
  if (answer.status !== 200) return;
  keysHere = server.status === 200 && Boolean(server.body.mfa && server.body.mfa.passkeys) && canUseKeys();
  const status = answer.body;
  if (status.enrol) {
    const asked = section("mfa-asked");
    const deadline = status.enrol.deadline && day(status.enrol.deadline);
    asked.textContent = status.enrol.restricted
      ? t("account.mfa_required_now")
      : deadline
        ? t("account.mfa_required_by", { date: deadline })
        : t("account.mfa_recommended");
    asked.hidden = false;
  }
  if (status.reset_at) {
    section("mfa-reset-text").textContent = t("account.mfa_reset_asked", { date: moment(status.reset_at) });
    show("mfa-reset");
  }
  showKeys(status.passkeys);
  section("keys").hidden = !keysHere && status.passkeys.length === 0;
  section("key-add").hidden = !keysHere;
  if (!status.totp && status.passkeys.length === 0) return show("mfa-off");
  section("mfa-left").textContent = t("account.mfa_codes_left", { n: status.recovery_left });
  show("mfa-on", "mfa-more");
  if (status.totp) {
    show("app-on");
    // The app alone: turning verification off takes it away.
    section("app-remove").hidden = status.passkeys.length === 0;
  } else {
    show("app-off");
  }
  await devices();
}

// The account's security keys and passkeys, each to take away.
function showKeys(keys) {
  const list = section("key-list");
  list.replaceChildren();
  for (const key of keys) {
    const item = element("li");
    const name = key.name || t("account.key_unnamed");
    item.append(element("p", "who", name));
    const facts = [t("account.device_since", { date: day(key.created_at) })];
    if (key.last_used_at) facts.push(t("account.device_used", { date: moment(key.last_used_at) }));
    item.append(element("p", "meta", facts.join(" · ")));
    const remove = element("button", "button quiet", t("account.device_forget"));
    remove.type = "button";
    remove.addEventListener("click", () => {
      removing = key.id;
      section("key-remove-text").textContent = t("account.key_remove_text", { name });
      show("key-remove");
      section("key-remove").querySelector("input[name=password]").focus();
    });
    const row = element("p", "actions");
    row.append(remove);
    item.append(row);
    list.append(lined(item));
  }
}

const day = (seconds) => new Date(seconds * 1000).toLocaleDateString(LOCALE, { dateStyle: "long" });
const moment = (seconds) => new Date(seconds * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" });

// The codes to keep, shown this once.
function showCodes(codes) {
  const list = section("mfa-code-list");
  list.replaceChildren(...codes.map((code) => element("li", null, code)));
  hide("mfa-asked", "mfa-setup", "mfa-on", "mfa-off", "keys", "mfa-more");
  show("mfa-codes");
}

// An app to add: its secret, as a QR code and as a key to type.
async function addApp() {
  const answer = await api("POST", "/me/mfa/totp");
  if (answer.status !== 200) return;
  section("mfa-secret").textContent = answer.body.secret.replace(/(.{4})/g, "$1 ").trim();
  section("mfa-qr").src = "/api/v1/me/mfa/totp/qr.svg?at=" + Date.now();
  hide("mfa-off", "mfa-on", "keys", "mfa-more");
  show("mfa-setup");
  section("mfa-confirm").querySelector("input").focus();
}

section("mfa-start").addEventListener("click", addApp);
section("app-add").addEventListener("click", addApp);

onSubmit(section("app-remove"), async (form) => {
  const answer = await api("POST", "/me/mfa/totp/remove", await typed(form, "password", { code: form.get("code").trim() }));
  if (answer.status !== 204) return refusal(answer);
  section("app-remove").reset();
  await Promise.all([mfa(), events()]);
  return null;
});

onSubmit(section("key-add"), async (form) => {
  let answer = await api("POST", "/me/mfa/passkeys/start");
  if (answer.status !== 200) return refusal(answer);
  let credential;
  try {
    credential = await keyCreate(answer.body);
  } catch {
    return t("key.failed");
  }
  answer = await api("POST", "/me/mfa/passkeys/finish", { name: form.get("name").trim(), credential });
  if (answer.status !== 200) return refusal(answer);
  section("key-add").reset();
  if (answer.body.codes.length) showCodes(answer.body.codes);
  else await mfa();
  await events();
  return null;
});

onSubmit(section("key-remove"), async (form) => {
  const body = await typed(form, "password", { code: form.get("code").trim() });
  const answer = await api("POST", `/me/mfa/passkeys/${removing}/remove`, body);
  if (answer.status !== 204) return refusal(answer);
  section("key-remove").reset();
  removing = null;
  await Promise.all([mfa(), events()]);
  return null;
});

onSubmit(section("mfa-confirm"), async (form) => {
  const answer = await api("POST", "/me/mfa/totp/confirm", { code: form.get("code").trim() });
  if (answer.status !== 200) return refusal(answer);
  section("mfa-confirm").reset();
  if (answer.body.codes.length) showCodes(answer.body.codes);
  else await mfa();
  await events();
  return null;
});

section("mfa-codes-done").addEventListener("click", async () => {
  section("mfa-code-list").replaceChildren();
  await mfa();
});

section("mfa-keep").addEventListener("click", async () => {
  await api("POST", "/me/mfa/reset/cancel");
  await Promise.all([mfa(), events()]);
});

onSubmit(section("mfa-renew"), async (form) => {
  const answer = await api("POST", "/me/mfa/recovery", await typed(form, "password", { code: form.get("code").trim() }));
  if (answer.status !== 200) return refusal(answer);
  section("mfa-renew").reset();
  showCodes(answer.body.codes);
  await events();
  return null;
});

onSubmit(section("mfa-remove"), async (form) => {
  if (!confirm(t("account.confirm_mfa_off"))) return null;
  const answer = await api("POST", "/me/mfa/off", await typed(form, "password", { code: form.get("code").trim() }));
  if (answer.status !== 204) return refusal(answer);
  section("mfa-remove").reset();
  await Promise.all([mfa(), events()]);
  return null;
});

// The computers and browsers trusted to skip the second factor, each to
// take back.
async function devices() {
  const answer = await api("GET", "/me/devices");
  const list = section("devices");
  list.replaceChildren();
  for (const device of answer.status === 200 ? answer.body : []) {
    const item = element("li");
    const kind = "account.device." + device.kind;
    item.append(element("p", "who", device.name || t(kind)));
    const facts = [t(kind), t("account.device_since", { date: day(device.created_at) })];
    if (device.last_used_at) facts.push(t("account.device_used", { date: moment(device.last_used_at) }));
    item.append(element("p", "meta", facts.join(" · ")));
    const forget = element("button", "button quiet", t("account.device_forget"));
    forget.type = "button";
    forget.addEventListener("click", async () => {
      await api("DELETE", "/me/devices/" + device.id);
      await Promise.all([devices(), events()]);
    });
    const row = element("p", "actions");
    row.append(forget);
    item.append(row);
    list.append(lined(item));
  }
  section("no-devices").hidden = list.children.length > 0;
}

// The account's security journal, the latest first: what happened, when,
// who did it and from where.
async function events() {
  const answer = await api("GET", "/me/security");
  const list = section("events");
  list.replaceChildren();
  for (const event of answer.status === 200 ? answer.body : []) {
    const item = element("li");
    const what = "account.event." + event.kind;
    item.append(element("p", "who", t(what)));
    const when = new Date(event.at * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" });
    const facts = [when, who(event)];
    if (event.ip) facts.push(t("account.event_from", { ip: event.ip }));
    item.append(element("p", "meta", facts.join(" · ")));
    list.append(lined(item));
  }
  section("no-events").hidden = list.children.length > 0;
}

// Who did what the journal says.
function who(event) {
  if (event.by === "administrator") return t("account.by_administrator", { name: event.by_name || "" });
  const by = "account.by." + event.by;
  return t(by);
}

// What this server does, once asked.
let serving = null;
async function server() {
  if (!serving) {
    const answer = await api("GET", "/server");
    serving = answer.status === 200 ? answer.body : {};
  }
  return serving;
}

// The services rides go on to: Strava, where this server has an
// application of its own there; and a word to the administrators for
// another one, where they take comments.
async function services() {
  hide("strava-none", "strava-off", "strava-on", "strava-broken", "strava-error");
  const info = await server();
  section("suggest").hidden = !info.feedback;
  if (!info.strava) return show("strava-none");
  const answer = await api("GET", "/connections");
  if (answer.status !== 200) return null;
  return linked(answer.body);
}

// What the server says of the link: none, or whose account at Strava,
// since when, and what goes there.
function linked(connections) {
  hide("strava-off", "strava-on", "strava-broken");
  const link = connections.strava;
  if (!link) return show("strava-off");
  // A name Strava gave: as text.
  section("strava-linked").textContent = t("account.strava_linked", { athlete: link.athlete, date: day(link.linked_at) });
  section("strava-auto").checked = link.auto;
  section("export-position").checked = connections.export_position;
  section("strava-broken").hidden = !link.broken;
  return show("strava-on");
}

// Only Strava's own pages are ever opened, as in the game.
const stravaPage = (url) => typeof url === "string" && url.startsWith("https://www.strava.com/");

// Something of the link, once per click: its control disabled meanwhile,
// what went wrong said under it.
async function withStrava(control, action) {
  const error = section("strava-error");
  error.hidden = true;
  control.disabled = true;
  try {
    const problem = await action();
    if (problem) {
      error.textContent = problem;
      error.hidden = false;
    }
  } catch {
    error.textContent = t("no_answer");
    error.hidden = false;
  }
  control.disabled = false;
}

// A linking starts here as it does in the game: Strava asks its member,
// then sends them back to this site's /strava page, which names the
// Rustine account and links nothing before a click.
for (const id of ["strava-link", "strava-again"]) {
  section(id).addEventListener("click", (event) => withStrava(event.currentTarget, async () => {
    const answer = await api("POST", "/connections/strava/link");
    if (answer.status !== 200) return refusal(answer);
    if (!stravaPage(answer.body.url)) return t("account.strava_odd");
    location.assign(answer.body.url);
    return null;
  }));
}

section("strava-unlink").addEventListener("click", (event) => withStrava(event.currentTarget, async () => {
  if (!confirm(t("account.confirm_unlink"))) return null;
  const answer = await api("DELETE", "/connections/strava");
  if (answer.status !== 204) return refusal(answer);
  await Promise.all([services(), events()]);
  return null;
}));

// What goes to Strava, and whether it says where the ride went.
for (const [id, setting] of [["strava-auto", "strava_auto"], ["export-position", "export_position"]]) {
  section(id).addEventListener("change", (event) => {
    const box = event.currentTarget;
    withStrava(box, async () => {
      const answer = await api("PUT", "/connections", { [setting]: box.checked });
      if (answer.status !== 200) {
        box.checked = !box.checked;
        return refusal(answer);
      }
      linked(answer.body);
      return null;
    });
  });
}

// Proposing a track, where the server takes some.
async function proposals() {
  section("proposals").hidden = !(await server()).proposals;
}

// A word of the server's (a kind, a state) in the reader's words, or as
// the server names it when this page does not know it yet.
const said = (prefix, word) =>
  (window.RUSTINE_TEXTS || {})[prefix + word] !== undefined ? t(prefix + word) : word;

// What this member told the administrators and the tracks they proposed,
// the latest first: where each stands, and what the administrators
// answered.
async function reports() {
  const info = await server();
  const open = Boolean(info.feedback || info.proposals);
  section("reports").hidden = !open;
  if (!open) return;
  const [told, proposed] = await Promise.all([
    info.feedback ? api("GET", "/me/feedback") : null,
    info.proposals ? api("GET", "/routes/proposals/mine") : null,
  ]);
  const items = [];
  for (const report of told && told.status === 200 ? told.body : []) {
    items.push({ at: report.created_at, node: reported(report) });
  }
  for (const proposal of proposed && proposed.status === 200 ? proposed.body : []) {
    items.push({ at: proposal.created_at, node: proposalItem(proposal) });
  }
  items.sort((a, b) => b.at - a.at);
  const list = section("my-reports");
  list.replaceChildren(...items.map((item) => lined(item.node)));
  section("no-reports").hidden = items.length > 0;
}

// A report: what it was, when and where it stands, what was written, its
// picture, and the administrators' answer.
function reported(report) {
  const item = element("li");
  const title = element("p", "who", said("account.report.", report.kind));
  item.append(title);
  const facts = [day(report.created_at), said("account.status.", report.status)];
  if (report.route) facts.push(t("account.report_route", { name: report.route }));
  if (report.road_m !== undefined && report.road_m !== null) {
    const km = (report.road_m / 1000).toLocaleString(LOCALE, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    facts.push(t("account.report_km", { km }));
  }
  item.append(element("p", "meta", facts.join(" · ")));
  if (report.text) item.append(element("p", "message", report.text));
  if (report.has_picture) {
    const address = `/api/v1/me/feedback/${report.id}/picture`;
    const link = element("a", "report-picture");
    link.href = address;
    link.target = "_blank";
    link.rel = "noopener";
    const picture = element("img");
    picture.src = address;
    picture.alt = t("account.report_picture");
    picture.loading = "lazy";
    link.append(picture);
    item.append(link);
  }
  if (report.answer) item.append(answered(report.answer, report.answered_at));
  return item;
}

// What the administrators answered, and when.
function answered(text, at) {
  const box = element("div", "answer");
  if (at) box.append(element("p", "meta", t("account.report_answer", { date: day(at) })));
  box.append(element("p", "message", text));
  return box;
}

// A track proposed: its name, when, how long, where it stands, and the
// administrators' word.
function proposalItem(proposal) {
  const item = element("li");
  item.append(element("p", "who", `${t("account.report.proposal")} · ${proposal.name}`));
  const km = (proposal.length_m / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 1 });
  const facts = [day(proposal.created_at), said("account.proposal.", proposal.state), t("account.proposal_km", { km })];
  if (proposal.route) facts.push(t("account.proposal_route", { name: proposal.route }));
  item.append(element("p", "meta", facts.join(" · ")));
  if (proposal.note) item.append(element("p", "message", proposal.note));
  if (proposal.answer) item.append(answered(proposal.answer, proposal.decided_at));
  return item;
}

// A track chosen: the name it gives itself, as the route's, unless one
// was typed.
section("proposal").querySelector("input[type=file]").addEventListener("change", async (event) => {
  const file = event.target.files[0];
  const name = section("proposal").querySelector("input[name=name]");
  if (!file || name.value.trim()) return;
  try {
    const gpx = new DOMParser().parseFromString(await file.text(), "application/xml");
    const named = gpx.querySelector("trk > name, rte > name, metadata > name");
    name.value = named ? named.textContent.trim() : file.name.replace(/\.gpx$/i, "");
  } catch {
    // The name is the player's to type.
  }
});

// A form of the account: its action, then its good news.
function accountForm(id, action) {
  const form = section(id);
  const good = form.querySelector(".good");
  onSubmit(form, async (data) => {
    if (good) good.hidden = true;
    const problem = await action(data);
    if (problem) return problem;
    form.reset();
    if (good) good.hidden = false;
    return null;
  });
}

loginForms(section("login"), section("code-form"), start);

section("logout").addEventListener("click", async () => {
  await api("POST", "/web/logout");
  await start();
});

accountForm("password", async (form) => {
  if (form.get("new") !== form.get("again")) return t("passwords_differ");
  const problem = passwordProblem(form.get("new"));
  if (problem) return problem;
  // The new one as its keys (from now on the account takes proofs), and
  // the key of its vault wrapped by it.
  const body = await passwordChange(username, form.get("current"), form.get("new"));
  const answer = await api("POST", "/me/password", body);
  return answer.status === 204 ? null : refusal(answer);
});

accountForm("email", async (form) => {
  const answer = await api("POST", "/me/email", await typed(form, "password", { email: form.get("email").trim() }));
  return answer.status === 204 ? null : refusal(answer);
});

// The account's language: its mails', and the one its games speak on
// every device. The page goes over to it once it is chosen.
function showLanguage(lang) {
  const picker = section("language").elements.lang;
  const chosen = lang || LANG;
  for (const option of picker.options) option.defaultSelected = option.value === chosen;
  picker.value = chosen;
}

onSubmit(section("language"), async (form) => {
  const good = section("language").querySelector(".good");
  good.hidden = true;
  const lang = form.get("lang");
  const answer = await api("PUT", "/me/profile", { lang });
  if (answer.status !== 200) return refusal(answer);
  showLanguage(answer.body.lang);
  if (lang !== LANG) {
    location.assign(`/${lang}/compte#language`);
    return null;
  }
  good.hidden = false;
  return null;
});

accountForm("proposal", async (form) => {
  const file = form.get("file");
  if (!file || !file.size) return t("account.propose_choose");
  const answer = await api("POST", "/routes/proposals", {
    name: form.get("name").trim(),
    note: form.get("note"),
    gpx: await file.text(),
  });
  if (answer.status !== 201) return refusal(answer);
  await reports();
  return null;
});

// Another service to link, proposed to the administrators: a comment, as
// the game sends them, in the member's words.
accountForm("suggest", async (form) => {
  const note = form.get("note").trim();
  const asked = t("account.suggest_text", { service: form.get("service").trim() });
  const text = note ? `${asked}\n\n${note}` : asked;
  const answer = await api("POST", "/feedback", { kind: "comment", text, version: "" });
  if (answer.status !== 201) return refusal(answer);
  await reports();
  return null;
});

accountForm("delete", async (form) => {
  if (!confirm(t("account.confirm_delete"))) return null;
  const answer = await api("POST", "/me/delete", await typed(form, "password"));
  if (answer.status !== 204) return refusal(answer);
  hide("account");
  opened(false);
  navAdmin(false);
  navMember(false);
  show("deleted");
  return null;
});

start().catch(() => show("login"));
