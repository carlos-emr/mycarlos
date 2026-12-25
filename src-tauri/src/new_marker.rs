//! Device-local state for the New marker on documents received from clinics. The sidecar sits
//! beside `vault-home`; the vault manifest and portable backup format are unchanged.
//!
//! Fresh state pins the current authenticated history head and treats all present records as seen.
//! A readable v1 time cutoff and its opened IDs keep their existing decisions on migration.
//! A later DeliveryFiled entry determines order independently of its wall-clock timestamp.
//!
//! Clear one record by opening it. Clear the visible list by advancing the history boundary and
//! retaining any still-unseen hidden or Shared records. Passive checkpoints preserve all unseen
//! IDs and wait when the bounded lists cannot represent them. Unverifiable history makes the
//! marker unavailable and leaves the last authenticated sidecar untouched.
//!
//! The sidecar is sealed with a key derived from the vault's master key and padded to a fixed
//! size. Restore carries the verified backup's history boundary in the sealed name of its
//! required empty staging directory. The restored vault uses that same boundary while the
//! sidecar is unavailable. Neither the device-local sidecar nor the directory is backed up.

use atomicwrites::{AllowOverwrite, AtomicFile};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use hkdf::Hkdf;
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest as _, Sha256};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zeroize::Zeroizing;

pub(crate) mod order;

/// The most opened documents the file remembers.
pub(crate) const MAX_OPENED: usize = 1000;

const MAGIC: &[u8; 8] = b"MCSEENS1";
const AAD: &[u8] = b"mycarlos-new-seen-v1";
const NONCE: usize = 24;
const TAG: usize = 16;
const RESTORE_LABEL: &[u8] = b"mycarlos/new-seen-restore/v1";
pub(crate) const RESTORE_DIR_PREFIX: &str = ".restore-new-v1-";
pub(crate) const APPLIED_DIR_PREFIX: &str = ".applied-new-v1-";
pub(crate) const RESTORE_ORDER_DIR_PREFIX: &str = ".restore-new-v2-";
pub(crate) const APPLIED_ORDER_DIR_PREFIX: &str = ".applied-new-v2-";
const LOCATION_BYTES: usize = 16;
/// The plaintext's fixed size: the time (8), the count (2), the ids (16 each).
const PLAIN: usize = 8 + 2 + 16 * MAX_OPENED;
/// The file's fixed size, whatever it holds.
#[cfg(test)]
pub(crate) const FILE_BYTES: usize = MAGIC.len() + NONCE + PLAIN + TAG;

/// The file's name for one vault, beside `vault-home`.
pub(crate) fn file_name(vault_id: Uuid) -> String {
    format!("new-seen-{}.v1", vault_id.simple())
}

/// The key the file is sealed with: one per vault and per master key, never the master key
/// itself, and no other part of the vault uses it.
pub(crate) fn derive_key(vault_id: Uuid, master_key: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    derive_labeled_key(vault_id, master_key, b"mycarlos/new-seen/v1")
}

fn derive_labeled_key(vault_id: Uuid, master_key: &[u8; 32], label: &[u8]) -> Zeroizing<[u8; 32]> {
    let hkdf = Hkdf::<Sha256>::new(Some(vault_id.as_bytes()), master_key);
    let mut key = Zeroizing::new([0_u8; 32]);
    // 32 bytes is far below the most HKDF-SHA256 can give.
    let _ = hkdf.expand(label, key.as_mut());
    key
}

