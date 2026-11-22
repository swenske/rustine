//! `web/vault.wasm`, which the website's pages derive password keys with
//! (`crates/vault-wasm`, built by `scripts/make-vault-wasm.sh`), checked
//! against the game's own: the same password gives the same keys, so a
//! wasm left behind a change of `crates/vault` fails here.

#[cfg(test)]
mod tests {
    use rustine_vault::NONCE_LEN;
    use rustine_vault::password::{Dek, KdfParams, MasterKey};
    use wasmi::{Engine, Instance, Linker, Memory, Module, Store};

    const WASM: &[u8] = include_bytes!("../web/vault.wasm");
    const PROOF_LEN: usize = 43;
    const LIGHT: KdfParams = KdfParams {
        version: 1,
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    /// The module, as a page has it.
    struct Page {
        store: Store<()>,
        instance: Instance,
        memory: Memory,
    }

    impl Page {
        fn new() -> Self {
            let engine = Engine::default();
            let module = Module::new(&engine, WASM).unwrap();
            let mut store = Store::new(&engine, ());
            let instance = Linker::<()>::new(&engine)
                .instantiate_and_start(&mut store, &module)
                .unwrap();
            let memory = instance.get_memory(&store, "memory").unwrap();
            Self {
                store,
                instance,
                memory,
            }
        }

        /// Room for `bytes`, written there.
        fn lend(&mut self, bytes: &[u8]) -> u32 {
            let reserve = self
                .instance
                .get_typed_func::<u32, u32>(&self.store, "reserve")
                .unwrap();
            let at = reserve.call(&mut self.store, bytes.len() as u32).unwrap();
            let start = at as usize;
            self.memory.data_mut(&mut self.store)[start..start + bytes.len()]
                .copy_from_slice(bytes);
            at
        }

        fn read(&mut self, at: u32, len: usize) -> Vec<u8> {
            let start = at as usize;
            self.memory.data_mut(&mut self.store)[start..start + len].to_vec()
        }

        fn proof(&mut self, password: &str, salt: &[u8], params: KdfParams) -> Result<String, i32> {
            let (pw, s, out) = (
                self.lend(password.as_bytes()),
                self.lend(salt),
                self.lend(&[0; PROOF_LEN]),
            );
            let proof = self
                .instance
                .get_typed_func::<(u32, u32, u32, u32, u32, u32, u32, u32), i32>(
                    &self.store,
                    "proof",
                )
                .unwrap();
            let done = proof
                .call(
                    &mut self.store,
                    (
                        pw,
                        password.len() as u32,
                        s,
                        salt.len() as u32,
                        params.memory_kib,
                        params.iterations,
                        params.parallelism,
                        out,
                    ),
                )
                .unwrap();
            if done != 0 {
                return Err(done);
            }
            Ok(String::from_utf8(self.read(out, PROOF_LEN)).unwrap())
        }
    }

    #[test]
    fn the_pages_keys_are_the_games() {
        let mut page = Page::new();
        let salt = [7u8; 16];
        let proof = page.proof("correct horse battery", &salt, LIGHT).unwrap();
        assert_eq!(proof, "8EgRY-dKvChXGDEUMD_HgvwBTLnPz71RhBEQSjsI9XE");
        for (password, salt) in [
            ("caf\u{e9} au lait", [1u8; 16]),
            ("cafe\u{301} au lait", [1u8; 16]),
            ("ô ü ß 🚲", [9u8; 16]),
        ] {
            let game = MasterKey::derive(password, &salt, LIGHT)
                .unwrap()
                .auth_proof();
            assert_eq!(
                page.proof(password, &salt, LIGHT).unwrap(),
                game,
                "{password}"
            );
        }
        assert!(page.proof("x", &[1u8; 15], LIGHT).is_err());
    }

    #[test]
    fn a_page_wraps_the_data_key_anew_as_the_game_would_open_it() {
        let mut page = Page::new();
        let (old_salt, new_salt) = ([1u8; 16], [2u8; 16]);
        let old = MasterKey::derive("old password", &old_salt, LIGHT).unwrap();
        let dek = Dek::from_bytes([9u8; 32]);
        let wrapped = dek.wrap(&old.kek(), "lea", [3u8; NONCE_LEN]);
        let args = [
            page.lend(b"old password"),
            page.lend(&old_salt),
            page.lend(b"new password"),
            page.lend(&new_salt),
            page.lend(b"lea"),
            page.lend(&wrapped),
            page.lend(&[4u8; NONCE_LEN]),
            page.lend(&vec![0u8; 2 * PROOF_LEN + wrapped.len()]),
        ];
        type Args = (
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
        );
        let rekey = page
            .instance
            .get_typed_func::<Args, i32>(&page.store, "rekey")
            .unwrap();
        let done = rekey
            .call(
                &mut page.store,
                (
                    args[0],
                    12,
                    args[1],
                    args[2],
                    12,
                    args[3],
                    16,
                    args[4],
                    3,
                    args[5],
                    wrapped.len() as u32,
                    args[6],
                    LIGHT.memory_kib,
                    LIGHT.iterations,
                    LIGHT.parallelism,
                    args[7],
                ),
            )
            .unwrap();
        assert_eq!(done, 0);
        let out = page.read(args[7], 2 * PROOF_LEN + wrapped.len());
        let new = MasterKey::derive("new password", &new_salt, LIGHT).unwrap();
        assert_eq!(&out[..PROOF_LEN], old.auth_proof().as_bytes());
        assert_eq!(&out[PROOF_LEN..2 * PROOF_LEN], new.auth_proof().as_bytes());
        let reopened = Dek::unwrap(&new.kek(), "lea", &out[2 * PROOF_LEN..]).unwrap();
        assert_eq!(reopened.key().expose(), dek.key().expose());
    }
}
