// The page a game opens to have its sign-in approved with a security key,
// which games cannot ask themselves. The code the game shows comes
// first: a link alone, sent by someone else, approves nothing. Opening
// the page changes nothing.
"use strict";

let token = null;
// What the key is asked, once the code was right.
let options = null;

function start() {
  token = linkToken() || token;
  hide("ask", "sign", "missing", "no-keys", "approved");
  if (!token) return show("missing");
  if (!canUseKeys()) return show("no-keys");
  show("ask");
  document.querySelector("#ask input").focus();
}

onSubmit(document.getElementById("ask"), async (form) => {
  const answer = await api("POST", "/sign-in/approval", { token, code: form.get("code").trim() });
  if (answer.status !== 200) return refusal(answer);
  options = answer.body.options;
  const who = { name: answer.body.display_name, username: answer.body.username };
  document.getElementById("whose").textContent = answer.body.device
    ? t("approve.whose_on", { ...who, device: answer.body.device })
    : t("approve.whose", who);
  hide("ask");
  show("sign");
  return null;
});

onSubmit(document.getElementById("sign"), async () => {
  let credential;
  try {
    credential = await keySign(options);
  } catch {
    return t("key.failed");
  }
  const answer = await api("POST", "/sign-in/approval/finish", { token, credential });
  if (answer.status !== 204) return refusal(answer);
  token = null;
  forgetToken();
  hide("sign");
  show("approved");
  return null;
});

window.addEventListener("hashchange", start);
start();