fn location_digest(root: &Path) -> io::Result<[u8; LOCATION_BYTES]> {
    let home = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let name = root.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let canonical = fs::canonicalize(home)?.join(name);
    let digest = Sha256::digest(canonical.as_os_str().as_encoded_bytes());
    let mut location = [0; LOCATION_BYTES];
    location.copy_from_slice(&digest[..LOCATION_BYTES]);
    Ok(location)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RestorePhase {
    Pending,
    Applied,
}

impl RestorePhase {
    fn prefix(self, ordered: bool) -> &'static str {
        match (self, ordered) {
            (Self::Pending, false) => RESTORE_DIR_PREFIX,
            (Self::Applied, false) => APPLIED_DIR_PREFIX,
            (Self::Pending, true) => RESTORE_ORDER_DIR_PREFIX,
            (Self::Applied, true) => APPLIED_ORDER_DIR_PREFIX,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RestoreBoundary {
    Legacy(u64),
    History(order::Fence),
}

pub(crate) fn restore_directory_name(
    phase: RestorePhase,
    root: &Path,
    vault_id: Uuid,
    master_key: &[u8; 32],
    boundary: RestoreBoundary,
) -> io::Result<String> {
    let mut plain = match boundary {
        RestoreBoundary::Legacy(cutoff) => cutoff.to_le_bytes().to_vec(),
        RestoreBoundary::History(fence) => {
            let mut bytes = vec![0; 40];
            fence.write(&mut bytes);
            bytes
        }
    };
    plain.extend_from_slice(&location_digest(root)?);
    let key = derive_labeled_key(vault_id, master_key, RESTORE_LABEL);
    let mut nonce = [0; NONCE];
    OsRng.fill_bytes(&mut nonce);
    let prefix = phase.prefix(matches!(boundary, RestoreBoundary::History(_)));
    let sealed = XChaCha20Poly1305::new((&*key).into())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &plain,
                aad: prefix.as_bytes(),
            },
        )
        .map_err(|_| io::Error::other("the restore marker cutoff could not be sealed"))?;
    let mut bytes = Vec::with_capacity(NONCE + sealed.len());
    bytes.extend_from_slice(&nonce);
    bytes.extend_from_slice(&sealed);
    Ok(format!("{prefix}{}", crate::history::hex(&bytes)))
}

pub(crate) fn is_restore_directory_prefix(name: &[u8]) -> bool {
    [
        RESTORE_DIR_PREFIX,
        APPLIED_DIR_PREFIX,
        RESTORE_ORDER_DIR_PREFIX,
        APPLIED_ORDER_DIR_PREFIX,
    ]
    .iter()
    .any(|prefix| {
        name.get(..prefix.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(prefix.as_bytes()))
    })
}

fn parse_restore_directory_name(name: &str) -> Option<(RestorePhase, bool, &str)> {
    let (phase, ordered, hex) = [RestorePhase::Pending, RestorePhase::Applied]
        .into_iter()
        .flat_map(|phase| [false, true].map(|ordered| (phase, ordered)))
        .find_map(|(phase, ordered)| {
            name.strip_prefix(phase.prefix(ordered))
                .map(|hex| (phase, ordered, hex))
        })?;
    let boundary_len = if ordered { 40 } else { 8 };
    if hex.len() != 2 * (NONCE + boundary_len + LOCATION_BYTES + TAG)
        || !hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    Some((phase, ordered, hex))
}

pub(crate) fn is_restore_directory_name(name: &str) -> bool {
    parse_restore_directory_name(name).is_some()
}

/// Returns the authenticated cutoff, or `None` if the directory came from another slot.
pub(crate) fn restore_directory_cutoff(
    name: &str,
    root: &Path,
    vault_id: Uuid,
    master_key: &[u8; 32],
) -> io::Result<(RestorePhase, Option<RestoreBoundary>)> {
    let damaged = || io::Error::new(io::ErrorKind::InvalidData, "invalid restore marker cutoff");
    let (phase, ordered, hex) = parse_restore_directory_name(name).ok_or_else(damaged)?;
    let mut bytes = vec![0; hex.len() / 2];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| damaged())?;
    }
    let key = derive_labeled_key(vault_id, master_key, RESTORE_LABEL);
    let plain = XChaCha20Poly1305::new((&*key).into())
        .decrypt(
            XNonce::from_slice(&bytes[..NONCE]),
            Payload {
                msg: &bytes[NONCE..],
                aad: phase.prefix(ordered).as_bytes(),
            },
        )
        .map_err(|_| damaged())?;
    let (boundary, location) = plain.split_at(plain.len() - LOCATION_BYTES);
    if location != location_digest(root)? {
        return Ok((phase, None));
    }
    let boundary = if ordered {
        RestoreBoundary::History(order::Fence::from_bytes(boundary).ok_or_else(damaged)?)
    } else {
        RestoreBoundary::Legacy(u64::from_le_bytes(
            boundary.try_into().map_err(|_| damaged())?,
        ))
    };
    Ok((phase, Some(boundary)))
}

/// What the patient has seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SeenState {
    /// Documents filed at or before this time (milliseconds) are not new.
    seen_up_to_ms: u64,
    /// Documents filed after it that the patient opened, oldest first.
    opened: Vec<Uuid>,
}

