//! The vault's password keys (`rustine_vault::password`) for the website's
//! pages, which derive them in the browser so that the server never sees a
//! password: built for `wasm32-unknown-unknown` by
//! `scripts/make-vault-wasm.sh` into `crates/server/web/vault.wasm`, which
//! `vault.js` loads. The same code as the game's, so the same keys.
//!
//! The page asks the module for room in its memory (`reserve`), writes
//! there what it gives, calls a function with where it is, reads what it
//! wrote, and gives the room back (`release`). Functions answer 0, or a
//! negative number saying what went wrong. Nothing here draws at random:
//! salts and nonces come from the page (`crypto.getRandomValues`).
//!
//! These pointers are the only `unsafe` code allowed here, in the few
//! functions below that take them.

use rustine_vault::NONCE_LEN;
use rustine_vault::password::{Dek, KdfParams, MasterKey};

/// Bytes of a proof, as written (base64url).
pub const PROOF_LEN: usize = 43;

/// What went wrong, as the functions answer it.
const BAD_TEXT: i32 = -1;
const BAD_PARAMS: i32 = -2;
const NOT_OPENED: i32 = -3;

/// `len` bytes of the module's memory for the page to write into, until
/// it gives them back.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    let mut room = vec![0u8; len.max(1)];
    let at = room.as_mut_ptr();
    std::mem::forget(room);
    at
}

/// Gives back what `reserve` lent, wiped.
///
/// # Safety
///
/// `at` and `len` are what `reserve` gave and was asked, once.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn release(at: *mut u8, len: usize) {
    if at.is_null() {
        return;
    }
    // SAFETY: `reserve` made this vector of this length, and leaked it.
    let mut room = unsafe { Vec::from_raw_parts(at, len.max(1), len.max(1)) };
    room.fill(0);
}

/// What the page wrote at `at`.
///
/// # Safety
///
/// `at` is room `reserve` lent, of `len` bytes at least.
#[allow(unsafe_code)]
unsafe fn read<'a>(at: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: as the caller says.
    unsafe { std::slice::from_raw_parts(at, len) }
}

/// Writes `bytes` at `at`.
///
/// # Safety
///
/// `at` is room `reserve` lent, of `bytes.len()` bytes at least.
#[allow(unsafe_code)]
unsafe fn write(at: *mut u8, bytes: &[u8]) {
    // SAFETY: as the caller says.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len()) }
}

fn params(memory_kib: u32, iterations: u32, parallelism: u32) -> KdfParams {
    KdfParams {
        version: 1,
        memory_kib,
        iterations,
        parallelism,
    }
}

/// The proof of a password, as the game makes it: the password (UTF-8)
/// and the account's salt in, the proof's 43 characters written at
/// `out`.
///
/// # Safety
///
/// Every pointer is room `reserve` lent, as long as said (`out`: 43
/// bytes).
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn proof(
    password: *const u8,
    password_len: usize,
    salt: *const u8,
    salt_len: usize,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    out: *mut u8,
) -> i32 {
    // SAFETY: as the caller says, for each of them.
    let (password, salt) = unsafe { (read(password, password_len), read(salt, salt_len)) };
    let Ok(password) = std::str::from_utf8(password) else {
        return BAD_TEXT;
    };
    match MasterKey::derive(password, salt, params(memory_kib, iterations, parallelism)) {
        Ok(master) => {
            // SAFETY: `out` holds 43 bytes, as the caller says.
            unsafe { write(out, master.auth_proof().as_bytes()) };
            0
        }
        Err(_) => BAD_PARAMS,
    }
}

