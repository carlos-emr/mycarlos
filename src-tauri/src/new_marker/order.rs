//! The local marker's authenticated history boundary. The vault format is unchanged.
use super::{Context, LoadError, SeenState, MAX_OPENED};
use crate::vault::{remove_owned_file, Removable};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;
use zeroize::Zeroizing;

const MAGIC: &[u8; 8] = b"MCSEENS2";
const LABEL: &[u8] = b"mycarlos-new-seen-v2";
const BOOTSTRAP_MAGIC: &[u8; 8] = b"MCBSTPV2";
const BOOTSTRAP_LABEL: &[u8] = b"mycarlos-new-seen-bootstrap-v2";
const BOOTSTRAP_FILE: &str = ".new-marker-bootstrap-v2";
const FENCE_BYTES: usize = 40;
const BOOTSTRAP_BYTES: usize = FENCE_BYTES + super::LOCATION_BYTES + 1 + 32;
const PLAIN: usize = FENCE_BYTES + super::PLAIN + 2 + 16 * MAX_OPENED;
#[cfg(test)]
pub(crate) const FILE_BYTES: usize = MAGIC.len() + super::NONCE + PLAIN + super::TAG;
const CHECKPOINT_EVENTS: u64 = 512;
const CHECKPOINT_SEGMENTS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Fence {
    pub count: u64,
    pub head: [u8; 32],
}

impl Fence {
    pub(crate) fn from_head(count: u64, head: &str) -> Option<Self> {
        if head.len() != 64 || !head.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let mut hash = [0; 32];
        for (index, byte) in hash.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&head[index * 2..index * 2 + 2], 16).ok()?;
        }
        Some(Self { count, head: hash })
    }

    pub(super) fn write(self, bytes: &mut [u8]) {
        bytes[..8].copy_from_slice(&self.count.to_be_bytes());
        bytes[8..FENCE_BYTES].copy_from_slice(&self.head);
    }

    pub(super) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Some(Self {
            count: u64::from_be_bytes(bytes.get(..8)?.try_into().ok()?),
            head: bytes.get(8..FENCE_BYTES)?.try_into().ok()?,
        })
    }
}

pub(crate) struct HistoryChange {
    pub filed: HashSet<Uuid>,
    pub segments: usize,
    pub cursor: Fence,
}

pub(crate) struct Record {
    pub id: Uuid,
    pub filed_at: u64,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct State {
    fence: Fence,
    // Preserve v1 decisions for pre-fence records until a safe checkpoint can encode them
    // exactly. Opened IDs also cover verified later deliveries when the list cannot compact.
    legacy: SeenState,
    // Unseen before the fence. A checkpoint retains every such ID, including hidden/Shared.
    unseen: Vec<Uuid>,
}

impl State {
    pub(crate) fn starting_at(fence: Fence) -> Self {
        Self::migrate(fence, SeenState::starting_at(u64::MAX))
    }

    pub(crate) fn migrate(fence: Fence, legacy: SeenState) -> Self {
        Self {
            fence,
            legacy,
            unseen: Vec::new(),
        }
    }

    fn is_new(&self, filed: &HashSet<Uuid>, id: Uuid, at: u64) -> bool {
        !self.legacy.opened.contains(&id)
            && (filed.contains(&id) || self.unseen.contains(&id) || self.legacy.is_new(id, at))
    }

    fn checkpoint(
        &self,
        filed: &HashSet<Uuid>,
        tip: Fence,
        records: &[Record],
        mark_visible: bool,
    ) -> Option<Self> {
        let opened: HashSet<_> = self.legacy.opened.iter().copied().collect();
        let existing: HashSet<_> = self.unseen.iter().copied().collect();
        let unseen: Vec<_> = records
            .iter()
            .filter(|record| {
                (!mark_visible || !record.visible)
                    && !opened.contains(&record.id)
                    && (filed.contains(&record.id)
                        || existing.contains(&record.id)
                        || record.filed_at > self.legacy.seen_up_to_ms)
            })
            .map(|record| record.id)
            .take(MAX_OPENED + 1)
            .collect();
        if unseen.len() > MAX_OPENED {
            return None;
        }
        Some(Self {
            unseen,
            ..Self::starting_at(tip)
        })
    }