impl SeenState {
    /// The state of a vault that has none yet: nothing that is there now is new.
    pub(crate) fn starting_at(now_ms: u64) -> Self {
        Self {
            seen_up_to_ms: now_ms,
            opened: Vec::new(),
        }
    }

    /// Whether a document filed at `imported_at_ms` is new to the patient (the part of the rule
    /// that the state knows).
    pub(crate) fn is_new(&self, id: Uuid, imported_at_ms: u64) -> bool {
        imported_at_ms > self.seen_up_to_ms && !self.opened.contains(&id)
    }

    /// Records that the patient opened these documents. `filed` is every document that can be
    /// new (an id and the time it was filed), for the one case in which the list is full: then it
    /// does what "Mark all as seen" does (`mark_all`, with the same limit on the clock) rather
    /// than forget which documents were opened. Returns whether anything changed.
    #[cfg(test)]
    pub(crate) fn mark_opened(&mut self, ids: &[Uuid], filed: &[(Uuid, u64)], now_ms: u64) -> bool {
        let before = self.clone();
        for id in ids {
            if !self.opened.contains(id) {
                self.opened.push(*id);
            }
        }
        if self.opened.len() > MAX_OPENED {
            self.mark_all(filed, now_ms);
        }
        *self != before
    }

    /// "Mark all as seen": every document in `filed` (an id and the time it was filed) stops being
    /// new. "Seen up to" moves to the newest of them but never past `now_ms`, so that a clock that
    /// ran ahead cannot hide documents that arrive later; a document stamped after that (filed
    /// while the clock was ahead) is put in the opened list instead, so the one the patient just
    /// marked does not come back. When that list would be full, everything up to the newest is
    /// taken as seen.
    #[cfg(test)]
    pub(crate) fn mark_all(&mut self, filed: &[(Uuid, u64)], now_ms: u64) -> bool {
        let before = self.clone();
        let newest = filed.iter().map(|(_, at)| *at).max().unwrap_or(0);
        self.seen_up_to_ms = self.seen_up_to_ms.max(newest.min(now_ms));
        let later: Vec<Uuid> = filed
            .iter()
            .filter(|(_, at)| *at > self.seen_up_to_ms)
            .map(|(id, _)| *id)
            .collect();
        if later.len() > MAX_OPENED {
            self.seen_up_to_ms = self.seen_up_to_ms.max(newest);
            self.opened.clear();
        } else {
            self.opened = later;
        }
        *self != before
    }

    /// Forgets opened ids that no longer matter: documents filed at or before "seen up to" are
    /// not new whatever the list says, and a document that is gone needs no entry.
    /// `imported_at_ms` gives the time a document was filed, or None when there is no such
    /// document.
    #[cfg(test)]
    pub(crate) fn prune(&mut self, imported_at_ms: impl Fn(Uuid) -> Option<u64>) -> bool {
        let before = self.opened.len();
        let seen = self.seen_up_to_ms;
        self.opened
            .retain(|id| imported_at_ms(*id).is_some_and(|at| at > seen));
        self.opened.len() != before
    }

    /// The "seen up to" time.
    #[cfg(test)]
    pub(crate) fn seen_up_to_ms(&self) -> u64 {
        self.seen_up_to_ms
    }

    #[cfg(test)]
    pub(crate) fn opened(&self) -> &[Uuid] {
        &self.opened
    }

    fn to_plain(&self) -> Zeroizing<Vec<u8>> {
        let mut plain = Zeroizing::new(vec![0_u8; PLAIN]);
        plain[..8].copy_from_slice(&self.seen_up_to_ms.to_be_bytes());
        let count = self.opened.len().min(MAX_OPENED);
        plain[8..10].copy_from_slice(&(count as u16).to_be_bytes());
        for (index, id) in self.opened.iter().take(count).enumerate() {
            let at = 10 + 16 * index;
            plain[at..at + 16].copy_from_slice(id.as_bytes());
        }
        plain
    }

    fn from_plain(plain: &[u8]) -> Option<Self> {
        if plain.len() != PLAIN {
            return None;
        }
        let seen_up_to_ms = u64::from_be_bytes(plain[..8].try_into().ok()?);
        let count = usize::from(u16::from_be_bytes(plain[8..10].try_into().ok()?));
        if count > MAX_OPENED {
            return None;
        }
        // The unused room is zeros, as it was written.
        if plain[10 + 16 * count..].iter().any(|byte| *byte != 0) {
            return None;
        }
        let mut opened = Vec::with_capacity(count);
        for index in 0..count {
            let at = 10 + 16 * index;
            let id = Uuid::from_slice(&plain[at..at + 16]).ok()?;
            if opened.contains(&id) {
                return None;
            }
            opened.push(id);
        }
        Some(Self {
            seen_up_to_ms,
            opened,
        })
    }
}

