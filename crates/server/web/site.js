// What the pages share: talking to the server, showing and hiding.
"use strict";

// The page's language, and where this site's addresses start in it (`/de`,
// or nothing when the language was the browser's own choice): the server
// wrote both on the page.
const LANG = document.documentElement.lang || "en";
const BASE = document.documentElement.dataset.base || "";
// For dates and numbers.
const LOCALE = LANG === "en" ? "en-GB" : LANG;

// A text in the page's language (texts-<lang>.js), with its values:
// `{name}` in the text is `values.name`. A text about a number has two
// forms, chosen from `values.n`: none or one is singular in French, one
// only in English and German.
function t(key, values) {
  let text = (window.RUSTINE_TEXTS || {})[key];
  if (text === undefined) return key;
  if (typeof text === "object") {
    const n = values ? values.n : 0;
    text = (LANG === "fr" ? n < 2 : n === 1) ? text.one : text.other;
  }
  return text.replace(/\{(\w+)\}/g, (whole, name) =>
    values && name in values ? String(values[name]) : whole);
}

// Calls the server. Resolves with { status, body } whatever the status; the
// session, when there is one, travels in a cookie scripts cannot read.
async function call(method, url, body) {
  // The language the server should answer and write in: the page's.
  const options = { method, credentials: "same-origin", headers: { "Accept-Language": LANG } };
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
const api = async (method, path, body) => {
  const answer = await call(method, "/api/v1" + path, body);
  // Who is logged in, as a page learns it: the way around the site follows.
  if (method === "GET" && path === "/me") navMember(answer.status === 200);
  return answer;
};
const directory = (method, path, body) => call(method, "/directory/v1" + path, body);

// An element holding text: what people typed is never read as HTML.
function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

// The account's and the administrators' pages: a menu of their sections
// (`nav.sections`, a link to each `.pane`), one of them shown: the one the
// address names (`#feedback`, as a mail's link does), else the first. A
// pane hidden (what this server does not do) has no link. Returns what
// chooses again, once panes came or went.
function sections(menu) {
  const links = [...menu.querySelectorAll("a")];
  const pane = (link) => document.getElementById(link.hash.slice(1));
  const choose = () => {
    for (const link of links) link.hidden = pane(link).hidden;
    const open = links.filter((link) => !link.hidden);
    const current = open.find((link) => link.hash === location.hash) || open[0];
    for (const link of links) {
      pane(link).classList.toggle("current", link === current);
      if (link === current) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    }
    // Where the menu slides (a phone), the open one in its middle.
    if (current && menu.scrollWidth > menu.clientWidth) {
      const [strip, one] = [menu.getBoundingClientRect(), current.getBoundingClientRect()];
      menu.scrollLeft += one.left + one.width / 2 - (strip.left + strip.width / 2);
    }
  };
  for (const link of links) {
    link.addEventListener("click", (event) => {
      event.preventDefault();
      if (link.hash !== location.hash) history.pushState(null, "", link.hash);
      choose();
    });
  }
  window.addEventListener("popstate", choose);
  choose();
  return choose;
}

// Such a page, as wide as its menu and sections want once they show, or
// as narrow as the form to log in.
function opened(open) {
  document.querySelector("main.console").classList.toggle("open", open);
}

// A line of a list (`.rows`): what it is, then what can be done to it.
function lined(item) {
  const what = element("div", "what");
  what.append(...[...item.children].filter((child) => !child.classList.contains("actions")));
  item.prepend(what);
  return item;
}

// The administrators' page, in the way around the site of whoever may use
// it: once they log in here, no longer once they log out.
function navAdmin(admin) {
  const link = document.getElementById("nav-admin");
  if (link) link.hidden = !admin;
}

// A member logged in finds their profile in the way around the site, and
// no longer how to ask for an account: as the server rendered it, then as
// they log in or out here.
function navMember(member) {
  const profile = document.getElementById("nav-profile");
  const register = document.getElementById("nav-register");
  if (profile) profile.hidden = !member;
  if (register) register.hidden = member;
}

// The way around the site says which page this is.
for (const link of document.querySelectorAll("nav.top a:not(.brand)")) {
  if (link.pathname === location.pathname) link.setAttribute("aria-current", "page");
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
  linkedToken = match[1];
  return match[1];
}

// The token of the link that led here, once out of the address bar: it
// goes along when the reader changes language, until it has served.
let linkedToken = null;

function forgetToken() {
  linkedToken = null;
}

for (const link of document.querySelectorAll(".languages a")) {
  link.addEventListener("click", () => {
    if (linkedToken) link.hash = "token=" + linkedToken;
  });
}

// What the server's refusals mean, for the forms.

function refusal(answer) {
  const code = answer.body && answer.body.code;
  const key = "refusal." + code;
  return code && (window.RUSTINE_TEXTS || {})[key] !== undefined ? t(key) : t("refusal.other");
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
        error.textContent = t("no_answer");
        error.hidden = false;
      }
    }
    button.disabled = false;
  });
}

