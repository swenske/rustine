// Asking for an account from the website.
"use strict";

async function start() {
  const server = await api("GET", "/server");
  const open = server.status === 200 && server.body.registration === "approval" && server.body.initialized;
  show(open ? "ask" : "closed");
}

onSubmit(document.getElementById("ask"), async (form) => {
  if (form.get("password") !== form.get("again")) {
    return "Les deux mots de passe diffèrent.";
  }
  // A field people never see: whatever fills it in is not a person, and
  // is told what a person would be.
  if (!form.get("website")) {
    const optional = (name) => form.get(name).trim() || undefined;
    const answer = await api("POST", "/register", {
      username: form.get("username").trim().toLowerCase(),
      password: form.get("password"),
      email: form.get("email").trim(),
      display_name: optional("display_name"),
      message: optional("message"),
    });
    if (answer.status !== 201) return refusal(answer);
  }
  hide("ask");
  show("sent");
  return null;
});

start().catch(() => show("closed"));