/// Why a state could not be read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LoadError {
    /// There is no file.
    Missing,
    /// There is a file that is not exactly what this version writes, or that does not
    /// authenticate under this vault's key (damaged, from another vault, or changed).
    Damaged,
    /// The file could not be read at all.
    Unreadable,
}

/// Reads the state sealed in `path` (the session reads it through `Slot::read`, which a test can
/// make fail; this is the plain read, for the tests of the file itself).
#[cfg(test)]
pub(crate) fn load(path: &Path, key: &[u8; 32]) -> Result<SeenState, LoadError> {
    load_with(path, key, &|path| fs::read(path))
}

/// `load`, reading the file's bytes through `read`, so that a test can make the read fail the way a
/// passing input or output error does (running as the owner or as root, a permission cannot).
pub(crate) fn load_with(
    path: &Path,
    key: &[u8; 32],
    read: &dyn Fn(&Path) -> io::Result<Vec<u8>>,
) -> Result<SeenState, LoadError> {
    SeenState::from_plain(&read_sealed(path, key, MAGIC, AAD, PLAIN, read)?)
        .ok_or(LoadError::Damaged)
}

fn read_sealed(
    path: &Path,
    key: &[u8; 32],
    magic: &[u8; 8],
    label: &[u8],
    plain_len: usize,
    read: &dyn Fn(&Path) -> io::Result<Vec<u8>>,
) -> Result<Zeroizing<Vec<u8>>, LoadError> {
    let file_bytes = magic.len() + NONCE + plain_len + TAG;
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(_) => return Err(LoadError::Unreadable),
    };
    // A link or anything but a plain file of exactly the size this version writes is not ours.
    if !metadata.is_file() || metadata.len() != file_bytes as u64 {
        return Err(LoadError::Damaged);
    }
    let bytes = read(path).map_err(|_| LoadError::Unreadable)?;
    if bytes.len() != file_bytes || &bytes[..magic.len()] != magic {
        return Err(LoadError::Damaged);
    }
    let nonce = &bytes[magic.len()..magic.len() + NONCE];
    let sealed = &bytes[magic.len() + NONCE..];
    Ok(Zeroizing::new(
        XChaCha20Poly1305::new(key.into())
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: sealed,
                    aad: label,
                },
            )
            .map_err(|_| LoadError::Damaged)?,
    ))
}

/// Writes the state to `path`: a new nonce each time, an atomic replace, readable by this user
/// only.
#[cfg(test)]
pub(crate) fn save(path: &Path, key: &[u8; 32], state: &SeenState) -> io::Result<()> {
    write_sealed(path, key, MAGIC, AAD, &state.to_plain())
}

fn write_sealed(
    path: &Path,
    key: &[u8; 32],
    magic: &[u8; 8],
    label: &[u8],
    plain: &[u8],
) -> io::Result<()> {
    let mut nonce = [0_u8; NONCE];
    OsRng.fill_bytes(&mut nonce);
    let sealed = XChaCha20Poly1305::new(key.into())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plain,
                aad: label,
            },
        )
        .map_err(|_| io::Error::other("the seen file could not be sealed"))?;
    let mut bytes = Vec::with_capacity(magic.len() + NONCE + sealed.len());
    bytes.extend_from_slice(magic);
    bytes.extend_from_slice(&nonce);
    bytes.extend_from_slice(&sealed);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // A link in the file's place is not followed or replaced into.
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if !metadata.is_file() {
            return Err(io::Error::other("the seen file's place is not a file"));
        }
    }
    AtomicFile::new(path, AllowOverwrite)
        .write(|file| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(fs::Permissions::from_mode(0o600))?;
            }
            file.write_all(&bytes)
        })
        .map_err(|error| match error {
            atomicwrites::Error::Internal(error) | atomicwrites::Error::User(error) => error,
        })
}

/// Where a vault's file is: beside its `vault-home`.
pub(crate) fn path_beside(vault_home: &Path, vault_id: Uuid) -> Option<PathBuf> {
    Some(vault_home.parent()?.join(file_name(vault_id)))
}

