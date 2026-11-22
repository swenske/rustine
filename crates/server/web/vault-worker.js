// The vault (vault.wasm, crates/vault-wasm) at work beside the page, so
// that stretching a password, a second or so, does not hold the page
// still: vault.js asks, this answers.
"use strict";

let vault = null;

async function loaded() {
  if (!vault) {
    const { instance } = await WebAssembly.instantiateStreaming(fetch("/vault.wasm"), {});
    vault = instance.exports;
  }
  return vault;
}

// Room in the module's memory, with `bytes` written in it.
function lend(v, bytes) {
  const at = v.reserve(bytes.length);
  new Uint8Array(v.memory.buffer, at, bytes.length).set(bytes);
  return at;
}

// The proof of `password` with `salt` (bytes) and `costs`.
function proof(v, password, salt, costs) {
  const text = new TextEncoder().encode(password);
  const [p, s, out] = [lend(v, text), lend(v, salt), lend(v, new Uint8Array(43))];
  try {
    const done = v.proof(p, text.length, s, salt.length, costs.memory_kib, costs.iterations, costs.parallelism, out);
    if (done !== 0) throw new Error("vault: " + done);
    // Read only now: the memory may have grown, and moved.
    return new TextDecoder().decode(new Uint8Array(v.memory.buffer, out, 43).slice());
  } finally {
    // Given back wiped, the password with it.
    v.release(p, text.length);
    v.release(s, salt.length);
    v.release(out, 43);
  }
}

// A new password for an account whose vault's key the old one wraps: both
// proofs, and the key wrapped by the new one (with `nonce`); null when the
// old password does not open it.
function rekey(v, ask) {
  const encode = (text) => new TextEncoder().encode(text);
  const [old, next, account] = [encode(ask.old), encode(ask.next), encode(ask.account)];
  const outLen = 86 + ask.wrapped.length;
  const lent = [
    [lend(v, old), old.length], [lend(v, ask.oldSalt), ask.oldSalt.length],
    [lend(v, next), next.length], [lend(v, ask.newSalt), ask.newSalt.length],
    [lend(v, account), account.length], [lend(v, ask.wrapped), ask.wrapped.length],
    [lend(v, ask.nonce), ask.nonce.length], [lend(v, new Uint8Array(outLen)), outLen],
  ];
  const at = (k) => lent[k][0];
  try {
    const done = v.rekey(at(0), old.length, at(1), at(2), next.length, at(3), ask.oldSalt.length,
      at(4), account.length, at(5), ask.wrapped.length, at(6),
      ask.costs.memory_kib, ask.costs.iterations, ask.costs.parallelism, at(7));
    if (done === -3) return null;
    if (done !== 0) throw new Error("vault: " + done);
    const out = new Uint8Array(v.memory.buffer, at(7), outLen).slice();
    const text = new TextDecoder();
    return { oldProof: text.decode(out.slice(0, 43)), newProof: text.decode(out.slice(43, 86)), wrapped: out.slice(86) };
  } finally {
    for (const [where, len] of lent) v.release(where, len);
  }
}

self.onmessage = async (event) => {
  const { id, op, password, salt, costs } = event.data;
  try {
    const v = await loaded();
    if (op === "rekey") self.postMessage({ id, rekeyed: rekey(v, event.data) });
    else self.postMessage({ id, proof: proof(v, password, salt, costs) });
  } catch (error) {
    self.postMessage({ id, error: String(error) });
  }
};
