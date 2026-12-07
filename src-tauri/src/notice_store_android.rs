//! The Android home of the notice wrap key: the `WrapKeyStore` of `notice_key.rs` (the 32 bytes that
//! seal `notice-keys.v1`), kept by the Kotlin plugin in the Android Keystore (`NoticeWrapKey.kt`: a
//! non-exportable AES-GCM key that asks for no fingerprint or PIN, because the periodic "is anything
//! waiting?" check must run with the vault locked and the screen off). See
//! `android-trust/NOTICES-DESIGN.md` for the whole design and where it goes next.
//!
//! This file is the Rust half: what to ask the plugin and how to read the answer, written against a
//! small `KeystoreBridge` so the reading is tested on any computer. On Android the bridge is the
//! plugin itself (`tauri_plugin_android_trust::keystore_call`); nowhere else is there one, and
//! `NoKeyringStore` stays the store.
//!
//! Failure is closed, as everywhere in the notice keys: a Keystore that cannot be used right now
//! (the phone before its first unlock after a boot) is `NoKeyring` (nothing is made or polled this
//! time); a key kept but unreadable is `Damaged` (read as no keys); a call that did not complete is
//! `Io`. There is no plain-file fallback.
#![cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde_json::{json, Value};
use zeroize::{Zeroize, Zeroizing};

use crate::notice_key::{NoticeKeyError, WrapKeyStore};

/// One command of the Kotlin plugin: its name and what it was given, its reply (a JSON object with a
/// `state`), or `Err` when the call did not complete at all.
pub(crate) trait KeystoreBridge: Send + Sync {
    fn call(&self, command: &str, payload: Value) -> Result<Value, ()>;
}

/// The plugin's three commands.
const GET: &str = "noticeWrapKeyGet";
const PUT: &str = "noticeWrapKeyPut";
const DELETE: &str = "noticeWrapKeyDelete";

pub(crate) struct KeystoreStore<B: KeystoreBridge>(pub(crate) B);

fn state(reply: &Value) -> Option<&str> {
    reply.get("state")?.as_str()
}

impl<B: KeystoreBridge> WrapKeyStore for KeystoreStore<B> {
    fn get(&self) -> Result<Option<Zeroizing<[u8; 32]>>, NoticeKeyError> {
        let reply = self
            .0
            .call(GET, json!({}))
            .map_err(|()| NoticeKeyError::Io)?;
        match state(&reply) {
            Some("none") => Ok(None),
            Some("key") => {
                // Exactly 32 bytes in standard base64, or it is not the key we kept.
                let text = Zeroizing::new(
                    reply
                        .get("key")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                );
                let bytes = Zeroizing::new(
                    B64.decode(text.as_bytes())
                        .map_err(|_| NoticeKeyError::Damaged)?,
                );
                let key =
                    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| NoticeKeyError::Damaged)?;
                Ok(Some(Zeroizing::new(key)))
            }
            Some("damaged") => Err(NoticeKeyError::Damaged),
            Some("unavailable") => Err(NoticeKeyError::NoKeyring),
            _ => Err(NoticeKeyError::Io),
        }
    }

    fn put(&self, key: &[u8; 32]) -> Result<(), NoticeKeyError> {
        let mut encoded = B64.encode(key);
        // The copy inside the JSON value cannot be wiped; the Kotlin side wipes its own.
        let reply = self.0.call(PUT, json!({ "key": encoded }));
        encoded.zeroize();
        match state(&reply.map_err(|()| NoticeKeyError::Io)?) {
            Some("ok") => Ok(()),
            _ => Err(NoticeKeyError::Io),
        }
    }

    fn delete(&self) -> Result<(), NoticeKeyError> {
        let reply = self
            .0
            .call(DELETE, json!({}))
            .map_err(|()| NoticeKeyError::Io)?;
        match state(&reply) {
            Some("ok") => Ok(()),
            _ => Err(NoticeKeyError::Io),
        }
    }
}

/// The plugin itself, on Android.
#[cfg(target_os = "android")]
pub(crate) struct PluginBridge;