/// What a session needs to find and open its file.
pub(crate) struct Context<'a> {
    pub vault_id: Uuid,
    pub master_key: &'a [u8; 32],
    /// The vault's `vault-home`, beside which the file is; None when it has no folder to be
    /// beside (the state then lives in memory for the session).
    pub vault_home: Option<&'a Path>,
    /// Optional local bootstrap fallback beside the vault's required data, never backed up.
    pub vault_root: Option<&'a Path>,
}
#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n + 1)
    }

    #[test]
    fn a_restore_marker_from_an_older_version_reads_back_for_its_vault_and_place_only() {
        // A restore that an older version left part done names its folder with a time cutoff
        // (`Legacy`); this version still reads it (`vault.rs`, restore recovery). The cutoff is
        // sealed to the vault's key, the phase in the name and the vault's own place.
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("vault-home").join("vault");
        let elsewhere = temp.path().join("copied").join("vault");
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
        let cutoff = RestoreBoundary::Legacy(1_700_000_123_456);
        for phase in [RestorePhase::Pending, RestorePhase::Applied] {
            let name = restore_directory_name(phase, &root, id(1), &KEY, cutoff).unwrap();
            let prefix = phase.prefix(false);
            assert!(name.starts_with(prefix));
            assert!(is_restore_directory_name(&name));
            assert_eq!(
                restore_directory_cutoff(&name, &root, id(1), &KEY).unwrap(),
                (phase, Some(cutoff))
            );
            // Copied to another place, it is not this vault's restore: no cutoff, not an error.
            assert_eq!(
                restore_directory_cutoff(&name, &elsewhere, id(1), &KEY).unwrap(),
                (phase, None)
            );
            // Another vault's key, or the same sealed bytes under the other phase, are damaged.
            assert!(restore_directory_cutoff(&name, &root, id(2), &KEY).is_err());
            let other_phase = match phase {
                RestorePhase::Pending => RestorePhase::Applied,
                RestorePhase::Applied => RestorePhase::Pending,
            };
            let flipped = format!("{}{}", other_phase.prefix(false), &name[prefix.len()..]);
            assert!(is_restore_directory_name(&flipped));
            assert!(restore_directory_cutoff(&flipped, &root, id(1), &KEY).is_err());
            // A name in another spelling is not a restore marker name at all.
            let upper = format!("{prefix}{}", name[prefix.len()..].to_ascii_uppercase());
            let short = &name[..name.len() - 2];
            for bad in [upper.as_str(), short] {
                assert!(!is_restore_directory_name(bad), "{bad}");
                assert!(restore_directory_cutoff(bad, &root, id(1), &KEY).is_err());
            }
        }
    }

    #[test]
    fn a_document_is_new_only_after_seen_up_to_and_until_it_is_opened() {
        let mut state = SeenState::starting_at(1_000);
        assert!(!state.is_new(id(1), 999));
        // The moment of "seen up to" itself is seen: only later ones are new.
        assert!(!state.is_new(id(1), 1_000));
        assert!(state.is_new(id(1), 1_001));
        assert!(state.is_new(id(2), 5_000));
        let filed = [(id(1), 1_001), (id(2), 5_000)];
        assert!(state.mark_opened(&[id(1)], &filed, 9_000));
        assert!(!state.is_new(id(1), 1_001));
        assert!(state.is_new(id(2), 5_000));
        // Opening the same document again changes nothing.
        assert!(!state.mark_opened(&[id(1)], &filed, 9_000));
        assert_eq!(state.opened(), [id(1)]);
    }

    #[test]
    fn mark_all_moves_seen_up_to_past_everything_and_empties_the_list() {
        let mut state = SeenState::starting_at(1_000);
        state.mark_opened(&[id(1), id(2)], &[], 9_000);
        assert!(state.mark_all(&[(id(1), 5_000), (id(2), 7_000)], 8_000));
        assert_eq!(state.seen_up_to_ms(), 7_000);
        assert!(state.opened().is_empty());
        assert!(!state.is_new(id(3), 7_000));
        assert!(state.is_new(id(3), 7_001));
        // It never goes back, whatever it is given.
        assert!(!state.mark_all(&[(id(1), 3_000)], 8_000));
        assert_eq!(state.seen_up_to_ms(), 7_000);
    }

    #[test]
    fn a_clock_that_ran_ahead_cannot_hide_a_document_that_arrives_later() {
        let mut state = SeenState::starting_at(1_000);
        // Two documents were filed while the clock was a day ahead; it is 5,000 now.
        let ahead = 5_000 + 86_400_000;
        assert!(state.mark_all(&[(id(1), 4_000), (id(2), ahead)], 5_000));
        // "Seen up to" is not past now, so a document filed at 6,000 is new...
        assert_eq!(state.seen_up_to_ms(), 5_000);
        assert!(state.is_new(id(3), 6_000));
        // ...and the one the patient marked, stamped in the future, does not come back.
        assert!(!state.is_new(id(2), ahead));
        assert!(!state.is_new(id(1), 4_000));
        assert_eq!(state.opened(), [id(2)]);
        // Marking again with nothing newer changes nothing.
        assert!(!state.mark_all(&[(id(1), 4_000), (id(2), ahead)], 5_000));
    }

    #[test]
    fn marking_all_with_more_future_documents_than_the_list_holds_takes_everything_as_seen() {
        let mut state = SeenState::starting_at(0);
        let filed: Vec<(Uuid, u64)> = (0..(MAX_OPENED as u128 + 1))
            .map(|n| (id(n), 90_000))
            .collect();
        assert!(state.mark_all(&filed, 5_000));
        assert!(state.opened().is_empty());
        assert_eq!(state.seen_up_to_ms(), 90_000);
        assert!(!state.is_new(id(1), 90_000));
    }

    #[test]
    fn a_full_list_turns_into_mark_all_and_never_makes_an_opened_document_new_again() {
        let mut state = SeenState::starting_at(0);
        let ids: Vec<Uuid> = (0..MAX_OPENED as u128).map(id).collect();
        let mut filed: Vec<(Uuid, u64)> = ids.iter().map(|id| (*id, 40_000)).collect();
        filed.push((id(5_000), 40_000));
        state.mark_opened(&ids, &filed, 60_000);
        assert_eq!(state.opened().len(), MAX_OPENED);
        // One more is one too many: it does what "Mark all as seen" does.
        state.mark_opened(&[id(5_000)], &filed, 60_000);
        assert!(state.opened().is_empty());
        assert_eq!(state.seen_up_to_ms(), 40_000);
        for n in [0, 17, 999, 5_000] {
            assert!(!state.is_new(id(n), 40_000));
        }
    }

    #[test]
    fn a_full_list_does_not_let_a_clock_that_ran_ahead_hide_later_documents() {
        let mut state = SeenState::starting_at(0);
        let ids: Vec<Uuid> = (0..MAX_OPENED as u128).map(id).collect();
        // All filed while the clock was ahead of what it says now (5,000): one more document
        // opened fills the list. "Seen up to" must not pass now, so a document at 6,000 is new;
        // the documents the patient opened stay seen (the list holds them).
        let ahead = 90_000;
        let mut filed: Vec<(Uuid, u64)> = ids.iter().map(|id| (*id, ahead)).collect();
        filed.push((id(5_000), ahead));
        state.mark_opened(&ids, &filed, 5_000);
        state.mark_opened(&[id(5_000)], &filed, 5_000);
        // So many future-stamped documents cannot all be listed: everything up to the newest is
        // seen, which is the one case where the clock's lead is taken as it is.
        assert_eq!(state.seen_up_to_ms(), ahead);
        assert!(!state.is_new(id(3), ahead));
        // With only a few of them, the cap holds.
        let mut few = SeenState::starting_at(0);
        let some = [(id(1), ahead), (id(2), 4_000)];
        few.mark_opened(&[id(1)], &some, 5_000);
        assert_eq!(few.seen_up_to_ms(), 0);
        few.mark_all(&some, 5_000);
        assert_eq!(few.seen_up_to_ms(), 5_000);
        assert!(few.is_new(id(9), 6_000));
        assert!(!few.is_new(id(1), ahead));
    }

    #[test]
    fn prune_forgets_only_what_the_caller_says_no_longer_matters() {
        // id(1) is filed after "seen up to" (10), id(2) is gone, id(3) is not newer than it.
        let mut state = SeenState::starting_at(10);
        state.mark_opened(&[id(1), id(2), id(3)], &[], 100);
        let filed = |candidate: Uuid| {
            if candidate == id(1) {
                Some(50)
            } else if candidate == id(3) {
                Some(10)
            } else {
                None
            }
        };
        assert!(state.prune(filed));
        assert_eq!(state.opened(), [id(1)]);
        assert!(!state.prune(filed));
    }

    #[test]
    fn the_file_is_one_fixed_size_sealed_and_reads_back_exactly() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(file_name(Uuid::from_u128(9)));
        assert_eq!(load(&path, &KEY), Err(LoadError::Missing));
        let empty = SeenState::starting_at(123);
        save(&path, &KEY, &empty).unwrap();
        let first = fs::read(&path).unwrap();
        assert_eq!(first.len(), FILE_BYTES);
        assert_eq!(load(&path, &KEY).unwrap(), empty);
        let mut full = SeenState::starting_at(u64::MAX - 1);
        full.mark_opened(&(0..400).map(id).collect::<Vec<_>>(), &[], 0);
        save(&path, &KEY, &full).unwrap();
        let second = fs::read(&path).unwrap();
        // The size says nothing about how many were opened, and nothing is readable in it.
        assert_eq!(second.len(), FILE_BYTES);
        assert_eq!(load(&path, &KEY).unwrap(), full);
        let marker = id(7).as_bytes().to_vec();
        assert!(!second.windows(16).any(|window| window == marker));
        // A new nonce each time: the same state is not the same bytes.
        save(&path, &KEY, &full).unwrap();
        assert_ne!(fs::read(&path).unwrap(), second);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn a_wrong_key_a_change_or_a_file_of_another_size_is_damaged_and_never_everything_new() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("seen");
        save(&path, &KEY, &SeenState::starting_at(5)).unwrap();
        assert_eq!(load(&path, &[8; 32]), Err(LoadError::Damaged));
        let good = fs::read(&path).unwrap();
        for index in [0, 8, 20, 40, FILE_BYTES - 1] {
            let mut bad = good.clone();
            bad[index] ^= 1;
            fs::write(&path, &bad).unwrap();
            assert_eq!(load(&path, &KEY), Err(LoadError::Damaged), "{index}");
        }
        for length in [0, 1, FILE_BYTES - 1] {
            fs::write(&path, &good[..length]).unwrap();
            assert_eq!(load(&path, &KEY), Err(LoadError::Damaged), "{length}");
        }
        let mut longer = good.clone();
        longer.push(0);
        fs::write(&path, &longer).unwrap();
        assert_eq!(load(&path, &KEY), Err(LoadError::Damaged));
        // A folder where the file belongs is not read, and not written into.
        let folder = temp.path().join("folder");
        fs::create_dir(&folder).unwrap();
        assert_eq!(load(&folder, &KEY), Err(LoadError::Damaged));
        assert!(save(&folder, &KEY, &SeenState::starting_at(1)).is_err());
    }

    #[test]
    fn a_file_with_a_repeated_id_or_stray_bytes_in_its_free_room_is_refused() {
        let mut state = SeenState::starting_at(1);
        state.opened = vec![id(1), id(1)];
        assert_eq!(SeenState::from_plain(&state.to_plain()), None);
        let mut room = SeenState::starting_at(1);
        room.opened = vec![id(1)];
        let mut plain = room.to_plain().to_vec();
        plain[PLAIN - 1] = 1;
        assert_eq!(SeenState::from_plain(&plain), None);
        let mut count = SeenState::starting_at(1).to_plain().to_vec();
        count[8..10].copy_from_slice(&((MAX_OPENED + 1) as u16).to_be_bytes());
        assert_eq!(SeenState::from_plain(&count), None);
        assert_eq!(SeenState::from_plain(&[0; 3]), None);
    }
    #[test]
    fn the_key_and_the_file_name_are_per_vault_and_say_nothing_else() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_ne!(derive_key(a, &[1; 32]), derive_key(b, &[1; 32]));
        assert_ne!(derive_key(a, &[1; 32]), derive_key(a, &[2; 32]));
        assert_eq!(derive_key(a, &[1; 32]), derive_key(a, &[1; 32]));
        assert_ne!(*derive_key(a, &[1; 32]), [1; 32]);
        assert_ne!(file_name(a), file_name(b));
        assert_eq!(
            path_beside(Path::new("/data/vault-home"), a).unwrap(),
            Path::new("/data").join(file_name(a))
        );
        assert_eq!(path_beside(Path::new("/"), a), None);
    }
}
