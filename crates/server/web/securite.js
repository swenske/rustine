// The page the mail links to when whoever runs the server asked for an
// account's second factors to go: its owner keeps them here. Opening the
// link changes nothing: mail scanners open links too. The button does.
"use strict";

let token = null;

function start() {
  token = linkToken() || token;
  hide("ask", "missing", "kept");
  show(token ? "ask" : "missing");
}

onSubmit(document.getElementById("ask"), async () => {
  const answer = await api("POST", "/mfa/reset/cancel", { token });
  if (answer.status !== 204) return refusal(answer);
  token = null;
  forgetToken();
  hide("ask");
  show("kept");
  return null;
});

window.addEventListener("hashchange", start);
start();