// Security keys and passkeys, where the browser takes WebAuthn's JSON as
// the server writes it.
function canUseKeys() {
  return Boolean(window.PublicKeyCredential
    && PublicKeyCredential.parseCreationOptionsFromJSON
    && PublicKeyCredential.parseRequestOptionsFromJSON);
}

// A key makes a credential for this site, as the server's `options` ask.
async function keyCreate(options) {
  const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(options.publicKey);
  return (await navigator.credentials.create({ publicKey })).toJSON();
}

// A key signs what the server's `options` ask.
async function keySign(options) {
  const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(options.publicKey);
  return (await navigator.credentials.get({ publicKey })).toJSON();
}

// Logging in on this site, as its pages do: the password; then, for an
// account with a second factor, a code of it in `codeForm` (an app's, or a
// recovery code), or its security key, unless this browser is trusted.
// `done` runs once logged in. A sign-in too old, or tried too often,
// starts again from the password.
function loginForms(loginForm, codeForm, done) {
  let challenge = null;
  const useKey = codeForm.querySelector(".use-key");
  const codeError = codeForm.querySelector(".error");
  // Back to the password, saying why.
  const again = () => {
    codeForm.reset();
    codeForm.hidden = true;
    challenge = null;
    loginForm.hidden = false;
    const error = loginForm.querySelector(".error");
    error.textContent = t("login.again");
    error.hidden = false;
  };
  const signedIn = async () => {
    codeForm.reset();
    codeForm.hidden = true;
    challenge = null;
    await done();
  };
  if (useKey) {
    useKey.addEventListener("click", async () => {
      codeError.hidden = true;
      useKey.disabled = true;
      try {
        let answer = await api("POST", "/web/login/passkey/start", { challenge });
        if (answer.status === 200) {
          const credential = await keySign(answer.body);
          const remember = codeForm.querySelector("input[name=remember]").checked;
          answer = await api("POST", "/web/login/passkey", { challenge, credential, remember });
        }
        if (answer.status === 200) await signedIn();
        else if (answer.body && answer.body.code === "invalid_token") again();
        else {
          codeError.textContent = refusal(answer);
          codeError.hidden = false;
        }
      } catch {
        codeError.textContent = t("key.failed");
        codeError.hidden = false;
      }
      useKey.disabled = false;
    });
  }
  onSubmit(loginForm, async (form) => {
    const username = form.get("username").trim().toLowerCase();
    // Its proof, for an account that takes one (vault.js).
    const secret = await secretOf(username, form.get("password"));
    const answer = await api("POST", "/web/login", { username, ...secret });
    if (answer.status !== 200) return refusal(answer);
    loginForm.reset();
    if (answer.body.step === "second_factor") {
      challenge = answer.body.challenge;
      loginForm.hidden = true;
      codeForm.hidden = false;
      if (useKey) useKey.hidden = !(answer.body.methods.includes("passkey") && canUseKeys());
      codeForm.querySelector("input[name=code]").focus();
      return null;
    }
    await done();
    return null;
  });
  onSubmit(codeForm, async (form) => {
    const answer = await api("POST", "/web/login/code", {
      challenge,
      code: form.get("code").trim(),
      remember: form.get("remember") === "on",
    });
    if (answer.status === 200) await signedIn();
    else if (answer.body && answer.body.code === "invalid_token") again();
    else return refusal(answer);
    return null;
  });
}

// A poster or a picture clicked (`a.poster`, `a.view`, a link to its large
// picture) opens large over the page, the page darkened behind it, where
// the page has its lightbox; a click, the cross or Escape closes it. Where
// scripts do not run, the link opens the picture.
{
  const lightbox = document.getElementById("lightbox");
  if (lightbox) {
    let large = null;
    for (const link of document.querySelectorAll("a.poster, a.view")) {
      link.addEventListener("click", (event) => {
        event.preventDefault();
        const small = link.querySelector("img");
        // Its own, sized as the picture it shows (a poster's twice its own).
        if (large) large.remove();
        const twice = link.classList.contains("poster") ? 2 : 1;
        large = new Image(
          Number(small.getAttribute("width")) * twice,
          Number(small.getAttribute("height")) * twice,
        );
        // A screen of the game: as large as the window lets it be.
      large.className = link.classList.contains("view") ? "screen" : "";
        lightbox.prepend(large);
        // The small picture until the large one has come.
        large.src = small.currentSrc || small.src;
        large.src = link.href;
        large.alt = small.alt;
        lightbox.setAttribute("aria-label", small.alt);
        lightbox.showModal();
      });
    }
    lightbox.addEventListener("click", () => lightbox.close());
  }
}
