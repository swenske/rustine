// "Mon compte": logging in, then changing one's password or address,
// proposing a track for a route, reading what happened to the account,
// or deleting it.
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
  show("account");
  opened(true);
  await Promise.all([proposals(), events(), mfa()]);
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

// The tracks this member proposed, where the server takes some.
async function proposals() {
  const server = await api("GET", "/server");
  const open = server.status === 200 && server.body.proposals;
  section("proposals").hidden = !open;
  if (!open) return;
  const answer = await api("GET", "/routes/proposals/mine");
  const list = section("my-proposals");
  list.replaceChildren();
  for (const proposal of answer.status === 200 ? answer.body : []) {
    const item = element("li");
    item.append(element("p", "who", proposal.name));
    const km = (proposal.length_m / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 1 });
    // Where it stands, in the reader's words.
    const state = "account.proposal." + proposal.state;
    const facts = [
      new Date(proposal.created_at * 1000).toLocaleDateString(LOCALE, { dateStyle: "medium" }),
      t("account.proposal_km", { km }),
      t(state),
    ];
    if (proposal.route) facts.push(t("account.proposal_route", { name: proposal.route }));
    item.append(element("p", "meta", facts.join(" · ")));
    if (proposal.answer) item.append(element("p", "message", proposal.answer));
    list.append(lined(item));
  }
  section("my-proposals-heading").hidden = list.children.length === 0;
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

accountForm("proposal", async (form) => {
  const file = form.get("file");
  if (!file || !file.size) return t("account.propose_choose");
  const answer = await api("POST", "/routes/proposals", {
    name: form.get("name").trim(),
    note: form.get("note"),
    gpx: await file.text(),
  });
  if (answer.status !== 201) return refusal(answer);
  await proposals();
  return null;
});

accountForm("delete", async (form) => {
  if (!confirm(t("account.confirm_delete"))) return null;
  const answer = await api("POST", "/me/delete", await typed(form, "password"));
  if (answer.status !== 204) return refusal(answer);
  hide("account");
  opened(false);
  navAdmin(false);
  show("deleted");
  return null;
});

start().catch(() => show("login"));
