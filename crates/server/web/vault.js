// Passwords the server never sees (rustine_net::proof): a page stretches
// the password with the account's salt, as the game does and with the same
// code (vault.wasm), and sends what proves it. An account made before
// still takes its password until the game gives it its keys at a sign-in.
//
// The limit of it: these scripts are this server's. Whoever runs it could
// serve others that keep the password; the game, signed, cannot be
// changed that way (docs/security.md).
"use strict";

// What accounts are made with: Argon2id, 64 MiB, 3 passes.
const COSTS = { version: 1, memory_kib: 65536, iterations: 3, parallelism: 1 };
const PASSWORD_MIN_CHARS = 10;
const PASSWORD_MAX_CHARS = 256;

let vaultWorker = null;
let vaultAsked = 0;
const vaultWaiting = new Map();

function base64url(bytes) {
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromBase64url(text) {
  const plain = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(plain, (c) => c.charCodeAt(0));
}

// The proof of `password` with `salt` (bytes) and `costs`, from the worker.
function stretched(password, salt, costs) {
  if (!vaultWorker) {
    vaultWorker = new Worker("/vault-worker.js");
    vaultWorker.onmessage = (event) => {
      const { id, proof, rekeyed, error } = event.data;
      const waiting = vaultWaiting.get(id);
      vaultWaiting.delete(id);
      if (error) waiting.reject(new Error(error));
      else waiting.resolve(proof !== undefined ? proof : rekeyed);
    };
  }
  const id = ++vaultAsked;
  return new Promise((resolve, reject) => {
    vaultWaiting.set(id, { resolve, reject });
    vaultWorker.postMessage(typeof password === "object" ? { id, ...password } : { id, password, salt, costs });
  });
}

// What is wrong with a new password, if anything: the server cannot see
// it to say so.
function passwordProblem(password) {
  const chars = Array.from(password).length;
  return chars < PASSWORD_MIN_CHARS || chars > PASSWORD_MAX_CHARS ? t("refusal.invalid_password") : null;
}

// What to send for `password` of `username`: `{ proof }` for an account
// that takes proofs, `{ password }` for one made before. `field` names the
// password's field where it is not `password` (`current`).
async function secretOf(username, password, field) {
  const answer = await api("POST", "/sign-in/kdf", { username: username.trim().toLowerCase() });
  if (answer.status !== 200) throw new Error("kdf: " + answer.status);
  const kdf = answer.body;
  if (kdf.legacy) return { [field || "password"]: password };
  const proof = await stretched(password, fromBase64url(kdf.salt), kdf);
  return { [field ? field + "_proof" : "proof"]: proof };
}

// A new password as its keys: a salt drawn here, and its proof.
async function newPassword(password) {
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const proof = await stretched(password, salt, COSTS);
  return { ...COSTS, salt: base64url(salt), proof };
}

// What changes `username`'s password from `current` to `next`: the
// current one (its proof), the new one as its keys, and the key of the
// account's vault wrapped by it, for an account that has an open vault
// (rustine_net::vault), else the vault would wait for its recovery key.
async function passwordChange(username, current, next) {
  const name = username.trim().toLowerCase();
  const [kdf, vault] = await Promise.all([
    api("POST", "/sign-in/kdf", { username: name }),
    api("GET", "/me/vault"),
  ]);
  if (kdf.status !== 200) throw new Error("kdf: " + kdf.status);
  if (!kdf.body.legacy && vault.status === 200 && !vault.body.locked) {
    // The new password is stretched as the current one was.
    const { version, memory_kib, iterations, parallelism } = kdf.body;
    const costs = { version, memory_kib, iterations, parallelism };
    const newSalt = crypto.getRandomValues(new Uint8Array(16));
    const rekeyed = await stretched({
      op: "rekey", old: current, oldSalt: fromBase64url(kdf.body.salt), next, newSalt, account: name,
      wrapped: fromBase64url(vault.body.by_password), nonce: crypto.getRandomValues(new Uint8Array(24)),
      costs,
    });
    // The current password opens the vault: both proofs, and its key.
    if (rekeyed) {
      return {
        current_proof: rekeyed.oldProof,
        new_password: { ...costs, salt: base64url(newSalt), proof: rekeyed.newProof },
        by_password: base64url(rekeyed.wrapped),
      };
    }
  }
  return { ...(await secretOf(name, current, "current")), new_password: await newPassword(next) };
}
