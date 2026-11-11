// The page Strava sends a player back to, once they said there whether
// this server may add rides to their account. What comes back names a
// linking that a game started, not who is reading this page: the page
// says whose Rustine account it is for, and links nothing before its
// reader agrees. Opening it changes nothing.
"use strict";

const query = new URLSearchParams(location.search);
const answer = {
  state: query.get("state"),
  code: query.get("code"),
  scope: query.get("scope") || "",
};
const denied = query.get("error");
// Out of the address bar, and of the history: Strava's code is for this
// page only. It goes along when the reader changes language.
const came = location.search;
history.replaceState(null, "", location.pathname);
for (const link of document.querySelectorAll(".languages a")) {
  link.addEventListener("click", () => {
    if (answer.code) link.search = came;
  });
}

async function start() {
  hide("ask", "missing", "denied", "linked");
  if (denied) return show("denied");
  if (!answer.state || !answer.code) return show("missing");
  const pending = await api("POST", "/connections/strava/pending", { state: answer.state });
  if (pending.status !== 200) return show("missing");
  // A name somebody typed: as text.
  document.getElementById("whose").textContent = t("strava.whose", {
    name: pending.body.display_name,
    username: pending.body.username,
  });
  return show("ask");
}

onSubmit(document.getElementById("ask"), async () => {
  const done = await api("POST", "/connections/strava/callback", answer);
  if (done.status !== 204) return refusal(done);
  answer.code = null;
  hide("ask");
  show("linked");
  return null;
});

start();
