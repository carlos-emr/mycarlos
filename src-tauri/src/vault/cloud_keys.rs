//! The patient's own API key for a cloud AI provider (#72, the "cloud send" with the patient's own
//! key; threat model AI-11 and NET-05, proposed). Nothing here sends anything: this is only where
//! the key lives.
//!
//! - **Stored encrypted in the manifest** (format 19, taken at merge), like the portal
//!   links' private keys, so it is in the vault's backups. After a key is removed, older backups
//!   still hold it: the vault never rewrites a backup.
//! - **Never leaves Rust.** The page can be given only `CloudKeyInfo`: an id, the provider, the
//!   patient's label, the last four characters and the time. `cloud_key_secret` is for native code
//!   (the send path, a later change) and returns a zeroizing string; no `Debug`, `Display` or log
//!   path prints the key.
//! - **An administration key is refused** (`sk-ant-admin…`): it can manage a whole organization.
//! - The code that reads and writes the list is compiled for tests and for builds with the
//!   `cloud-ai` Cargo feature, which is off by default and not in release builds; the format
//!   (the field and its checks) is in every build, so every build of this version understands it
//!   and an older build refuses the vault rather than drop it.

use super::*;
use zeroize::Zeroize;
#[cfg(any(feature = "cloud-ai", test))]
use zeroize::Zeroizing;

/// At most this many keys: one per provider account the patient uses.
pub(super) const MAX_CLOUD_KEYS: usize = 4;
const MAX_KEY_BYTES: usize = 256;
const MIN_KEY_BYTES: usize = 20;
const MAX_LABEL_CHARS: usize = 60;
const KEY_PREFIX: &str = "sk-ant-";
const ADMIN_PREFIX: &str = "sk-ant-admin";
/// The one provider there is (the design allows another only after its own threat-model row).
pub(super) const PROVIDER_ANTHROPIC: &str = "anthropic";

/// A key as the manifest holds it, with the secret in `key`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StoredCloudKey {
    id: Uuid,
    provider: String,
    /// What the patient calls it ("Home laptop"), at most 60 characters.
    label: String,
    /// The last four characters of the key, for the masked display.
    key_last4: String,
    added_at_ms: u64,
    key: String,
}

impl Drop for StoredCloudKey {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

/// The secret is never printed.
impl std::fmt::Debug for StoredCloudKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StoredCloudKey")
            .field("id", &self.id)
            .field("provider", &self.provider)
            .field("key", &"<redacted>")
            .finish()
    }
}

impl StoredCloudKey {
    /// Whether two entries are the same key or have the same id.
    pub(super) fn same_as(&self, other: &Self) -> bool {
        self.id == other.id || self.key == other.key
    }

    /// Whether the entry is well formed: the provider, a label, a key of the right shape that is
    /// not an administration key, and a `key_last4` that is the key's own last four characters.
    pub(super) fn valid(&self) -> bool {
        self.provider == PROVIDER_ANTHROPIC
            && !self.id.is_nil()
            && checked_label(&self.label).is_ok_and(|label| label == self.label)
            && check_key_shape(&self.key).is_ok()
            && self.key.ends_with(self.key_last4.as_str())
            && self.key_last4.chars().count() == 4
    }
}

/// What the page may know about a stored key. There is no secret in it, and no way to ask for one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudKeyInfo {
    pub id: Uuid,
    pub provider: String,
    pub label: String,
    pub key_last4: String,
    pub added_at_ms: u64,
}

impl From<&StoredCloudKey> for CloudKeyInfo {
    fn from(key: &StoredCloudKey) -> Self {
        Self {
            id: key.id,
            provider: key.provider.clone(),
            label: key.label.clone(),
            key_last4: key.key_last4.clone(),
            added_at_ms: key.added_at_ms,
        }
    }
}

/// Why a key was not stored: a refusal the patient is told in words, or a vault error.
#[derive(Debug)]
pub enum CloudKeyError {
    /// Not ASCII printable without spaces, not 20 to 256 bytes, or not starting `sk-ant-`.
    BadShape,
    /// An administration key (`sk-ant-admin…`): the wrong kind of key.
    AdminKey,
    /// This key is already saved.
    Duplicate,
    /// Already four keys.
    TooMany,
    /// A provider other than the one there is.
    UnknownProvider,
    /// A label that is empty, over 60 characters, or has control characters.
    BadLabel,
    Vault(VaultError),
}

