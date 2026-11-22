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

self.onmessage = async (event) => {
  const { id, password, salt, costs } = event.data;
  try {
    self.postMessage({ id, proof: proof(await loaded(), password, salt, costs) });
  } catch (error) {
    self.postMessage({ id, error: String(error) });
  }
};
