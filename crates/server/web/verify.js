// The page a verification mail links to. Opening the link changes nothing:
// mail scanners open links too. The button does.
"use strict";

let token = null;

// Shows the button when the address carries a token. Run again when only
// the fragment changes: the link opened in a tab already on this page.
function start() {
  token = linkToken() || token;
  hide("ask", "missing", "pending", "changed");
  show(token ? "ask" : "missing");
}

onSubmit(document.getElementById("ask"), async () => {
  const answer = await api("POST", "/email/verify", { token });
  if (answer.status !== 200) return refusal(answer);
  token = null;
  forgetToken();
  hide("ask");
  show(answer.body.state === "pending" ? "pending" : "changed");
  return null;
});

window.addEventListener("hashchange", start);
start();
