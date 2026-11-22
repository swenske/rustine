// "Mon compte": logging in, then changing one's password or address,
// proposing a track for a route, reading what happened to the account,
// or deleting it.
"use strict";

const section = (id) => document.getElementById(id);

// Shows the login form or the account, from who is logged in.
async function start() {
  hide("login", "account", "deleted");
  const me = await api("GET", "/me");
  if (me.status !== 200) return show("login");
  section("name").textContent = me.body.display_name;
  section("username").textContent = me.body.username;
  section("address").textContent = me.body.email || t("account.no_email");
  section("admin").hidden = !me.body.is_admin;
  show("account");
  await Promise.all([proposals(), events()]);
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
    list.append(item);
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
    list.append(item);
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

onSubmit(section("login"), async (form) => {
  const answer = await api("POST", "/web/login", {
    username: form.get("username").trim().toLowerCase(),
    password: form.get("password"),
  });
  if (answer.status !== 200) return refusal(answer);
  section("login").reset();
  await start();
  return null;
});

section("logout").addEventListener("click", async () => {
  await api("POST", "/web/logout");
  await start();
});

accountForm("password", async (form) => {
  if (form.get("new") !== form.get("again")) return t("passwords_differ");
  const answer = await api("POST", "/me/password", { current: form.get("current"), new: form.get("new") });
  return answer.status === 204 ? null : refusal(answer);
});

accountForm("email", async (form) => {
  const answer = await api("POST", "/me/email", { password: form.get("password"), email: form.get("email").trim() });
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
  const answer = await api("POST", "/me/delete", { password: form.get("password") });
  if (answer.status !== 204) return refusal(answer);
  hide("account");
  show("deleted");
  return null;
});

start().catch(() => show("login"));