/// A new password for an account whose data key the old one wraps: the
/// old proof, the new proof, and the data key wrapped anew (with `nonce`,
/// 24 bytes), written one after the other at `out` (43, 43, and as long
/// as `wrapped`). Nothing is sealed again but the data key.
///
/// # Safety
///
/// Every pointer is room `reserve` lent, as long as said (the salts
/// `salt_len`, `nonce` 24 bytes, `out` 86 bytes more than `wrapped`).
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn rekey(
    old: *const u8,
    old_len: usize,
    old_salt: *const u8,
    new: *const u8,
    new_len: usize,
    new_salt: *const u8,
    salt_len: usize,
    account: *const u8,
    account_len: usize,
    wrapped: *const u8,
    wrapped_len: usize,
    nonce: *const u8,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    out: *mut u8,
) -> i32 {
    // SAFETY: as the caller says, for each of them.
    let (old, new, account, old_salt, new_salt, wrapped, nonce) = unsafe {
        (
            read(old, old_len),
            read(new, new_len),
            read(account, account_len),
            read(old_salt, salt_len),
            read(new_salt, salt_len),
            read(wrapped, wrapped_len),
            read(nonce, NONCE_LEN),
        )
    };
    let (Ok(old), Ok(new), Ok(account)) = (
        std::str::from_utf8(old),
        std::str::from_utf8(new),
        std::str::from_utf8(account),
    ) else {
        return BAD_TEXT;
    };
    let params = params(memory_kib, iterations, parallelism);
    let (Ok(before), Ok(after)) = (
        MasterKey::derive(old, old_salt, params),
        MasterKey::derive(new, new_salt, params),
    ) else {
        return BAD_PARAMS;
    };
    let Ok(dek) = Dek::unwrap(&before.kek(), account, wrapped) else {
        return NOT_OPENED;
    };
    let Ok(nonce) = <[u8; NONCE_LEN]>::try_from(nonce) else {
        return BAD_PARAMS;
    };
    let rewrapped = dek.wrap(&after.kek(), account, nonce);
    let mut answer = Vec::with_capacity(2 * PROOF_LEN + rewrapped.len());
    answer.extend_from_slice(before.auth_proof().as_bytes());
    answer.extend_from_slice(after.auth_proof().as_bytes());
    answer.extend_from_slice(&rewrapped);
    // SAFETY: `out` holds as many bytes, as the caller says.
    unsafe { write(out, &answer) };
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(unsafe_code)]
    fn the_pages_proof_is_the_games() {
        let password = "correct horse battery";
        let salt = [7u8; 16];
        let mut out = [0u8; PROOF_LEN];
        // SAFETY: each pointer is that of a buffer as long as said.
        let done = unsafe {
            proof(
                password.as_ptr(),
                password.len(),
                salt.as_ptr(),
                salt.len(),
                64,
                1,
                1,
                out.as_mut_ptr(),
            )
        };
        assert_eq!(done, 0);
        assert_eq!(&out, b"8EgRY-dKvChXGDEUMD_HgvwBTLnPz71RhBEQSjsI9XE");
        // A salt that is none: refused.
        let short = [7u8; 15];
        // SAFETY: as above.
        let refused = unsafe {
            proof(
                password.as_ptr(),
                password.len(),
                short.as_ptr(),
                short.len(),
                64,
                1,
                1,
                out.as_mut_ptr(),
            )
        };
        assert_eq!(refused, BAD_PARAMS);
    }

    #[test]
    #[allow(unsafe_code)]
    fn a_new_password_wraps_the_same_data_key() {
        let light = params(64, 1, 1);
        let (old_salt, new_salt) = ([1u8; 16], [2u8; 16]);
        let old = MasterKey::derive("old password", &old_salt, light).unwrap();
        let dek = Dek::from_bytes([9u8; 32]);
        let wrapped = dek.wrap(&old.kek(), "lea", [3u8; NONCE_LEN]);
        let nonce = [4u8; NONCE_LEN];
        let mut out = vec![0u8; 2 * PROOF_LEN + wrapped.len()];
        let call = |old_password: &str, out: &mut Vec<u8>| {
            // SAFETY: each pointer is that of a buffer as long as said.
            unsafe {
                rekey(
                    old_password.as_ptr(),
                    old_password.len(),
                    old_salt.as_ptr(),
                    "new password".as_ptr(),
                    "new password".len(),
                    new_salt.as_ptr(),
                    16,
                    "lea".as_ptr(),
                    3,
                    wrapped.as_ptr(),
                    wrapped.len(),
                    nonce.as_ptr(),
                    64,
                    1,
                    1,
                    out.as_mut_ptr(),
                )
            }
        };
        assert_eq!(call("old password", &mut out), 0);
        assert_eq!(&out[..PROOF_LEN], old.auth_proof().as_bytes());
        let new = MasterKey::derive("new password", &new_salt, light).unwrap();
        assert_eq!(&out[PROOF_LEN..2 * PROOF_LEN], new.auth_proof().as_bytes());
        let reopened = Dek::unwrap(&new.kek(), "lea", &out[2 * PROOF_LEN..]).unwrap();
        assert_eq!(reopened.key().expose(), dek.key().expose());
        // The wrong old password opens nothing.
        assert_eq!(call("not the old one", &mut out), NOT_OPENED);
    }

    #[test]
    #[allow(unsafe_code)]
    fn room_is_lent_and_given_back() {
        let at = reserve(64);
        assert!(!at.is_null());
        // SAFETY: what `reserve` gave, as long.
        unsafe { release(at, 64) };
    }
}