#[cfg(target_os = "android")]
impl KeystoreBridge for PluginBridge {
    fn call(&self, command: &str, payload: Value) -> Result<Value, ()> {
        tauri_plugin_android_trust::keystore_call(command, payload).map_err(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A Keystore that behaves as the Kotlin object does: nothing, a key, damaged, unavailable.
    struct Fake {
        kept: Mutex<Option<[u8; 32]>>,
        mode: Mutex<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new(mode: &'static str) -> Self {
            Fake {
                kept: Mutex::new(None),
                mode: Mutex::new(mode),
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl KeystoreBridge for Fake {
        fn call(&self, command: &str, payload: Value) -> Result<Value, ()> {
            self.calls.lock().unwrap().push(command.to_owned());
            match *self.mode.lock().unwrap() {
                "no-plugin" => Err(()),
                "damaged" if command == GET => Ok(json!({"state": "damaged"})),
                "unavailable" => Ok(json!({"state": "unavailable"})),
                "failed" => Ok(json!({"state": "failed"})),
                "garbage" => Ok(json!({"state": 7})),
                _ => match command {
                    GET => Ok(match *self.kept.lock().unwrap() {
                        None => json!({"state": "none"}),
                        Some(key) => json!({"state": "key", "key": B64.encode(key)}),
                    }),
                    PUT => {
                        let bytes = B64
                            .decode(payload["key"].as_str().unwrap_or_default())
                            .unwrap();
                        *self.kept.lock().unwrap() = <[u8; 32]>::try_from(bytes.as_slice()).ok();
                        Ok(json!({"state": "ok"}))
                    }
                    DELETE => {
                        *self.kept.lock().unwrap() = None;
                        Ok(json!({"state": "ok"}))
                    }
                    _ => Err(()),
                },
            }
        }
    }

    #[test]
    fn a_key_put_is_read_back_and_a_delete_takes_it_away() {
        let store = KeystoreStore(Fake::new("works"));
        assert_eq!(None, store.get().unwrap().map(|k| *k));
        store.put(&[7u8; 32]).unwrap();
        assert_eq!(Some([7u8; 32]), store.get().unwrap().map(|k| *k));
        store.put(&[9u8; 32]).unwrap();
        assert_eq!(Some([9u8; 32]), store.get().unwrap().map(|k| *k));
        store.delete().unwrap();
        assert_eq!(None, store.get().unwrap().map(|k| *k));
        // Nothing kept is fine to delete.
        store.delete().unwrap();
    }

    #[test]
    fn only_the_three_commands_are_ever_called_and_the_key_only_travels_in_put() {
        let fake = Fake::new("works");
        let store = KeystoreStore(fake);
        store.put(&[1u8; 32]).unwrap();
        store.get().unwrap();
        store.delete().unwrap();
        assert_eq!(
            vec![PUT, GET, DELETE],
            *store.0.calls.lock().unwrap(),
            "the order and the names of the plugin's commands"
        );
    }

    #[test]
    fn a_keystore_that_cannot_be_used_now_is_no_keyring_and_a_broken_key_is_damaged() {
        let store = KeystoreStore(Fake::new("unavailable"));
        assert_eq!(Err(NoticeKeyError::NoKeyring), store.get().map(|_| ()));
        let store = KeystoreStore(Fake::new("damaged"));
        assert_eq!(Err(NoticeKeyError::Damaged), store.get().map(|_| ()));
    }

    #[test]
    fn a_call_that_did_not_complete_or_an_answer_that_is_not_understood_is_an_io_failure() {
        for mode in ["no-plugin", "failed", "garbage"] {
            let store = KeystoreStore(Fake::new(mode));
            assert_eq!(Err(NoticeKeyError::Io), store.put(&[1u8; 32]), "{mode}");
            assert_eq!(Err(NoticeKeyError::Io), store.delete(), "{mode}");
            if mode != "failed" {
                assert_eq!(Err(NoticeKeyError::Io), store.get().map(|_| ()), "{mode}");
            }
        }
    }

    #[test]
    fn a_key_that_is_not_exactly_32_bytes_of_base64_is_damaged_never_padded_or_cut() {
        struct Odd(Value);
        impl KeystoreBridge for Odd {
            fn call(&self, _: &str, _: Value) -> Result<Value, ()> {
                Ok(self.0.clone())
            }
        }
        for reply in [
            json!({"state": "key"}),
            json!({"state": "key", "key": ""}),
            json!({"state": "key", "key": "not base64!"}),
            json!({"state": "key", "key": B64.encode([1u8; 31])}),
            json!({"state": "key", "key": B64.encode([1u8; 33])}),
            json!({"state": "key", "key": 5}),
        ] {
            let store = KeystoreStore(Odd(reply.clone()));
            assert_eq!(
                Err(NoticeKeyError::Damaged),
                store.get().map(|_| ()),
                "{reply}"
            );
        }
    }
}
