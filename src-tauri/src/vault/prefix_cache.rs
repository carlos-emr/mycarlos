//! The AI helper's saved summary prefix, sealed under the vault (design v2 §4, addendum v3
//! C8; THREAT_MODEL AI-04, AI-06, AI-07). The prefix holds no document words (only the chat
//! template, the system text and the summary request's fixed words, made before the helper read
//! any request), but it is still a parsed input to llama.cpp, so it is encrypted and
//! authenticated under keys derived from the vault's master key and is usable only while the
//! vault is unlocked:
//! - the content key (`mycarlos/ai-prefix-cache/v1`) seals the file with XChaCha20-Poly1305;
//! - the name key (`mycarlos/ai-prefix-name/v1`) names it with an HMAC of the app's fields, so
//!   the language and the build do not show in the folder.
//!
//! Three narrow calls, each under the session lock: they fail when the vault is locked, never
//! hand out a key, and zeroize the derived keys before they return. A password change keeps the
//! master key, so a cache stays valid; a new or reset vault cannot open it, and the caller then
//! deletes it.
//!
//! File: `MAGIC | FORMAT | 24-byte nonce | ciphertext and tag` of
//! `u32 header length | header (the app's fields) | the helper's message`. The authenticated
//! data binds the file's name and the app's fields, so a file renamed or copied under another
//! key does not open. Nothing is parsed before the tag checks out.

use super::*;

/// The file's first bytes and its format.
pub(crate) const MAGIC: &[u8; 4] = b"MPC1";
pub(crate) const FORMAT: u8 = 1;
const NONCE_BYTES: usize = 24;
const TAG_BYTES: usize = 16;
/// The largest header the app writes (its fields are short).
const MAX_HEADER_BYTES: usize = 4096;

/// What the app knows about a saved prefix before any helper runs: these name the file and are
/// checked when it is opened (design v2 §3 A, addendum v3 N3). The helper checks its own half
/// (`model_helper::saved_prefix::Key`) inside the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrefixCacheFields {
    /// The model file's SHA-256, lower-case hex.
    pub(crate) model_sha256: String,
    /// The chat format word (`builtin`, `gemma4`).
    pub(crate) chat_format: String,
    /// Always `summary` (C13: the explanation's prefix is not saved).
    pub(crate) tool: String,
    /// The reader's locale.
    pub(crate) lang: String,
    /// The summary's sentence cap the prefix was read for.
    pub(crate) max_sentences: u32,
    /// The SHA-256 of the running executable (addendum N3): any rebuild misses the cache.
    pub(crate) executable_sha256: [u8; 32],
    /// The helper's `--threads`.
    pub(crate) threads: u32,
    /// The context the helper asks llama.cpp for: window, batch, micro-batch.
    pub(crate) context: [u32; 3],
}

