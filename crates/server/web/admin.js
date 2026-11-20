// The administrators' page: the accounts asked for, to approve or refuse,
// and the others, to switch off, on, or remove; what the players told
// the administrators; the routes shared with the members, to add, replace
// or remove.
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


// When something happened: its day and its hour.
function moment(seconds) {
  return new Date(seconds * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" });
}

// What the players told the administrators: the problems their games met
// and their comments, the latest first; a problem's stack and the game's
// log are fetched when asked for.
async function feedback() {
  const answer = await api("GET", "/admin/feedback");
  const list = document.getElementById("reports");
  list.replaceChildren();
  if (answer.status !== 200) return;
  for (const report of answer.body) {
    const item = element("li", report.done ? "done" : null);
    const title = element("p", "who");
    title.append(
      element("strong", null, report.from.display_name),
      ` (${report.from.username}) · ${named("admin.report.", report.kind)}`,
    );
    if (report.done) title.append(` · ${t("admin.report_done")}`);
    item.append(title);
    const facts = [moment(report.created_at), t("admin.report_version", { version: report.version })];
    if (report.system) facts.push(report.system);
    if (report.route) facts.push(t("admin.report_route", { name: report.route }));
    item.append(element("p", "meta", facts.join(" · ")));
    if (report.text) item.append(element("p", "message", report.text));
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
    const row = [];
    if (!report.done) {
      row.push(button(t("admin.report_mark_done"), "button quiet", name,
        () => api("POST", `/admin/feedback/${report.id}/done`)));
    }
    row.push(button(t("admin.delete"), "button quiet", name,
      () => api("DELETE", `/admin/feedback/${report.id}`), t("admin.confirm_report_delete")));
    item.append(buttons(...row));
    list.append(item);
  }
  document.getElementById("no-feedback").hidden = list.children.length > 0;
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
    const facts = t("admin.route_facts", {
      km: (route.length_m / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 1 }),
      climb: Math.round(route.climb_m).toLocaleString(LOCALE),
      size: (route.size / 1048576).toLocaleString(LOCALE, { maximumFractionDigits: 1 }),
      date: when(route.updated_at),
    });
    item.append(title, element("p", "meta", facts));
    item.append(
      buttons(
        button(t("admin.route_remove"), "button quiet", route.name,
          () => api("DELETE", `/admin/routes/${route.id}`),
          t("admin.confirm_route_remove", { name: route.name })),
      ),
    );
    list.append(item);
  }
  document.getElementById("no-routes").hidden = list.children.length > 0;
}

// Sends a route file as it is: it is shared, or replaces the one of its
// name. Says why not when it is refused.
async function sendRoute(file) {
  const response = await fetch("/api/v1/admin/routes", {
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
    if (listing.description) item.append(element("p", "message", listing.description));
    const row = [];
    if (listing.state !== "listed") row.push(listingAction(t("admin.accept"), "button", listing, "POST", "/accept"));
    if (listing.state === "pending") row.push(listingAction(t("admin.refuse"), "button quiet", listing, "POST", "/reject"));
    if (listing.state === "listed") {
      row.push(listingAction(t("admin.suspend"), "button quiet", listing, "POST", "/suspend", t("admin.confirm_suspend", { name: `@${listing.handle}` })));
    }
    row.push(listingAction(t("admin.delete"), "button quiet", listing, "DELETE", "", t("admin.confirm_delete_listing", { name: `@${listing.handle}` })));
    item.append(buttons(...row));
    list.append(item);
  }
}

function person(user) {
  const item = element("li");
  const title = element("p", "who");
  title.append(element("strong", null, user.display_name), ` (${user.username})`);
  if (user.is_admin) title.append(t("admin.administrator"));
  item.append(title);
  const details = [user.email || t("admin.no_email"), t("admin.asked_on", { date: when(user.created_at) })];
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
        action(t("admin.approve"), "button", user, "POST", "/approve"),
        action(t("admin.refuse"), "button quiet", user, "POST", "/reject", t("admin.confirm_refuse", { name: user.username })),
      ),
    );
    requests.append(item);
  }
  document.getElementById("no-requests").hidden = requests.children.length > 0;

  const accounts = document.getElementById("accounts");
  accounts.replaceChildren();
  for (const user of users.filter((u) => u.state !== "pending")) {
    const item = person(user);
    item.querySelector(".meta").append(` · ${named("admin.state.", user.state)}`);
    const row = [];
    if (user.state === "active") {
      row.push(action(t("admin.disable"), "button quiet", user, "POST", "/disable", t("admin.confirm_disable", { name: user.username })));
    }
    if (user.state === "disabled" || user.state === "rejected") {
      row.push(action(t("admin.enable"), "button quiet", user, "POST", "/enable"));
    }
    row.push(
      action(t("admin.delete"), "button quiet", user, "DELETE", "", t("admin.confirm_delete", { name: user.username })),
    );
    item.append(buttons(...row));
    accounts.append(item);
  }
  await feedback();
  await routes();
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
  // A mail's link to the reports: there once they are listed.
  if (location.hash === "#feedback") document.getElementById("feedback").scrollIntoView();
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
