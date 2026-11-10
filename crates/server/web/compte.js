// "Mon compte": logging in, then changing one's password or address, or
// deleting the account.
"use strict";

const section = (id) => document.getElementById(id);

// Shows the login form or the account, from who is logged in.
async function start() {
  hide("login", "account", "deleted");
  const me = await api("GET", "/me");
  if (me.status !== 200) return show("login");
  section("name").textContent = me.body.display_name;
  section("username").textContent = me.body.username;
  section("address").textContent = me.body.email || "Pas d'adresse e-mail.";
  section("admin").hidden = !me.body.is_admin;
  show("account");
}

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
  if (form.get("new") !== form.get("again")) return "Les deux mots de passe diffèrent.";
  const answer = await api("POST", "/me/password", { current: form.get("current"), new: form.get("new") });
  return answer.status === 204 ? null : refusal(answer);
});

accountForm("email", async (form) => {
  const answer = await api("POST", "/me/email", { password: form.get("password"), email: form.get("email").trim() });
  return answer.status === 204 ? null : refusal(answer);
});

accountForm("delete", async (form) => {
  if (!confirm("Supprimer définitivement ton compte ?")) return null;
  const answer = await api("POST", "/me/delete", { password: form.get("password") });
  if (answer.status !== 204) return refusal(answer);
  hide("account");
  show("deleted");
  return null;
});

start().catch(() => show("login"));
