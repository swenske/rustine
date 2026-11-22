// "Mot de passe oublié": without a link, asks for one; with the link of
// the mail, lets its holder choose a new password.
"use strict";

let token = null;

// Run again when only the fragment changes: the mail's link opened in a
// tab already on this page.
function start() {
  token = linkToken() || token;
  hide("forgot", "sent", "choose", "done");
  show(token ? "choose" : "forgot");
}

onSubmit(document.getElementById("choose"), async (form) => {
  if (form.get("password") !== form.get("again")) {
    return t("passwords_differ");
  }
  const problem = passwordProblem(form.get("password"));
  if (problem) return problem;
  // Its keys: the server never sees it (vault.js).
  const answer = await api("POST", "/password/reset", { token, new_password: await newPassword(form.get("password")) });
  if (answer.status !== 204) return refusal(answer);
  token = null;
  forgetToken();
  hide("choose");
  show("done");
  return null;
});

onSubmit(document.getElementById("forgot"), async (form) => {
  const answer = await api("POST", "/password/forgot", { email: form.get("email") });
  if (answer.status !== 204) return refusal(answer);
  hide("forgot");
  show("sent");
  return null;
});

window.addEventListener("hashchange", start);
start();