impl PrefixCacheFields {
    /// The fields in one fixed, unambiguous layout: each text length-prefixed.
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"mycarlos-ai-prefix-fields-v1");
        for text in [
            &self.model_sha256,
            &self.chat_format,
            &self.tool,
            &self.lang,
        ] {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        out.extend_from_slice(&self.max_sentences.to_le_bytes());
        out.extend_from_slice(&self.executable_sha256);
        out.extend_from_slice(&self.threads.to_le_bytes());
        for value in self.context {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// The first 16 hex digits of the model's hash: the name's plain half, so that removing a
    /// model can delete its caches without the vault (`<model16>-*.mpc`).
    pub(crate) fn model_prefix(&self) -> Option<&str> {
        let hash = self.model_sha256.as_str();
        (hash.len() == 64
            && hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
        .then(|| &hash[..16])
    }
}

/// The two keys, derived from the master key for this call only.
struct PrefixCacheKeys {
    content: SecretKey,
    name: SecretKey,
}

fn prefix_cache_keys(vault_id: Uuid, master_key: &[u8; 32]) -> Result<PrefixCacheKeys, VaultError> {
    let hkdf = Hkdf::<Sha256>::new(Some(vault_id.as_bytes()), master_key);
    let mut keys = PrefixCacheKeys {
        content: Zeroizing::new([0_u8; 32]),
        name: Zeroizing::new([0_u8; 32]),
    };
    hkdf.expand(b"mycarlos/ai-prefix-cache/v1", keys.content.as_mut())
        .map_err(|_| VaultError::Storage)?;
    hkdf.expand(b"mycarlos/ai-prefix-name/v1", keys.name.as_mut())
        .map_err(|_| VaultError::Storage)?;
    Ok(keys)
}

/// `<model16>-<64 hex of the HMAC of the fields>.mpc`.
fn file_name(name_key: &[u8; 32], fields: &PrefixCacheFields) -> Result<String, VaultError> {
    let model = fields.model_prefix().ok_or(VaultError::Invalid)?;
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(name_key.as_ref()).map_err(|_| VaultError::Storage)?;
    mac.update(&fields.encode());
    let tag = mac.finalize().into_bytes();
    let hex: String = tag.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{model}-{hex}.mpc"))
}

fn aad(name: &str, fields: &PrefixCacheFields) -> Vec<u8> {
    let mut aad = b"mycarlos-ai-prefix-v1:".to_vec();
    aad.extend_from_slice(MAGIC);
    aad.push(FORMAT);
    aad.extend_from_slice(&(name.len() as u32).to_le_bytes());
    aad.extend_from_slice(name.as_bytes());
    aad.extend_from_slice(&fields.encode());
    aad
}

/// Whether `name` is a cache file's name (or, with `part`, its temporary file's).
pub(crate) fn is_cache_file_name(name: &str, part: bool) -> bool {
    let hex = |text: &str, len: usize| {
        text.len() == len
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    let Some((model, rest)) = name.split_once('-') else {
        return false;
    };
    if !hex(model, 16) {
        return false;
    }
    if part {
        // `<model16>-<64>.mpc.<16>.part`
        let Some(rest) = rest.strip_suffix(".part") else {
            return false;
        };
        let Some((tag, random)) = rest.split_once(".mpc.") else {
            return false;
        };
        hex(tag, 64) && hex(random, 16)
    } else {
        rest.strip_suffix(".mpc").is_some_and(|tag| hex(tag, 64))
    }
}

impl VaultStore {
    /// The cache file's name for `fields`. Fails when the vault is locked.
    pub(crate) fn prefix_cache_name(
        &self,
        fields: &PrefixCacheFields,
    ) -> Result<String, VaultError> {
        let session = self.session();
        let unlocked = session.as_ref().ok_or(VaultError::Locked)?;
        let keys = prefix_cache_keys(unlocked.manifest.vault_id, &unlocked.master_key)?;
        file_name(&keys.name, fields)
    }

    /// The sealed file for the helper's `message` under `fields`. Fails when the vault is locked:
    /// a lock between the helper's message and this call drops the save.
    pub(crate) fn prefix_cache_seal(
        &self,
        fields: &PrefixCacheFields,
        message: &[u8],
    ) -> Result<Vec<u8>, VaultError> {
        let header = fields.encode();
        if header.len() > MAX_HEADER_BYTES {
            return Err(VaultError::Invalid);
        }
        let session = self.session();
        let unlocked = session.as_ref().ok_or(VaultError::Locked)?;
        let keys = prefix_cache_keys(unlocked.manifest.vault_id, &unlocked.master_key)?;
        let name = file_name(&keys.name, fields)?;
        let mut plaintext = Zeroizing::new(Vec::with_capacity(4 + header.len() + message.len()));
        plaintext.extend_from_slice(&(header.len() as u32).to_le_bytes());
        plaintext.extend_from_slice(&header);
        plaintext.extend_from_slice(message);
        let mut nonce = [0_u8; NONCE_BYTES];
        OsRng.fill_bytes(&mut nonce);
        let ciphertext = XChaCha20Poly1305::new((&*keys.content).into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &plaintext,
                    aad: &aad(&name, fields),
                },
            )
            .map_err(|_| VaultError::Storage)?;
        let mut file = Vec::with_capacity(MAGIC.len() + 1 + NONCE_BYTES + ciphertext.len());
        file.extend_from_slice(MAGIC);
        file.push(FORMAT);
        file.extend_from_slice(&nonce);
        file.extend_from_slice(&ciphertext);
        Ok(file)
    }

    /// The helper's message from a sealed `file`, if it opens under this vault for `fields`:
    /// the tag is checked (constant time) before anything inside is read, then the header must
    /// be `fields` exactly. `Corrupt` for anything that does not open: the caller deletes it.
    pub(crate) fn prefix_cache_open(
        &self,
        fields: &PrefixCacheFields,
        file: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        let rest = file
            .strip_prefix(MAGIC.as_slice())
            .ok_or(VaultError::Corrupt)?;
        let (&format, rest) = rest.split_first().ok_or(VaultError::Corrupt)?;
        if format != FORMAT || rest.len() < NONCE_BYTES + TAG_BYTES + 4 {
            return Err(VaultError::Corrupt);
        }
        let (nonce, ciphertext) = rest.split_at(NONCE_BYTES);
        let session = self.session();
        let unlocked = session.as_ref().ok_or(VaultError::Locked)?;
        let keys = prefix_cache_keys(unlocked.manifest.vault_id, &unlocked.master_key)?;
        let name = file_name(&keys.name, fields)?;
        let plaintext = Zeroizing::new(
            XChaCha20Poly1305::new((&*keys.content).into())
                .decrypt(
                    XNonce::from_slice(nonce),
                    Payload {
                        msg: ciphertext,
                        aad: &aad(&name, fields),
                    },
                )
                .map_err(|_| VaultError::Corrupt)?,
        );
        drop(keys);
        drop(session);
        let (length, rest) = plaintext
            .split_first_chunk::<4>()
            .ok_or(VaultError::Corrupt)?;
        let length = u32::from_le_bytes(*length) as usize;
        if length > MAX_HEADER_BYTES || rest.len() < length || rest[..length] != fields.encode()[..]
        {
            return Err(VaultError::Corrupt);
        }
        Ok(Zeroizing::new(rest[length..].to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn fields() -> PrefixCacheFields {
        PrefixCacheFields {
            model_sha256: "13c16f426047e2de38cd075bdade4a7bcbc8c774384876f677740cda65f8a983"
                .to_owned(),
            chat_format: "builtin".to_owned(),
            tool: "summary".to_owned(),
            lang: "en".to_owned(),
            max_sentences: 10,
            executable_sha256: [9; 32],
            threads: 3,
            context: [8192, 512, 512],
        }
    }

    #[test]
    fn cache_file_names_match_only_the_two_patterns() {
        let tag = "a".repeat(64);
        assert!(is_cache_file_name(
            &format!("13c16f426047e2de-{tag}.mpc"),
            false
        ));
        assert!(!is_cache_file_name(
            &format!("13c16f426047e2de-{tag}.mpc"),
            true
        ));
        assert!(is_cache_file_name(
            &format!("13c16f426047e2de-{tag}.mpc.0123456789abcdef.part"),
            true
        ));
        for bad in [
            format!("13C16F426047E2DE-{tag}.mpc"),
            format!("13c16f426047e2d-{tag}.mpc"),
            format!("13c16f426047e2de-{}.mpc", "a".repeat(63)),
            format!("13c16f426047e2de-{tag}.mpc.tmp"),
            format!("../13c16f426047e2de-{tag}.mpc"),
            format!("13c16f426047e2de-{tag}"),
            String::new(),
        ] {
            assert!(!is_cache_file_name(&bad, false), "{bad}");
            assert!(!is_cache_file_name(&bad, true), "{bad}");
        }
    }

    #[test]
    fn each_field_changes_the_encoding_and_the_model_prefix_is_its_hash_start() {
        let base = fields();
        assert_eq!(base.model_prefix(), Some("13c16f426047e2de"));
        let changes: [fn(&mut PrefixCacheFields); 8] = [
            |f| f.model_sha256.replace_range(63.., "4"),
            |f| f.chat_format = "gemma4".to_owned(),
            |f| f.tool = "explain".to_owned(),
            |f| f.lang = "fr".to_owned(),
            |f| f.max_sentences = 6,
            |f| f.executable_sha256[0] ^= 1,
            |f| f.threads = 2,
            |f| f.context[0] = 4096,
        ];
        for change in changes {
            let mut other = base.clone();
            change(&mut other);
            assert_ne!(other.encode(), base.encode());
        }
        let mut upper = base.clone();
        upper.model_sha256 = upper.model_sha256.to_uppercase();
        assert_eq!(upper.model_prefix(), None);
    }

    const PASSWORD: &str = "river-azimuth-cobalt-sparrow-934";

    fn unlocked() -> (tempfile::TempDir, VaultStore) {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Person", 1).unwrap();
        (temp, store)
    }

    const MESSAGE: &[u8] = b"FAKE helper message: key, tokens, state";

    #[test]
    fn a_sealed_prefix_opens_under_the_same_vault_and_fields_only() {
        let (_temp, store) = unlocked();
        let fields = fields();
        let file = store.prefix_cache_seal(&fields, MESSAGE).unwrap();
        assert!(file.starts_with(MAGIC));
        // Nothing of the message or the fields shows in the file.
        assert!(!file.windows(4).any(|w| w == b"FAKE"));
        assert!(!file.windows(7).any(|w| w == b"builtin"));
        assert_eq!(
            &store.prefix_cache_open(&fields, &file).unwrap()[..],
            MESSAGE
        );
        // Any other field: another name and other authenticated data, so it does not open.
        let mut other = fields.clone();
        other.threads = 2;
        assert!(matches!(
            store.prefix_cache_open(&other, &file),
            Err(VaultError::Corrupt)
        ));
        // Two seals of the same message differ (a fresh nonce each).
        assert_ne!(store.prefix_cache_seal(&fields, MESSAGE).unwrap(), file);
    }

    #[test]
    fn a_changed_truncated_or_padded_file_does_not_open() {
        let (_temp, store) = unlocked();
        let fields = fields();
        let file = store.prefix_cache_seal(&fields, MESSAGE).unwrap();
        for at in [
            0,
            MAGIC.len(),
            MAGIC.len() + 1,
            MAGIC.len() + 1 + NONCE_BYTES,
            file.len() - 1,
        ] {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(store.prefix_cache_open(&fields, &changed).is_err(), "{at}");
        }
        for len in [0, 3, MAGIC.len() + 1 + NONCE_BYTES, file.len() - 1] {
            assert!(
                store.prefix_cache_open(&fields, &file[..len]).is_err(),
                "{len}"
            );
        }
        let mut longer = file.clone();
        longer.push(0);
        assert!(store.prefix_cache_open(&fields, &longer).is_err());
    }

    #[test]
    fn another_vault_cannot_name_or_open_it_and_a_locked_vault_refuses() {
        let (_one, store) = unlocked();
        let (_two, other) = unlocked();
        let fields = fields();
        let file = store.prefix_cache_seal(&fields, MESSAGE).unwrap();
        assert_ne!(
            store.prefix_cache_name(&fields).unwrap(),
            other.prefix_cache_name(&fields).unwrap()
        );
        assert!(matches!(
            other.prefix_cache_open(&fields, &file),
            Err(VaultError::Corrupt)
        ));
        store.lock();
        assert!(matches!(
            store.prefix_cache_name(&fields),
            Err(VaultError::Locked)
        ));
        assert!(matches!(
            store.prefix_cache_seal(&fields, MESSAGE),
            Err(VaultError::Locked)
        ));
        assert!(matches!(
            store.prefix_cache_open(&fields, &file),
            Err(VaultError::Locked)
        ));
    }

    #[test]
    fn a_password_change_keeps_the_cache_valid() {
        let (_temp, store) = unlocked();
        let fields = fields();
        let name = store.prefix_cache_name(&fields).unwrap();
        let file = store.prefix_cache_seal(&fields, MESSAGE).unwrap();
        store
            .change_passphrase(PASSWORD, "harbor-quartz-meadow-falcon-517")
            .unwrap();
        assert_eq!(store.prefix_cache_name(&fields).unwrap(), name);
        assert_eq!(
            &store.prefix_cache_open(&fields, &file).unwrap()[..],
            MESSAGE
        );
    }

    #[test]
    fn a_name_key_tells_fields_apart_and_hides_them() {
        let key = [7_u8; 32];
        let base = fields();
        let name = file_name(&key, &base).unwrap();
        assert!(is_cache_file_name(&name, false));
        assert!(!name.contains("builtin") && !name.contains("summary"));
        let mut other = base.clone();
        other.lang = "fr".to_owned();
        assert_ne!(file_name(&key, &other).unwrap(), name);
        assert_ne!(file_name(&[8_u8; 32], &base).unwrap(), name);
    }
}
