// Asking for an account from the website.
"use strict";

async function start() {
  const server = await api("GET", "/server");
  const open = server.status === 200 && server.body.registration === "approval" && server.body.initialized;
  show(open ? "ask" : "closed");
  // What the game may tell, where the server takes it.
  document.getElementById("telemetry").hidden = !(open && server.body.telemetry);
}

onSubmit(document.getElementById("ask"), async (form) => {
  if (form.get("password") !== form.get("again")) {
    return t("passwords_differ");
  }
  const problem = passwordProblem(form.get("password"));
  if (problem) return problem;
  // A field people never see: whatever fills it in is not a person, and
  // is told what a person would be.
  if (!form.get("website")) {
    const optional = (name) => form.get(name).trim() || undefined;
    const answer = await api("POST", "/register", {
      username: form.get("username").trim().toLowerCase(),
      // Its keys: the server never sees it (vault.js).
      new_password: await newPassword(form.get("password")),
      email: form.get("email").trim(),
      first_name: form.get("first_name").trim(),
      last_name: form.get("last_name").trim(),
      display_name: optional("display_name"),
      message: optional("message"),
      telemetry: {
        devices: form.get("telemetry_devices") === "on",
        usage: form.get("telemetry_usage") === "on",
        system: form.get("telemetry_system") === "on",
      },
    });
    if (answer.status !== 201) return refusal(answer);
  }
  hide("ask");
  show("sent");
  return null;
});

start().catch(() => show("closed"));
