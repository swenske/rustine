// The administrators' page: the accounts asked for, to approve or refuse,
// and the others, to switch off, on, or remove.
//
// Everything a person typed (names, messages) is put in the page as text,
// never as HTML.
"use strict";

const STATES = {
  unverified: "adresse à confirmer",
  pending: "en attente",
  active: "actif",
  rejected: "refusé",
  disabled: "désactivé",
};

function when(seconds) {
  return new Date(seconds * 1000).toLocaleDateString("fr-FR", { dateStyle: "medium" });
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
        problem.textContent = `${name} : ${refusal(answer)}`;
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

const LISTINGS = { pending: "proposé", listed: "dans l'annuaire", rejected: "refusé", suspended: "suspendu" };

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
    const by = listing.proposed_by ? `proposé par ${listing.proposed_by}` : "ce serveur";
    item.append(element("p", "meta", `${listing.url} · ${by} · ${LISTINGS[listing.state] || listing.state}`));
    if (listing.description) item.append(element("p", "message", listing.description));
    const row = [];
    if (listing.state !== "listed") row.push(listingAction("Accepter", "button", listing, "POST", "/accept"));
    if (listing.state === "pending") row.push(listingAction("Refuser", "button quiet", listing, "POST", "/reject"));
    if (listing.state === "listed") {
      row.push(listingAction("Suspendre", "button quiet", listing, "POST", "/suspend", `Retirer @${listing.handle} de l'annuaire ?`));
    }
    row.push(listingAction("Supprimer", "button quiet", listing, "DELETE", "", `Supprimer @${listing.handle} de l'annuaire ?`));
    item.append(buttons(...row));
    list.append(item);
  }
}

function person(user) {
  const item = element("li");
  const title = element("p", "who");
  title.append(element("strong", null, user.display_name), ` (${user.username})`);
  if (user.is_admin) title.append(" · administrateur");
  item.append(title);
  const details = [user.email || "sans adresse e-mail", `demandé le ${when(user.created_at)}`];
  item.append(element("p", "meta", details.join(" · ")));
  if (user.message) item.append(element("p", "message", user.message));
  return item;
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

  const requests = document.getElementById("requests");
  requests.replaceChildren();
  for (const user of users.filter((u) => u.state === "pending")) {
    const item = person(user);
    item.append(
      buttons(
        action("Valider", "button", user, "POST", "/approve"),
        action("Refuser", "button quiet", user, "POST", "/reject", `Refuser le compte de ${user.username} ?`),
      ),
    );
    requests.append(item);
  }
  document.getElementById("no-requests").hidden = requests.children.length > 0;

  const accounts = document.getElementById("accounts");
  accounts.replaceChildren();
  for (const user of users.filter((u) => u.state !== "pending")) {
    const item = person(user);
    item.querySelector(".meta").append(` · ${STATES[user.state] || user.state}`);
    const row = [];
    if (user.state === "active") {
      row.push(action("Désactiver", "button quiet", user, "POST", "/disable", `Désactiver le compte de ${user.username} ?`));
    }
    if (user.state === "disabled" || user.state === "rejected") {
      row.push(action("Réactiver", "button quiet", user, "POST", "/enable"));
    }
    row.push(
      action("Supprimer", "button quiet", user, "DELETE", "", `Supprimer définitivement le compte de ${user.username} ?`),
    );
    item.append(buttons(...row));
    accounts.append(item);
  }
  await instances();
}

// Shows the login form, the refusal or the lists, from who is logged in.
async function start() {
  hide("login", "denied", "panel");
  const me = await api("GET", "/me");
  if (me.status !== 200) return show("login");
  if (!me.body.is_admin) return show("denied");
  document.getElementById("who").textContent = me.body.username;
  show("panel");
  await lists();
}

onSubmit(document.getElementById("login"), async (form) => {
  const answer = await api("POST", "/web/login", {
    username: form.get("username").trim().toLowerCase(),
    password: form.get("password"),
  });
  if (answer.status !== 200) return refusal(answer);
  document.getElementById("login").reset();
  await start();
  return null;
});

document.getElementById("logout").addEventListener("click", async () => {
  await api("POST", "/web/logout");
  await start();
});

start().catch(() => show("login"));