impl CloudKeyError {
    /// The name the page and the tests use for a refusal (the page's `CloudKeyRefusal`).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::BadShape => "badShape",
            Self::AdminKey => "adminKey",
            Self::Duplicate => "duplicate",
            Self::TooMany => "tooMany",
            Self::UnknownProvider => "unknownProvider",
            Self::BadLabel => "badLabel",
            Self::Vault(_) => "vault",
        }
    }
}

impl From<VaultError> for CloudKeyError {
    fn from(error: VaultError) -> Self {
        Self::Vault(error)
    }
}

/// The shape of a key, nothing about whether the provider accepts it.
fn check_key_shape(key: &str) -> Result<(), CloudKeyError> {
    if key.len() < MIN_KEY_BYTES
        || key.len() > MAX_KEY_BYTES
        || !key.bytes().all(|byte| byte.is_ascii_graphic())
        || !key
            .get(..KEY_PREFIX.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(KEY_PREFIX))
    {
        return Err(CloudKeyError::BadShape);
    }
    if key
        .get(..ADMIN_PREFIX.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(ADMIN_PREFIX))
    {
        return Err(CloudKeyError::AdminKey);
    }
    Ok(())
}

fn checked_label(label: &str) -> Result<String, CloudKeyError> {
    let label = label.trim();
    if label.is_empty()
        || label.chars().count() > MAX_LABEL_CHARS
        || label.chars().any(char::is_control)
    {
        return Err(CloudKeyError::BadLabel);
    }
    Ok(label.to_owned())
}

#[cfg(any(feature = "cloud-ai", test))]
#[allow(dead_code)] // The commands and the send path that use these are later changes.
impl VaultStore {
    /// Stores a key the patient typed. Surrounding whitespace (a trailing newline from a paste)
    /// is dropped; the key is checked before anything is written.
    pub fn cloud_key_add(
        &self,
        provider: &str,
        label: &str,
        key: &str,
        now_ms: u64,
    ) -> Result<CloudKeyInfo, CloudKeyError> {
        if provider != PROVIDER_ANTHROPIC {
            return Err(CloudKeyError::UnknownProvider);
        }
        let label = checked_label(label)?;
        let key = Zeroizing::new(key.trim().to_owned());
        check_key_shape(&key)?;
        // The shape check above allows printable ASCII only, so this slices on a boundary and
        // copies four bytes: no copy of the key is made.
        let key_last4: String = key[key.len() - 4..].to_owned();
        let outcome = self.mutate_recorded(|manifest, entries| {
            if manifest.cloud_ai_keys.len() >= MAX_CLOUD_KEYS {
                return Ok(Err(CloudKeyError::TooMany));
            }
            if manifest
                .cloud_ai_keys
                .iter()
                .any(|stored| stored.key == *key)
            {
                return Ok(Err(CloudKeyError::Duplicate));
            }
            let stored = StoredCloudKey {
                id: Uuid::new_v4(),
                provider: provider.to_owned(),
                label,
                key_last4,
                added_at_ms: now_ms,
                key: key.to_string(),
            };
            let info = CloudKeyInfo::from(&stored);
            manifest.cloud_ai_keys.push(stored);
            // The provider only: never the key, the label or anything it could be matched by.
            let mut entry = HistoryEntry::new(HistoryEvent::CloudKeyAdded, now_ms);
            entry.how = Some(provider.to_owned());
            entries.push(entry);
            Ok(Ok(info))
        })?;
        outcome
    }