    fn to_plain(&self) -> Zeroizing<Vec<u8>> {
        debug_assert!(self.legacy.opened.len() <= MAX_OPENED && self.unseen.len() <= MAX_OPENED);
        let mut plain = Zeroizing::new(vec![0_u8; PLAIN]);
        self.fence.write(&mut plain);
        let offset = FENCE_BYTES + super::PLAIN;
        plain[FENCE_BYTES..offset].copy_from_slice(&self.legacy.to_plain());
        plain[offset..offset + 2].copy_from_slice(&(self.unseen.len() as u16).to_be_bytes());
        for (bytes, id) in plain[offset + 2..]
            .as_chunks_mut::<16>()
            .0
            .iter_mut()
            .zip(&self.unseen)
        {
            bytes.copy_from_slice(id.as_bytes());
        }
        plain
    }

    fn from_plain(plain: &[u8]) -> Option<Self> {
        let fence = Fence::from_bytes(plain)?;
        let offset = FENCE_BYTES + super::PLAIN;
        let legacy = SeenState::from_plain(plain.get(FENCE_BYTES..offset)?)?;
        let count = usize::from(u16::from_be_bytes(
            plain.get(offset..offset + 2)?.try_into().ok()?,
        ));
        let ids = plain.get(offset + 2..)?;
        if count > MAX_OPENED || ids.get(16 * count..)?.iter().any(|&byte| byte != 0) {
            return None;
        }
        let mut unseen = Vec::with_capacity(count);
        for bytes in ids.as_chunks::<16>().0.iter().take(count) {
            let id = Uuid::from_slice(bytes).ok()?;
            if unseen.contains(&id) || legacy.opened.contains(&id) {
                return None;
            }
            unseen.push(id);
        }
        Some(Self {
            fence,
            legacy,
            unseen,
        })
    }
}

pub(crate) fn path_beside(vault_home: &Path, vault_id: Uuid) -> Option<PathBuf> {
    Some(
        vault_home
            .parent()?
            .join(format!("new-seen-{}.v2", vault_id.simple())),
    )
}

pub(crate) fn save(path: &Path, key: &[u8; 32], state: &State) -> io::Result<()> {
    super::write_sealed(path, key, MAGIC, LABEL, &state.to_plain())
}

pub(crate) fn discard_bootstrap(root: &Path) {
    let _ = remove_owned_file(root.join(BOOTSTRAP_FILE), Removable::SeenMarker);
}

#[cfg(test)]
pub(crate) fn bootstrap_exists(root: &Path) -> bool {
    root.join(BOOTSTRAP_FILE).is_file()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bootstrap {
    fence: Fence,
    legacy_hash: Option<[u8; 32]>,
}

impl Bootstrap {
    fn save(self, root: &Path, key: &[u8; 32]) -> io::Result<()> {
        let mut plain = [0; BOOTSTRAP_BYTES];
        self.fence.write(&mut plain);
        let flag = FENCE_BYTES + super::LOCATION_BYTES;
        plain[FENCE_BYTES..flag].copy_from_slice(&super::location_digest(root)?);
        if let Some(hash) = self.legacy_hash {
            plain[flag] = 1;
            plain[flag + 1..].copy_from_slice(&hash);
        }
        super::write_sealed(
            &root.join(BOOTSTRAP_FILE),
            key,
            BOOTSTRAP_MAGIC,
            BOOTSTRAP_LABEL,
            &plain,
        )
    }

    fn read(
        root: &Path,
        key: &[u8; 32],
        read: &dyn Fn(&Path) -> io::Result<Vec<u8>>,
    ) -> io::Result<Option<Self>> {
        let invalid = || io::Error::other("the local New marker bootstrap could not be read");
        let plain = match super::read_sealed(
            &root.join(BOOTSTRAP_FILE),
            key,
            BOOTSTRAP_MAGIC,
            BOOTSTRAP_LABEL,
            BOOTSTRAP_BYTES,
            read,
        ) {
            Ok(plain) => plain,
            Err(LoadError::Missing) => return Ok(None),
            Err(_) => return Err(invalid()),
        };
        let flag = FENCE_BYTES + super::LOCATION_BYTES;
        if plain[FENCE_BYTES..flag] != super::location_digest(root)? {
            return Ok(None);
        }
        let legacy_hash = match plain[flag] {
            0 if plain[flag + 1..].iter().all(|&byte| byte == 0) => None,
            1 => Some(plain[flag + 1..].try_into().map_err(|_| invalid())?),
            _ => return Err(invalid()),
        };
        Ok(Some(Self {
            fence: Fence::from_bytes(&plain).ok_or_else(invalid)?,
            legacy_hash,
        }))
    }
}

#[cfg(test)]
pub(crate) fn load_for_test(path: &Path, key: &[u8; 32]) -> State {
    State::from_plain(
        &super::read_sealed(path, key, MAGIC, LABEL, PLAIN, &|path| fs::read(path)).unwrap(),
    )
    .unwrap()
}

#[cfg(test)]
impl State {
    pub(crate) fn fence(&self) -> Fence {
        self.fence
    }

    pub(crate) fn opened(&self) -> &[Uuid] {
        &self.legacy.opened
    }
}

pub(crate) struct View {
    cutoff: u64,
    opened: HashSet<Uuid>,
    unseen: HashSet<Uuid>,
    filed: Arc<HashSet<Uuid>>,
}

impl View {
    fn new(state: &State, filed: Arc<HashSet<Uuid>>) -> Self {
        Self {
            cutoff: state.legacy.seen_up_to_ms,
            opened: state.legacy.opened.iter().copied().collect(),
            unseen: state.unseen.iter().copied().collect(),
            filed,
        }
    }

    pub(crate) fn is_new(&self, id: Uuid, filed_at: u64) -> bool {
        !self.opened.contains(&id)
            && (self.filed.contains(&id) || self.unseen.contains(&id) || filed_at > self.cutoff)
    }
}

#[derive(Default)]
pub(crate) enum Storage {
    #[default]
    Persistent,
    ReadOnly,
    RestoredInMemory(State),
    Unavailable,
}

pub(crate) enum MarkError {
    Unavailable,
    Capacity,
}

struct CachedHistory {
    tip: Fence,
    filed: Arc<HashSet<Uuid>>,
    segments: usize,
}

struct PendingHistory {
    base: Fence,
    tip: Fence,
    change: HistoryChange,
}

struct Loaded {
    path: Option<PathBuf>,
    key: Zeroizing<[u8; 32]>,
    state: State,
    pending_save: bool,
    legacy_path: Option<PathBuf>,
    bootstrap: Option<Bootstrap>,
    bootstrap_recorded: bool,
    history: Option<CachedHistory>,
    pending_history: Option<PendingHistory>,
}

impl Loaded {
    fn save_state(&self, state: &State) -> io::Result<()> {
        match &self.path {
            Some(path) => save(path, &self.key, state),
            None => Err(io::Error::other("New marker storage is unavailable")),
        }
    }

    fn history(
        &mut self,
        tip: Fence,
        records: &[Record],
        mut suffix: impl FnMut(Fence, Fence) -> io::Result<HistoryChange>,
    ) -> io::Result<&CachedHistory> {
        if self.history.as_ref().is_some_and(|cache| cache.tip == tip) {
            self.pending_history = None;
            return Ok(self.history.as_ref().unwrap());
        }
        let start = self
            .history
            .as_ref()
            .filter(|cache| cache.tip.count < tip.count)
            .map_or(self.state.fence, |cache| cache.tip);
        let prior = self
            .pending_history
            .take()
            .filter(|scan| scan.base == start && scan.tip == tip);
        let cursor = prior.as_ref().map_or(tip, |scan| scan.change.cursor);
        let mut change = match suffix(start, cursor) {
            Ok(change) => change,
            Err(error) => {
                // Restart at the durable fence when an incremental tip cannot be verified.
                self.history = None;
                return Err(error);
            }
        };
        if let Some(scan) = prior {
            change.filed.extend(scan.change.filed);
            change.segments = change.segments.saturating_add(scan.change.segments);
        }
        // Only current authenticated records need memory. Retain hidden and Shared deliveries.
        let retained: HashSet<_> = records.iter().map(|record| record.id).collect();
        change.filed.retain(|id| retained.contains(id));
        if change.cursor != start {
            self.pending_history = Some(PendingHistory {
                base: start,
                tip,
                change,
            });
            return Err(io::Error::other(
                "verification of the New marker history is pending",
            ));
        }
        let cached = self.history.take().filter(|cache| cache.tip == start);
        let (mut filed, segments) = cached.map_or_else(
            || (Arc::default(), 0_usize),
            |cache| (cache.filed, cache.segments),
        );
        let filed_ids = Arc::make_mut(&mut filed);
        filed_ids.extend(change.filed);
        filed_ids.retain(|id| retained.contains(id));
        Ok(self.history.insert(CachedHistory {
            tip,
            filed,
            segments: segments.saturating_add(change.segments),
        }))
    }
}

#[derive(Default)]
pub(crate) struct Slot {
    loaded: Mutex<Option<Loaded>>,
    storage: Storage,
    #[cfg(test)]
    unreadable: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    fail_initial_save: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    fail_bootstrap_save: std::sync::atomic::AtomicBool,
}

impl Slot {
    pub(crate) fn set_storage(&mut self, storage: Storage) {
        self.storage = storage;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Loaded>> {
        self.loaded
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[cfg(test)]
    pub(crate) fn make_unreadable_for_test(&self, unreadable: bool) {
        self.unreadable
            .store(unreadable, std::sync::atomic::Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn forget_for_test(&self) {
        *self.lock() = None;
    }

    #[cfg(test)]
    pub(crate) fn fail_initial_save_for_test(&self) {
        self.fail_initial_save
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn fail_bootstrap_save_for_test(&self) {
        self.fail_bootstrap_save
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        #[cfg(test)]
        if self.unreadable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other("FAKE: the file cannot be read for now"));
        }
        fs::read(path)
    }

    fn load(&self, context: &Context<'_>, tip: Fence) -> io::Result<Loaded> {
        let key = super::derive_key(context.vault_id, context.master_key);
        if let Storage::RestoredInMemory(state) = &self.storage {
            return Ok(Loaded {
                path: None,
                key,
                state: state.clone(),
                pending_save: false,
                legacy_path: None,
                bootstrap: None,
                bootstrap_recorded: false,
                history: None,
                pending_history: None,
            });
        }
        let unavailable = || io::Error::other("New marker storage is unavailable");
        if matches!(self.storage, Storage::Unavailable) {
            return Err(unavailable());
        }
        let home = context.vault_home.ok_or_else(unavailable)?;
        let path = path_beside(home, context.vault_id).ok_or_else(unavailable)?;
        let read = |path: &Path| self.read(path);
        let (state, legacy_path, bootstrap, bootstrap_recorded) =
            match super::read_sealed(&path, &key, MAGIC, LABEL, PLAIN, &read) {
                Ok(plain) => (
                    State::from_plain(&plain).ok_or_else(unavailable)?,
                    None,
                    None,
                    false,
                ),
                Err(LoadError::Missing) if matches!(self.storage, Storage::Persistent) => {
                    use sha2::Digest as _;

                    let legacy_path =
                        super::path_beside(home, context.vault_id).ok_or_else(unavailable)?;
                    let legacy = match super::load_with(&legacy_path, &key, &read) {
                        Ok(state) => Some(state),
                        Err(LoadError::Missing | LoadError::Damaged) => None,
                        Err(LoadError::Unreadable) => return Err(unavailable()),
                    };
                    let legacy_hash = legacy
                        .as_ref()
                        .map(|legacy| sha2::Sha256::digest(&*legacy.to_plain()).into());
                    let recorded = context
                        .vault_root
                        .map(|root| Bootstrap::read(root, &key, &read))
                        .transpose()?
                        .flatten();
                    if recorded.is_some_and(|bootstrap| bootstrap.legacy_hash != legacy_hash) {
                        return Err(unavailable());
                    }
                    let bootstrap = recorded.unwrap_or(Bootstrap {
                        fence: tip,
                        legacy_hash,
                    });
                    let state = match legacy {
                        Some(legacy) => State::migrate(bootstrap.fence, legacy),
                        None => State::starting_at(bootstrap.fence),
                    };
                    (
                        state,
                        Some(legacy_path),
                        Some(bootstrap),
                        recorded.is_some(),
                    )
                }
                Err(_) => return Err(unavailable()),
            };
        Ok(Loaded {
            path: matches!(self.storage, Storage::Persistent).then_some(path),
            key,
            state,
            pending_save: legacy_path.is_some(),
            legacy_path,
            bootstrap,
            bootstrap_recorded,
            history: None,
            pending_history: None,
        })
    }

    fn ensure<'a>(
        &self,
        guard: &'a mut Option<Loaded>,
        context: &Context<'_>,
        tip: Fence,
    ) -> io::Result<&'a mut Loaded> {
        if guard.is_none() {
            *guard = Some(self.load(context, tip)?);
        }
        let loaded = guard.as_mut().unwrap();
        self.save_initial(loaded, context.vault_root)?;
        Ok(loaded)
    }

    fn save_initial(&self, loaded: &mut Loaded, root: Option<&Path>) -> io::Result<()> {
        if !loaded.pending_save {
            return Ok(());
        }
        let result = self.try_save_initial(loaded);
        if let Err(error) = result {
            if !loaded.bootstrap_recorded {
                if let (Some(root), Some(bootstrap)) = (root, loaded.bootstrap) {
                    loaded.bootstrap_recorded = self
                        .try_save_bootstrap(bootstrap, root, &loaded.key)
                        .is_ok();
                }
            }
            return Err(error);
        }
        loaded.pending_save = false;
        loaded.bootstrap = None;
        if let Some(legacy) = loaded.legacy_path.take() {
            let _ = remove_owned_file(legacy, Removable::SeenMarker);
        }
        if let Some(root) = root {
            discard_bootstrap(root);
        }
        Ok(())
    }

    fn try_save_initial(&self, loaded: &Loaded) -> io::Result<()> {
        #[cfg(test)]
        if self
            .fail_initial_save
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(io::Error::other("FAKE initial New marker write failure"));
        }
        loaded.save_state(&loaded.state)
    }

    fn try_save_bootstrap(
        &self,
        bootstrap: Bootstrap,
        root: &Path,
        key: &[u8; 32],
    ) -> io::Result<()> {
        #[cfg(test)]
        if self
            .fail_bootstrap_save
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(io::Error::other("FAKE New marker fallback write failure"));
        }
        bootstrap.save(root, key)
    }

    pub(crate) fn retry_pending_save(&self, context: &Context<'_>) {
        if let Some(loaded) = self.lock().as_mut() {
            let _ = self.save_initial(loaded, context.vault_root);
        }
    }

    pub(crate) fn view(
        &self,
        context: &Context<'_>,
        tip: Fence,
        records: &[Record],
        suffix: impl FnMut(Fence, Fence) -> io::Result<HistoryChange>,
    ) -> Option<View> {
        let mut guard = self.lock();
        let loaded = self.ensure(&mut guard, context, tip).ok()?;
        let cache = loaded.history(tip, records, suffix).ok()?;
        let (filed, segments) = (Arc::clone(&cache.filed), cache.segments);
        if loaded.path.is_some()
            && (segments >= CHECKPOINT_SEGMENTS
                || tip.count.saturating_sub(loaded.state.fence.count) >= CHECKPOINT_EVENTS)
        {
            if let Some(checkpoint) = loaded.state.checkpoint(&filed, tip, records, false) {
                if loaded.save_state(&checkpoint).is_ok() {
                    loaded.state = checkpoint;
                    loaded.history = None;
                    loaded.pending_history = None;
                    return Some(View::new(&loaded.state, Arc::default()));
                }
            }
        }
        Some(View::new(&loaded.state, filed))
    }

    pub(crate) fn mark(
        &self,
        context: &Context<'_>,
        tip: Fence,
        records: &[Record],
        ids: Option<&[Uuid]>,
        suffix: impl FnMut(Fence, Fence) -> io::Result<HistoryChange>,
    ) -> Result<(), MarkError> {
        let mut guard = self.lock();
        let loaded = self
            .ensure(&mut guard, context, tip)
            .map_err(|_| MarkError::Unavailable)?;
        let filed = Arc::clone(
            &loaded
                .history(tip, records, suffix)
                .map_err(|_| MarkError::Unavailable)?
                .filed,
        );
        let mut next = loaded.state.clone();
        if let Some(ids) = ids {
            let retained: HashSet<_> = records.iter().map(|record| record.id).collect();
            let potentially_new: HashSet<_> = records
                .iter()
                .filter(|record| {
                    filed.contains(&record.id) || record.filed_at > next.legacy.seen_up_to_ms
                })
                .map(|record| record.id)
                .collect();
            next.legacy.opened.retain(|id| potentially_new.contains(id));
            next.unseen.retain(|id| retained.contains(id));
            let wanted: HashSet<_> = ids.iter().copied().collect();
            for record in records
                .iter()
                .filter(|record| record.visible && wanted.contains(&record.id))
            {
                if next.is_new(&filed, record.id, record.filed_at) {
                    next.unseen.retain(|id| *id != record.id);
                    if next.is_new(&filed, record.id, record.filed_at) {
                        next.legacy.opened.push(record.id);
                    }
                }
            }
        }
        if ids.is_none() || next.legacy.opened.len() > MAX_OPENED {
            next = loaded
                .state
                .checkpoint(&filed, tip, records, true)
                .ok_or(MarkError::Capacity)?;
        }
        if loaded.state != next {
            loaded
                .save_state(&next)
                .map_err(|_| MarkError::Unavailable)?;
            if loaded.state.fence != next.fence {
                loaded.history = None;
                loaded.pending_history = None;
            }
            loaded.state = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fence(count: u64) -> Fence {
        Fence {
            count,
            head: [count as u8; 32],
        }
    }

    fn record(index: usize, visible: bool) -> Record {
        Record {
            id: Uuid::from_u128(index as u128 + 1),
            filed_at: 1,
            visible,
        }
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Removes only the empty synthetic obstruction.
    fn a_failed_initial_save_retries_the_original_fence_without_overwriting_v1() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("vault-home");
        let context = Context {
            vault_id: Uuid::new_v4(),
            master_key: &[7; 32],
            vault_home: Some(&home),
            vault_root: None,
        };
        let key = super::super::derive_key(context.vault_id, context.master_key);
        let legacy = super::super::path_beside(&home, context.vault_id).unwrap();
        super::super::save(&legacy, &key, &SeenState::starting_at(100)).unwrap();
        let original = fs::read(&legacy).unwrap();
        let path = path_beside(&home, context.vault_id).unwrap();
        let slot = Slot::default();
        *slot.lock() = Some(slot.load(&context, fence(1)).unwrap());
        fs::create_dir(&path).unwrap();
        assert!(slot
            .view(&context, fence(1), &[], |_, _| unreachable!())
            .is_none());
        assert_eq!(fs::read(&legacy).unwrap(), original);
        fs::remove_dir(&path).unwrap();
        let arrival = record(1, true);
        let view = slot
            .view(
                &context,
                fence(2),
                std::slice::from_ref(&arrival),
                |start, _| {
                    assert_eq!(start, fence(1));
                    Ok(HistoryChange {
                        filed: HashSet::from([arrival.id]),
                        segments: 1,
                        cursor: start,
                    })
                },
            )
            .unwrap();
        assert!(view.is_new(arrival.id, arrival.filed_at));
        assert_eq!(load_for_test(&path, &key).fence(), fence(1));
        assert!(!legacy.exists());
    }

    #[test]
    fn a_checkpoint_keeps_every_retained_unseen_id_or_leaves_the_fence_unchanged() {
        let existing = State::starting_at(fence(1));
        let records: Vec<_> = (0..=MAX_OPENED)
            .map(|index| record(index, index == 0))
            .collect();
        let filed: HashSet<_> = records.iter().map(|record| record.id).collect();
        assert!(existing
            .checkpoint(&filed, fence(4), &records, false)
            .is_none());
        let compacted = existing
            .checkpoint(&filed, fence(4), &records[1..], false)
            .unwrap();
        assert!(records[1..].iter().all(|record| compacted.is_new(
            &HashSet::new(),
            record.id,
            record.filed_at
        )));
        let cleared = existing
            .checkpoint(&filed, fence(4), &records, true)
            .unwrap();
        assert!(!cleared.is_new(&HashSet::new(), records[0].id, 1));
        assert!(records[1..]
            .iter()
            .all(|record| cleared.is_new(&HashSet::new(), record.id, 1)));
        let inaccessible: Vec<_> = (0..=MAX_OPENED).map(|index| record(index, false)).collect();
        assert!(existing
            .checkpoint(&filed, fence(4), &inaccessible, true)
            .is_none());
    }

    #[test]
    fn an_unrepresentable_clear_returns_capacity_and_leaves_the_file_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("vault-home");
        let context = Context {
            vault_id: Uuid::new_v4(),
            master_key: &[7; 32],
            vault_home: Some(&home),
            vault_root: None,
        };
        let key = super::super::derive_key(context.vault_id, context.master_key);
        let path = path_beside(&home, context.vault_id).unwrap();
        let tip = fence(1);
        save(&path, &key, &State::migrate(tip, SeenState::starting_at(0))).unwrap();
        let original = fs::read(&path).unwrap();
        let hidden: Vec<_> = (0..=MAX_OPENED).map(|index| record(index, false)).collect();
        let slot = Slot::default();
        assert!(matches!(
            slot.mark(&context, tip, &hidden, None, |start, cursor| {
                assert_eq!((start, cursor), (tip, tip));
                Ok(HistoryChange {
                    filed: HashSet::new(),
                    segments: 0,
                    cursor: tip,
                })
            }),
            Err(MarkError::Capacity)
        ));
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}
