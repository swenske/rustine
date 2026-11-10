// What the pages share: talking to the server, showing and hiding.
"use strict";

// Calls the server. Resolves with { status, body } whatever the status; the
// session, when there is one, travels in a cookie scripts cannot read.
async function call(method, url, body) {
  const options = { method, credentials: "same-origin", headers: {} };
  if (body !== undefined) {
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(body);
  }
  const response = await fetch(url, options);
  let answer = null;
  try {
    answer = await response.json();
  } catch {
    // No body (204), or not JSON.
  }
  return { status: response.status, body: answer };
}

// The accounts' API, and the directory of instances a server may keep.
const api = (method, path, body) => call(method, "/api/v1" + path, body);
const directory = (method, path, body) => call(method, "/directory/v1" + path, body);

// An element holding text: what people typed is never read as HTML.
function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function show(...ids) {
  for (const id of ids) document.getElementById(id).hidden = false;
}

function hide(...ids) {
  for (const id of ids) document.getElementById(id).hidden = true;
}

// The token of a link received by mail: in the fragment, which browsers
// never send to a server. Taken out of the address bar once read.
function linkToken() {
  const match = /^#token=([A-Za-z0-9_-]+)$/.exec(location.hash);
  if (!match) return null;
  history.replaceState(null, "", location.pathname);
  return match[1];
}

// What the server's refusals mean, for the forms.
const REFUSALS = {
  wrong_credentials: "Nom d'utilisateur ou mot de passe incorrect.",
  invalid_password: "Le mot de passe doit faire au moins 10 caractères.",
  invalid_email: "Cette adresse e-mail n'a pas l'air valable.",
  invalid_username: "Nom d'utilisateur : 3 à 32 caractères, minuscules, chiffres, « . », « _ » et « - ».",
  username_taken: "Ce nom d'utilisateur est déjà pris.",
  invalid_token: "Ce lien a déjà servi ou a expiré.",
  rate_limited: "Trop d'essais. Réessaie plus tard.",
  email_unverified: "L'adresse e-mail de ce compte n'est pas encore confirmée.",
  pending_approval: "Ce compte attend la validation d'un administrateur.",
  rejected: "Ce compte n'a pas été accepté.",
  disabled: "Ce compte est désactivé.",
  registration_closed: "Ce serveur ne prend pas de nouveaux comptes.",
  forbidden: "Tu n'as pas le droit de faire ça.",
  last_admin: "Le serveur doit garder un administrateur.",
  wrong_state: "Cela a changé entre-temps : recharge la page.",
  invalid_url: "L'adresse doit ressembler à https://rustine.example.org, sans rien après.",
  handle_taken: "Ce nom court ou cette adresse est déjà dans l'annuaire.",
  not_logged_in: "Connecte-toi d'abord.",
};

function refusal(answer) {
  const code = answer.body && answer.body.code;
  return REFUSALS[code] || "Le serveur a refusé. Réessaie dans un instant.";
}

// Runs a form's action once per click, with its button disabled meanwhile
// and what went wrong shown in the form's ".error" line.
function onSubmit(form, action) {
  const error = form.querySelector(".error");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const button = form.querySelector("button[type=submit]");
    button.disabled = true;
    if (error) error.hidden = true;
    try {
      const problem = await action(new FormData(form));
      if (problem && error) {
        error.textContent = problem;
        error.hidden = false;
      }
    } catch {
      if (error) {
        error.textContent = "Le serveur ne répond pas. Réessaie dans un instant.";
        error.hidden = false;
      }
    }
    button.disabled = false;
  });
}