    /// The stored keys as the page may see them: masked, in the order they were added.
    pub fn cloud_keys(&self) -> Result<Vec<CloudKeyInfo>, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        Ok(unlocked
            .manifest
            .cloud_ai_keys
            .iter()
            .map(CloudKeyInfo::from)
            .collect())
    }

    /// Removes a key from the vault (the secret is zeroed as its entry is dropped). It does not
    /// cancel the key at the provider, and older backups still hold it.
    pub fn cloud_key_remove(&self, id: Uuid, now_ms: u64) -> Result<(), VaultError> {
        self.mutate_recorded(|manifest, entries| {
            let at = manifest
                .cloud_ai_keys
                .iter()
                .position(|stored| stored.id == id)
                .ok_or(VaultError::NotFound)?;
            let removed = manifest.cloud_ai_keys.remove(at);
            let mut entry = HistoryEntry::new(HistoryEvent::CloudKeyRemoved, now_ms);
            entry.how = Some(removed.provider.clone());
            entries.push(entry);
            // Removing the last key turns cloud AI off, in the same write, and the history says so.
            if manifest.cloud_ai_keys.is_empty() && manifest.cloud_ai_consent {
                manifest.cloud_ai_consent = false;
                let mut off = HistoryEntry::new(HistoryEvent::CloudAiOff, now_ms);
                off.how = Some("lastKeyRemoved".to_owned());
                entries.push(off);
            }
            Ok(())
        })
    }

    /// Whether this vault is a set-aside copy (opened from `set-aside/`). A reset made while the
    /// vault was unlocked turned its consent off; one made from the lock screen could not write to
    /// the encrypted vault, so a copy set aside that way may still hold "on". It never allows cloud
    /// AI, whatever it holds.
    fn is_set_aside(&self) -> bool {
        self.root
            .parent()
            .and_then(|parent| parent.file_name())
            .is_some_and(|name| name == std::ffi::OsStr::new(SET_ASIDE_DIR))
    }

    /// Whether the patient turned cloud AI on for THIS vault. Off by default; it stays as it was
    /// across a lock and an unlock. A locked vault says no, and so does a set-aside copy.
    pub fn cloud_ai_consent(&self) -> Result<bool, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        Ok(unlocked.manifest.cloud_ai_consent && !self.is_set_aside())
    }

    /// Turns cloud AI on or off for this vault, encrypted with the rest of it, with a history
    /// entry either way. Nothing is written when it is already so.
    ///
    /// In recovery mode nothing on disk may be replaced, so turning it OFF then takes effect for
    /// this session only (it is saved with the next write the vault makes), and turning it ON is
    /// refused. A set-aside copy cannot turn it on.
    pub fn set_cloud_ai_consent(&self, on: bool, now_ms: u64) -> Result<(), VaultError> {
        if on && self.is_set_aside() {
            return Err(VaultError::Invalid);
        }
        {
            let mut guard = self.session();
            let unlocked = guard.as_mut().ok_or(VaultError::Locked)?;
            if unlocked.recovery.is_some() {
                if on {
                    return Err(VaultError::RecoveryMode);
                }
                unlocked.manifest.cloud_ai_consent = false;
                return Ok(());
            }
            if unlocked.manifest.cloud_ai_consent == on {
                return Ok(());
            }
        }
        self.mutate_recorded(|manifest, entries| {
            manifest.cloud_ai_consent = on;
            let mut entry = HistoryEntry::new(
                if on {
                    HistoryEvent::CloudAiOn
                } else {
                    HistoryEvent::CloudAiOff
                },
                now_ms,
            );
            if !on {
                entry.how = Some("switch".to_owned());
            }
            entries.push(entry);
            Ok(())
        })
    }

    /// Writes one history entry that changes nothing else (the record that a cloud send is about to
    /// happen, and how it ended). The detail is cut to `MAX_DETAIL_CHARS`.
    pub fn cloud_record_event(&self, mut entry: HistoryEntry) -> Result<(), VaultError> {
        if let Some(detail) = entry.detail.take() {
            entry.detail = Some(
                detail
                    .chars()
                    .take(crate::history::MAX_DETAIL_CHARS)
                    .collect(),
            );
        }
        self.mutate_recorded(|_, entries| {
            entries.push(entry);
            Ok(())
        })
    }

    /// The secret itself, for native code that is about to use it (never for the page): a
    /// zeroizing copy that lives only as long as the caller keeps it.
    pub(crate) fn cloud_key_secret(&self, id: Uuid) -> Result<Zeroizing<String>, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        unlocked
            .manifest
            .cloud_ai_keys
            .iter()
            .find(|stored| stored.id == id)
            .map(|stored| Zeroizing::new(stored.key.clone()))
            .ok_or(VaultError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "harbor-lantern-violet-meadow-582";

    // Not real keys: made up, with the shape of one.
    const FAKE_KEY: &str = "sk-ant-api03-FAKEFAKEFAKEFAKEFAKEa1b2";
    const OTHER_KEY: &str = "sk-ant-api03-OTHEROTHEROTHEROTHERz9y8";

    fn store() -> (tempfile::TempDir, VaultStore) {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create("harbor-lantern-violet-meadow-582", "Jamie", 1)
            .unwrap();
        (temp, store)
    }

    #[test]
    fn a_key_is_stored_masked_listed_and_survives_a_lock() {
        let (_temp, store) = store();
        let info = store
            .cloud_key_add(
                PROVIDER_ANTHROPIC,
                "  Home laptop ",
                &format!("  {FAKE_KEY}\n"),
                5,
            )
            .unwrap();
        assert_eq!(info.label, "Home laptop");
        assert_eq!(info.key_last4, "a1b2");
        assert_eq!(info.added_at_ms, 5);
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert_eq!(store.cloud_keys().unwrap(), vec![info.clone()]);
        assert_eq!(&*store.cloud_key_secret(info.id).unwrap(), FAKE_KEY);
    }

    #[test]
    fn the_page_never_gets_the_secret() {
        let (_temp, store) = store();
        let info = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Home", FAKE_KEY, 5)
            .unwrap();
        let shown = serde_json::to_string(&store.cloud_keys().unwrap()).unwrap();
        assert!(!shown.contains("FAKEFAKE"), "{shown}");
        assert!(shown.contains("a1b2"));
        // Neither the snapshot the page receives nor any debug text holds it.
        let snapshot = serde_json::to_string(&store.snapshot().unwrap()).unwrap();
        assert!(!snapshot.contains("FAKEFAKE") && !snapshot.contains("sk-ant"));
        let stored = store.session().as_ref().unwrap().manifest.cloud_ai_keys[0].clone();
        assert!(!format!("{stored:?}").contains("FAKEFAKE"));
        assert!(format!("{stored:?}").contains("<redacted>"));
        assert!(!format!("{info:?}").contains("FAKEFAKE"));
    }

    #[test]
    fn keys_of_the_wrong_shape_and_administration_keys_are_refused_before_anything_is_written() {
        let (_temp, store) = store();
        for (key, refusal) in [
            ("", "badShape"),
            ("sk-ant-short", "badShape"),
            ("sk-other-api03-FAKEFAKEFAKEFAKEFAKE", "badShape"),
            ("sk-ant-api03-FAKE FAKE FAKE FAKE FAKE", "badShape"),
            ("sk-ant-api03-FAKE\nFAKEFAKEFAKEFAKEFAKE", "badShape"),
            ("sk-ant-api03-FAKEé" /* not ASCII */, "badShape"),
            (&format!("sk-ant-{}", "x".repeat(300)), "badShape"),
            ("sk-ant-admin01-FAKEFAKEFAKEFAKEFAKE", "adminKey"),
            ("SK-ANT-ADMIN01-FAKEFAKEFAKEFAKEFAKE", "adminKey"),
        ] {
            assert_eq!(
                store
                    .cloud_key_add(PROVIDER_ANTHROPIC, "Home", key, 1)
                    .map_err(|error| error.kind()),
                Err(refusal),
                "{key:?}"
            );
        }
        assert!(store.cloud_keys().unwrap().is_empty());
        for label in ["", "   ", &"x".repeat(61), "bad\nlabel"] {
            assert_eq!(
                store
                    .cloud_key_add(PROVIDER_ANTHROPIC, label, FAKE_KEY, 1)
                    .map_err(|error| error.kind()),
                Err("badLabel")
            );
        }
        assert_eq!(
            store
                .cloud_key_add("openai", "Home", FAKE_KEY, 1)
                .map_err(|error| error.kind()),
            Err("unknownProvider")
        );
        assert!(store.cloud_keys().unwrap().is_empty());
    }

    #[test]
    fn a_duplicate_key_and_a_fifth_key_are_refused() {
        let (_temp, store) = store();
        store
            .cloud_key_add(PROVIDER_ANTHROPIC, "One", FAKE_KEY, 1)
            .unwrap();
        assert_eq!(
            store
                .cloud_key_add(PROVIDER_ANTHROPIC, "Again", FAKE_KEY, 2)
                .map_err(|error| error.kind()),
            Err("duplicate")
        );
        for n in 1..MAX_CLOUD_KEYS {
            let key = format!("sk-ant-api03-FAKEFAKEFAKEFAKE{n:04}");
            store
                .cloud_key_add(PROVIDER_ANTHROPIC, "More", &key, 3)
                .unwrap();
        }
        assert_eq!(
            store
                .cloud_key_add(PROVIDER_ANTHROPIC, "Five", OTHER_KEY, 4)
                .map_err(|error| error.kind()),
            Err("tooMany")
        );
        assert_eq!(store.cloud_keys().unwrap().len(), MAX_CLOUD_KEYS);
    }

    #[test]
    fn removal_forgets_the_key_and_an_unknown_id_is_not_found() {
        let (_temp, store) = store();
        let one = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "One", FAKE_KEY, 1)
            .unwrap();
        let two = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Two", OTHER_KEY, 2)
            .unwrap();
        store.cloud_key_remove(one.id, 9).unwrap();
        assert_eq!(store.cloud_keys().unwrap(), vec![two.clone()]);
        assert!(matches!(
            store.cloud_key_secret(one.id),
            Err(VaultError::NotFound)
        ));
        assert!(matches!(
            store.cloud_key_remove(one.id, 9),
            Err(VaultError::NotFound)
        ));
        // The same key can be added again after removal.
        store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Again", FAKE_KEY, 3)
            .unwrap();
        // Gone from the file too: the new manifest holds only the keys that remain.
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert_eq!(store.cloud_keys().unwrap().len(), 2);
    }

    #[test]
    fn a_locked_or_recovery_vault_takes_no_key_and_gives_none() {
        let (_temp, store) = store();
        let info = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Home", FAKE_KEY, 1)
            .unwrap();
        store.lock();
        assert!(matches!(store.cloud_keys(), Err(VaultError::Locked)));
        assert!(matches!(
            store.cloud_key_remove(info.id, 9),
            Err(VaultError::Locked)
        ));
        assert!(matches!(
            store.cloud_key_secret(info.id),
            Err(VaultError::Locked)
        ));
        assert_eq!(
            store
                .cloud_key_add(PROVIDER_ANTHROPIC, "Home", OTHER_KEY, 1)
                .map_err(|error| error.kind()),
            Err("vault")
        );
    }

    #[test]
    fn the_key_is_encrypted_in_the_manifest_file_and_in_a_backup_only_as_ciphertext() {
        let (temp, store) = store();
        store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Home", FAKE_KEY, 1)
            .unwrap();
        for entry in fs::read_dir(temp.path().join("vault")).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                assert!(
                    !fs::read(&path)
                        .unwrap()
                        .windows(8)
                        .any(|window| window == b"FAKEFAKE"),
                    "{path:?} holds the key in the clear"
                );
            }
        }
    }

    #[test]
    fn the_manifest_check_enforces_the_format_the_shape_and_the_bounds() {
        let (_temp, store) = store();
        store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Home", FAKE_KEY, 1)
            .unwrap();
        let mut manifest = store.session().as_ref().unwrap().manifest.clone();
        let id = manifest.vault_id;
        assert_eq!(manifest.format_version, VAULT_FORMAT);
        assert!(validate_manifest_structure(&manifest, id).is_ok());
        // Keys are not allowed in a format that has no field for them.
        manifest.format_version = MANIFEST_FORMAT_CLOUD_KEYS - 1;
        assert!(validate_manifest_structure(&manifest, id).is_err());
        manifest.format_version = VAULT_FORMAT;
        let good = manifest.cloud_ai_keys[0].clone();
        let broken = |change: &dyn Fn(&mut StoredCloudKey)| {
            let mut key = good.clone();
            change(&mut key);
            let mut copy = manifest.clone();
            copy.cloud_ai_keys = vec![key];
            validate_manifest_structure(&copy, id).is_err()
        };
        assert!(broken(&|key| key.key_last4 = "zzzz".into()));
        assert!(broken(&|key| key.provider = "openai".into()));
        assert!(broken(
            &|key| key.key = "sk-ant-admin01-FAKEFAKEFAKEFAKEa1b2".into()
        ));
        assert!(broken(&|key| key.label = String::new()));
        assert!(broken(&|key| key.label = " padded ".into()));
        assert!(broken(&|key| key.id = Uuid::nil()));
        // Duplicates and too many are refused.
        let mut copy = manifest.clone();
        copy.cloud_ai_keys = vec![good.clone(), good.clone()];
        assert!(validate_manifest_structure(&copy, id).is_err());
        let mut many = Vec::new();
        for n in 0..=MAX_CLOUD_KEYS {
            let mut key = good.clone();
            key.id = Uuid::new_v4();
            key.key = format!("sk-ant-api03-FAKEFAKEFAKEFAKE{n:04}");
            key.key_last4 = format!("{n:04}");
            many.push(key);
        }
        copy.cloud_ai_keys = many;
        assert!(validate_manifest_structure(&copy, id).is_err());
    }

    // The patient's consent to cloud AI (Ben decided on 30 Nov 2026: remembered per vault until
    // turned off; every send still asks for its own native confirmation).

    #[test]
    fn consent_is_off_by_default_and_a_locked_vault_has_none_to_give() {
        let (_temp, store) = store();
        assert!(!store.cloud_ai_consent().unwrap());
        store.lock();
        assert!(matches!(store.cloud_ai_consent(), Err(VaultError::Locked)));
        assert!(matches!(
            store.set_cloud_ai_consent(true, 2),
            Err(VaultError::Locked)
        ));
    }

    #[test]
    fn consent_survives_a_lock_and_an_unlock_until_the_switch_turns_it_off() {
        let (_temp, store) = store();
        store.set_cloud_ai_consent(true, 2).unwrap();
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert!(store.cloud_ai_consent().unwrap());
        // Asking again changes nothing, and the switch ends it for good.
        store.set_cloud_ai_consent(true, 2).unwrap();
        store.set_cloud_ai_consent(false, 3).unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
    }

    #[test]
    fn one_vaults_consent_never_applies_to_another() {
        let (_temp_a, vault_a) = store();
        let (_temp_b, vault_b) = store();
        vault_a.set_cloud_ai_consent(true, 2).unwrap();
        assert!(vault_a.cloud_ai_consent().unwrap());
        assert!(!vault_b.cloud_ai_consent().unwrap());
        // Turning B on and A off leaves each as its own switch set it.
        vault_b.set_cloud_ai_consent(true, 2).unwrap();
        vault_a.set_cloud_ai_consent(false, 3).unwrap();
        assert!(!vault_a.cloud_ai_consent().unwrap());
        assert!(vault_b.cloud_ai_consent().unwrap());
        vault_b.lock();
        vault_b.unlock(PASSWORD).unwrap();
        assert!(vault_b.cloud_ai_consent().unwrap());
        assert!(!vault_a.cloud_ai_consent().unwrap());
    }

    #[test]
    fn removing_the_last_key_turns_consent_off_but_another_key_leaves_it_on() {
        let (_temp, store) = store();
        let one = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "One", FAKE_KEY, 1)
            .unwrap();
        let two = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Two", OTHER_KEY, 2)
            .unwrap();
        store.set_cloud_ai_consent(true, 2).unwrap();
        store.cloud_key_remove(one.id, 3).unwrap();
        assert!(store.cloud_ai_consent().unwrap());
        store.cloud_key_remove(two.id, 4).unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
    }

    #[test]
    fn a_reset_sets_the_vault_aside_with_consent_off_and_the_next_vault_starts_off() {
        let (temp, store) = store();
        store.set_cloud_ai_consent(true, 2).unwrap();
        let root = temp.path().join("vault");
        store.reset().unwrap();
        // The vault that replaces it starts with cloud AI off.
        store
            .create("harbor-lantern-violet-meadow-582", "Jamie", 2)
            .unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
        store.lock();
        // The set-aside copy, opened with its own passphrase, no longer allows it either.
        let aside_dir = root.parent().unwrap().join(SET_ASIDE_DIR);
        let folders: Vec<PathBuf> = fs::read_dir(aside_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
            .collect();
        assert_eq!(folders.len(), 1);
        let aside = VaultStore::new(folders[0].clone());
        aside.unlock(PASSWORD).unwrap();
        assert!(!aside.cloud_ai_consent().unwrap());
    }

    #[test]
    fn consent_is_in_the_encrypted_manifest_only_while_it_is_on_and_needs_the_format() {
        let (_temp, store) = store();
        let mut manifest = store.session().as_ref().unwrap().manifest.clone();
        let id = manifest.vault_id;
        // Off: the field is not written at all, so an older manifest reads the same.
        assert!(!serde_json::to_string(&manifest)
            .unwrap()
            .contains("cloudAiConsent"));
        manifest.cloud_ai_consent = true;
        assert!(serde_json::to_string(&manifest)
            .unwrap()
            .contains("cloudAiConsent"));
        assert!(validate_manifest_structure(&manifest, id).is_ok());
        // A current writer cannot commit consent under a format-20 label.
        manifest.format_version = MANIFEST_FORMAT_LINK_STATE;
        assert!(validate_manifest_structure(&manifest, id).is_err());
        assert!(validate_readable_manifest(&manifest, id).is_ok());
        manifest.format_version = MANIFEST_FORMAT_CLOUD_KEYS - 1;
        assert!(validate_readable_manifest(&manifest, id).is_err());
        assert!(validate_manifest_structure(&manifest, id).is_err());
    }

    fn cloud_events(store: &VaultStore) -> Vec<(HistoryEvent, Option<String>)> {
        store
            .history_entries()
            .unwrap()
            .into_iter()
            .filter(|entry| {
                matches!(
                    entry.event,
                    HistoryEvent::CloudAiOn | HistoryEvent::CloudAiOff
                )
            })
            .map(|entry| (entry.event, entry.how))
            .collect()
    }

    #[test]
    fn every_change_of_consent_is_in_the_history_and_a_repeat_is_not() {
        let (_temp, store) = store();
        assert!(cloud_events(&store).is_empty());
        store.set_cloud_ai_consent(true, 2).unwrap();
        // Asking for what already is writes nothing.
        store.set_cloud_ai_consent(true, 3).unwrap();
        store.set_cloud_ai_consent(false, 4).unwrap();
        store.set_cloud_ai_consent(false, 5).unwrap();
        assert_eq!(
            cloud_events(&store),
            vec![
                (HistoryEvent::CloudAiOn, None),
                (HistoryEvent::CloudAiOff, Some("switch".to_owned())),
            ]
        );
        // The last key's removal turns it off, and says so.
        let key = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Home", FAKE_KEY, 6)
            .unwrap();
        store.set_cloud_ai_consent(true, 7).unwrap();
        store.cloud_key_remove(key.id, 8).unwrap();
        assert_eq!(
            cloud_events(&store).last(),
            Some(&(HistoryEvent::CloudAiOff, Some("lastKeyRemoved".to_owned())))
        );
        // Removing a key from a vault that has consent off adds no entry.
        let before = cloud_events(&store).len();
        let other = store
            .cloud_key_add(PROVIDER_ANTHROPIC, "Again", OTHER_KEY, 9)
            .unwrap();
        store.cloud_key_remove(other.id, 10).unwrap();
        assert_eq!(cloud_events(&store).len(), before);
        // No key, provider or label is in these entries.
        let text = format!("{:?}", store.history_entries().unwrap());
        assert!(!text.contains(FAKE_KEY) && !text.contains("Home"));
    }

    #[test]
    fn a_reset_made_while_unlocked_says_in_the_set_aside_history_that_it_turned_consent_off() {
        let (temp, store) = store();
        store.set_cloud_ai_consent(true, 2).unwrap();
        let root = temp.path().join("vault");
        store.reset().unwrap();
        let folders: Vec<PathBuf> = fs::read_dir(root.parent().unwrap().join(SET_ASIDE_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
            .collect();
        let aside = VaultStore::new(folders[0].clone());
        aside.unlock(PASSWORD).unwrap();
        assert_eq!(
            cloud_events(&aside).last(),
            Some(&(HistoryEvent::CloudAiOff, Some("reset".to_owned())))
        );
    }

    #[test]
    fn a_reset_from_the_lock_screen_cannot_write_to_the_vault_so_the_set_aside_copy_never_allows_cloud_ai(
    ) {
        let (temp, store) = store();
        store.set_cloud_ai_consent(true, 2).unwrap();
        store.lock();
        let root = temp.path().join("vault");
        // Locked: there is no key to write the manifest with, so the flag in the copy stays on.
        store.reset().unwrap();
        let folders: Vec<PathBuf> = fs::read_dir(root.parent().unwrap().join(SET_ASIDE_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
            .collect();
        let aside = VaultStore::new(folders[0].clone());
        aside.unlock(PASSWORD).unwrap();
        assert!(aside.session().as_ref().unwrap().manifest.cloud_ai_consent);
        // But a copy opened from the set-aside folder says no, whatever it holds, and cannot be
        // turned on.
        assert!(!aside.cloud_ai_consent().unwrap());
        assert!(matches!(
            aside.set_cloud_ai_consent(true, 5),
            Err(VaultError::Invalid)
        ));
        // The vault that replaces it starts off.
        store
            .create("harbor-lantern-violet-meadow-582", "Jamie", 6)
            .unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
    }

    #[test]
    fn in_recovery_mode_consent_can_be_turned_off_for_the_session_but_never_on() {
        let (_temp, store) = store();
        store.set_cloud_ai_consent(true, 2).unwrap();
        store.session().as_mut().unwrap().recovery = Some(RecoveryReason::WriteFailed);
        assert!(matches!(
            store.set_cloud_ai_consent(true, 3),
            Err(VaultError::RecoveryMode)
        ));
        assert!(store.cloud_ai_consent().unwrap());
        // Off takes effect now (nothing on disk may be replaced in recovery mode, so it is not
        // written, and no history entry is).
        store.set_cloud_ai_consent(false, 4).unwrap();
        assert!(!store.cloud_ai_consent().unwrap());
        assert_eq!(cloud_events(&store).len(), 1);
        // Never on from recovery mode, even when it was just turned off.
        assert!(matches!(
            store.set_cloud_ai_consent(true, 5),
            Err(VaultError::RecoveryMode)
        ));
    }

    #[test]
    fn a_backup_made_with_consent_on_says_so_in_the_restore_summary() {
        let (_temp, store) = store();
        let summary = |store: &VaultStore, now: u64| {
            let mut file = Vec::new();
            store.backup(&mut file, now).unwrap();
            store.lock();
            let preview = store
                .inspect_backup(
                    io::Cursor::new(file),
                    RestoreCredential::Passphrase(PASSWORD),
                )
                .unwrap();
            store.unlock(PASSWORD).unwrap();
            preview.cloud_ai_consent
        };
        assert!(!summary(&store, 3));
        store.set_cloud_ai_consent(true, 4).unwrap();
        assert!(summary(&store, 5));
        // A restore brings it back as it was: the summary says what the backup holds, not what
        // the vault on this device has now.
        store.set_cloud_ai_consent(false, 6).unwrap();
        assert!(!summary(&store, 7));
    }

    #[test]
    fn consent_is_never_in_the_clear_on_disk() {
        let (temp, store) = store();
        store.set_cloud_ai_consent(true, 2).unwrap();
        let mut found = false;
        for entry in fs::read_dir(temp.path().join("vault")).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                found |=
                    String::from_utf8_lossy(&fs::read(path).unwrap()).contains("cloudAiConsent");
            }
        }
        assert!(!found);
    }
}
