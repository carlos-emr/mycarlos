//! The device's vaults as "vault slots" (#357, step 3): a [`VaultSource`] over the registry in
//! `vault_registry.rs`. Each slot has its own `VaultStore` rooted in its own folder, exactly as the one
//! store was before, and the source hands out the one the screen is on. Switching moves that pointer
//! and nothing else. There is still no UI, no unlock by name and no command that switches: those are
//! the next steps; this one is the source, the switch rule and the document worker.
//!
//! - **One store per slot, kept for the process.** The stores sit in an append-only list that is only
//!   ever added to, so [`VaultSource::current`] can lend a reference borrowed from the source with no
//!   lock and no unsafe code. A removed slot's store stays allocated, locked and unreachable.
//! - **Main is not forced into the list.** The registry says which vaults exist, and it may leave
//!   Main out: removing a vault frees its slot, and Main's vault is a vault like any other (the
//!   design's "set aside and start again"). Re-adding Main here would bring back, as an unnamed
//!   default, a vault the owner set aside. So the slots are exactly the registry's; only a device
//!   with NO registry (or one that cannot be read) is taken to have Main alone.
//! - **No registry file for one vault.** A device that has never added a vault has no `vaults.v1`; that
//!   reads as "the Main slot alone, the default", and nothing is written, so a one-vault install is
//!   byte for byte what it was. The file appears when a second vault is added (a later step).
//! - **A registry that cannot be read does not close the app.** The Main vault still opens, the file is
//!   left exactly as it is (it is never overwritten, see `Registry::save`), and [`VaultSlots::registry_problem`]
//!   says why, so that the recovery step can offer the owner the way back to the other vaults.
//! - **A switch** is only from a vault at rest to another at rest (nothing open, no key being derived,
//!   no import or export running; see [`VaultStore::is_at_rest`]), and it cancels the old one's work
//!   first. It never calls `stop_document_collection`, which is permanent and for app exit alone.
//!   **The unlock step must check that the store it opens is still `current()` when the key is
//!   installed**, because a command that resolved the old store just before a switch could otherwise
//!   open it behind the new one's back: one unlocked vault at a time is the rule this relies on.
//! - **One document worker** (Windows) ticks the current store once a second. A locked store has no
//!   session, so it would only return at its first check; one thread instead of one per vault keeps the
//!   thread count independent of the number of vaults.
//! - **Per-slot notifications.** Each slot's `configure_notifications` is given a ledger under that
//!   slot's own home, so two vaults never share one file, and a slot with no ledger starts with
//!   automatic checks off until its owner turns them on.
#![cfg_attr(not(test), allow(dead_code))]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::unlock_plan::{run_plan, RealOutcome};
use crate::vault::{derive_decoy, BeforeVaultCommit, VaultError, VaultStore};
use crate::vault_registry::{
    set_aside_damaged, slot_home, slot_store_root, unregistered_slot_folders, HashCost, Registry,
    RegistryError, SlotId, UnlockPlan,
};
use crate::vault_source::VaultSource;

/// The notification ledger's file name in a slot's home (as it has always been for the Main slot).
const NOTIFICATIONS_FILE: &str = "document-notifications-v1.json";

/// Why a switch did not happen.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SwitchError {
    /// The device has no such slot.
    UnknownSlot,
    /// A vault is open, a key is being derived or a transfer is running: lock it and let it finish.
    NotAtRest,
}

/// One slot's store, in an append-only list.
struct Node {
    slot: SlotId,
    store: Arc<VaultStore>,
    next: OnceLock<Box<Node>>,
}

impl Node {
    fn new(slot: SlotId, store: Arc<VaultStore>) -> Node {
        Node {
            slot,
            store,
            next: OnceLock::new(),
        }
    }
}

/// The vaults of a device, as a [`VaultSource`].
pub(crate) struct VaultSlots {
    data_dir: PathBuf,
    app_id: String,
    head: Node,
    /// The index (oldest first) of the slot the screen is on.
    current: AtomicUsize,
    /// Held to add a slot or switch, so the two cannot interleave.
    changing: Mutex<()>,
    registry_problem: Mutex<Option<RegistryError>>,
    /// The slots a search ([`VaultSlots::find_unlisted_vaults`]) has opened with a passphrase since
    /// the app started (or since they were listed): only these can be listed by
    /// [`VaultSlots::register_found`], so a folder nobody opened is never given a name.
    found: Mutex<Vec<SlotId>>,
    /// The registry as read at start (or, when there is none or it cannot be read, Main alone with
    /// no name, in memory only and never saved): what a typed name is looked up in.
    registry: Mutex<Registry>,
    /// Set while an unlock by name is under way: one per device at a time (see `unlock_named`).
    named_attempt: AtomicBool,
    /// How many vaults `add_vault` has made since the app started, whether or not their names were
    /// written: lets the command tell a refused add that made a vault (its place in the add rate
    /// stays taken) from one that made nothing (it is given back).
    vaults_made: AtomicUsize,
}

/// What allows an add (see [`VaultSlots::add_vault_confirmed`]).
pub(crate) enum AddAuthority<'a> {
    /// The screen's vault is open: the owner's authenticated session. No dialog. Only the tests'
    /// plain add uses it (the command always asks the native confirmation).
    #[cfg_attr(not(test), allow(dead_code))]
    OpenVault,
    /// A trusted native confirmation, which says whether the person at the device agreed. Works
    /// with the screen's vault locked or open.
    Confirmed(&'a mut dyn FnMut() -> bool),
}

/// Held by the one unlock by name that is under way; releases the device on every path, a panic
/// included.
struct NamedAttempt<'a>(&'a AtomicBool);

impl Drop for NamedAttempt<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl VaultSlots {
    /// The device's slots from the registry in `data_dir` (the app's local data folder). With no
    /// registry file it is the Main slot alone and nothing is written. The screen starts on the
    /// registry's default slot.
    pub(crate) fn open(data_dir: PathBuf, app_id: String) -> VaultSlots {
        // An older registry is healed to the rule that names are unique, and written back once,
        // here, so no later read repeats the work (`Registry::load_and_persist`).
        let (registry, problem) = match Registry::load_and_persist(&data_dir) {
            Ok(Some(registry)) => (Some(registry), None),
            Ok(None) => (None, None),
            Err(error) => (None, Some(error)),
        };
        let (slots, default) = match &registry {
            Some(registry) if !registry.slots().is_empty() => (
                registry.slots(),
                registry.default_slot().unwrap_or(SlotId::Main),
            ),
            _ => (vec![SlotId::Main], SlotId::Main),
        };
        // What a failed cleanup of an unnamed new vault left behind goes at the next start (#714).
        crate::vault_registry::sweep_removal_leftovers(&data_dir);
        let make = |slot: SlotId| Self::new_store(&data_dir, &app_id, slot);
        let mut iter = slots.iter();
        let first = *iter.next().expect("at least one slot");
        let head = Node::new(first, make(first));
        let mut tail = &head;
        for &slot in iter {
            let node = tail
                .next
                .get_or_init(|| Box::new(Node::new(slot, make(slot))));
            tail = &**node;
        }
        let current = slots.iter().position(|slot| *slot == default).unwrap_or(0);
        // A registry that cannot be used is not shown to the unlock screen as anything: no typed
        // name matches, as on a device with one vault.
        let registry = registry.unwrap_or_else(|| {
            Registry::with_main(HashCost::DEVICE).expect("the device cost is acceptable")
        });
        VaultSlots {
            registry: Mutex::new(registry),
            data_dir,
            app_id,
            head,
            current: AtomicUsize::new(current),
            changing: Mutex::new(()),
            registry_problem: Mutex::new(problem),
            found: Mutex::new(Vec::new()),
            named_attempt: AtomicBool::new(false),
            vaults_made: AtomicUsize::new(0),
        }
    }

    /// How many slot folders the registry does not list hold a vault: made by an add whose name was
    /// not written, or left by a registry that was lost. Each is a vault the device has, so it keeps
    /// a right passphrase from clearing the wrong-try counts (#562 review). A folder counts only if
    /// it holds a vault's header (`VaultStore::holds_vault_header`): a store root a failed create
    /// left behind (no room) is not a vault, and must not stop the owner's typos being forgiven for
    /// good. A registry that is newer or cannot be read at all is a doubt, counted as one.
    pub(crate) fn unlisted_vault_count(&self) -> usize {
        match self.unlisted_slots() {
            Ok(slots) => slots
                .iter()
                .filter(|slot| {
                    VaultStore::new(slot_store_root(&self.data_dir, **slot)).holds_vault_header()
                })
                .count(),
            Err(_) => 1,
        }
    }

    /// Takes the device's one place for an unlock by name, or `None` when one is already under way.
    fn begin_named_attempt(&self) -> Option<NamedAttempt<'_>> {
        self.named_attempt
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| NamedAttempt(&self.named_attempt))
    }

    /// A store for a slot, rooted in the slot's own folder, with its own notification ledger there.
    fn new_store(data_dir: &std::path::Path, app_id: &str, slot: SlotId) -> Arc<VaultStore> {
        let store = Arc::new(VaultStore::new(slot_store_root(data_dir, slot)));
        store.configure_notifications(
            slot_home(data_dir, slot).join(NOTIFICATIONS_FILE),
            app_id.to_owned(),
        );
        store
    }

    /// Removes the slot folder of a vault an add has just created and could not name: empty, and
    /// out of the app's reach for good. Only when the registry, read again, does not list the slot:
    /// a write that failed after it landed must not leave a name with no vault. The check and the
    /// removal both happen under the device lock, so another process cannot register the slot
    /// between them (`register_found` also looks for the folder under the same lock). A registry
    /// that cannot be read, or a removal that fails, leaves the folder as it is (locked, unlisted).
    fn remove_unnamed_new_vault(&self, slot: SlotId) {
        let SlotId::Extra(_) = slot else {
            return;
        };
        let Some(folder) = slot_home(&self.data_dir, slot).parent().map(PathBuf::from) else {
            return;
        };
        let _ = Registry::while_unlisted(&self.data_dir, slot, || {
            #[cfg(test)]
            tests::AFTER_UNLISTED_CHECK.with(|hook| {
                if let Some(run) = hook.take() {
                    run();
                }
            });
            let _ = crate::vault::remove_unnamed_new_vault(&folder);
        });
    }

    /// Why the registry could not be read, when it could not: the Main vault is then the only one
    /// offered and the file has been left alone.
    pub(crate) fn registry_problem(&self) -> Option<RegistryError> {
        self.registry_problem
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// The slots, oldest first.
    pub(crate) fn slots(&self) -> Vec<SlotId> {
        self.nodes().map(|node| node.slot).collect()
    }

    /// The slot the screen is on.
    pub(crate) fn current_slot(&self) -> SlotId {
        self.node_at(self.current.load(Ordering::Acquire)).slot
    }

    /// The store of a slot, when the device has it.
    pub(crate) fn store_of(&self, slot: SlotId) -> Option<&Arc<VaultStore>> {
        self.nodes()
            .find(|node| node.slot == slot)
            .map(|n| &n.store)
    }

    fn nodes(&self) -> impl Iterator<Item = &Node> {
        std::iter::successors(Some(&self.head), |node| node.next.get().map(|n| &**n))
    }

    fn node_at(&self, index: usize) -> &Node {
        self.nodes().nth(index).unwrap_or(&self.head)
    }

    /// Adds a slot the registry now lists (a later step writes the registry, then calls this), with
    /// its own store and ledger. Adding one the device already has changes nothing.
    pub(crate) fn add_slot(&self, slot: SlotId) -> &Arc<VaultStore> {
        self.add_slot_with(slot, || Self::new_store(&self.data_dir, &self.app_id, slot))
    }

    /// [`VaultSlots::add_slot`] with the store the caller already made (an add creates the vault
    /// before it is listed, and the list must hold that very store, which the create left open).
    fn add_slot_with(
        &self,
        slot: SlotId,
        make: impl FnOnce() -> Arc<VaultStore>,
    ) -> &Arc<VaultStore> {
        let _changing = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(store) = self.store_of(slot) {
            return store;
        }
        let tail = self.nodes().last().expect("the list always has its head");
        let node = tail.next.get_or_init(|| Box::new(Node::new(slot, make())));
        &node.store
    }

    /// Moves the screen to another slot's vault. Both must be at rest; `stop_work` runs first, after
    /// the check and before the old store is locked, so whatever the app was doing for the old vault
    /// (picks, page views, text reads, the AI helper) is stopped as a lock stops it. A refusal
    /// BEFORE that point (an unknown slot, either vault not at rest) changes nothing. The one
    /// refusal after it (the old vault began something between the check and the move) has
    /// already run `stop_work` and locked the old vault: only the pointer is put back, and the new
    /// store is not checked again. Never stops the document collection for good (see the module note).
    pub(crate) fn switch(&self, slot: SlotId, stop_work: impl FnOnce()) -> Result<(), SwitchError> {
        let _changing = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        let target = self
            .nodes()
            .position(|node| node.slot == slot)
            .ok_or(SwitchError::UnknownSlot)?;
        let from = self.current.load(Ordering::Acquire);
        if target == from {
            return Ok(());
        }
        let old = &self.node_at(from).store;
        let new = &self.node_at(target).store;
        if !old.is_at_rest() || !new.is_at_rest() {
            return Err(SwitchError::NotAtRest);
        }
        stop_work();
        old.lock();
        self.current.store(target, Ordering::Release);
        // Something may have begun on the old store between the check and the move. `stop_work` has
        // run and the old vault is locked; put the pointer back (the new store is not re-checked).
        if !old.is_at_rest() {
            self.current.store(from, Ordering::Release);
            return Err(SwitchError::NotAtRest);
        }
        Ok(())
    }

    /// What an unlock attempt with a typed name must do (`Registry::plan_for`).
    pub(crate) fn plan_for(&self, typed: &str) -> UnlockPlan {
        self.registry
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .plan_for(typed)
    }

    /// Unlocks the vault a typed name and passphrase stand for, makes it the current one and gives
    /// its store. **Every named attempt makes the same derivations** (`UnlockPlan`, `run_plan`): one
    /// per vault the name matched, then decoys up to the cap, with no early exit, so the time says
    /// nothing about the name; an unknown name, a name whose vault was never made and a wrong
    /// passphrase are all `WrongPassphrase`.
    ///
    /// **One unlock by name at a time per device, taken before the name is looked up:** a second
    /// attempt that overlaps gets `Busy` whatever it typed. Without that, two overlapping attempts
    /// would answer `Busy` for a name that exists (its vault's derivation is already running) and
    /// `WrongPassphrase` for one that does not, which would tell a name apart without a passphrase.
    /// For the same reason a matched vault that cannot be read or derived for now (it is open, or
    /// another derivation is running on it) is the same `WrongPassphrase` as an unknown name. Only
    /// the refusal AFTER the right passphrase opened a vault is `Busy` again (the vault the screen
    /// is on, or a transfer, is not at rest, `unlock_into`): whoever has both the name and the
    /// passphrase is told. Derivations happen with no lock held; only the final install and the
    /// move of the pointer are done under [`unlock_into`]'s mutex.
    pub(crate) fn unlock_named(
        &self,
        typed: &str,
        passphrase: &str,
        stop_work: impl FnOnce(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        let Some(_attempt) = self.begin_named_attempt() else {
            return Err(VaultError::Busy);
        };
        let plan = self.plan_for(typed);
        // Read what every vault of the device keeps on disk BEFORE any derivation, whatever the name
        // matched, so the attempt's disk reads do not grow with the matches (decoys read nothing).
        let mut pre_read: Vec<_> = self
            .nodes()
            .map(|node| (node.slot, node.store.pre_read_headers()))
            .collect();
        let run = run_plan(
            &plan,
            |slot| {
                let Some(store) = self.store_of(slot) else {
                    return RealOutcome::NotThere;
                };
                let Some(at) = pre_read.iter().position(|(s, _)| *s == slot) else {
                    return RealOutcome::NotThere;
                };
                // A vault that cannot be read for now (open, busy) is "not there": the answer is
                // the same as for a name that matched nothing.
                let Ok(headers) = pre_read.swap_remove(at).1 else {
                    return RealOutcome::NotThere;
                };
                match store.derive_for_unlock(passphrase, headers) {
                    Ok(derived) => RealOutcome::Derived {
                        cost: derived.cost(),
                        opened: Some(derived),
                    },
                    // The passphrase did not open it: a derivation was made, at the cost every
                    // header has (`valid_kdf_config` allows no other), and nothing is held.
                    Err(failure) if failure.derived => RealOutcome::Derived {
                        cost: crate::vault::DeriveCost::DECOY,
                        opened: None,
                    },
                    Err(_) => RealOutcome::NotThere,
                }
            },
            |cost| {
                // A decoy that fails to run still counts as run; the result is nothing.
                let _ = derive_decoy(passphrase, cost);
            },
        );
        match run.winner {
            Some((slot, derived)) => self.unlock_into(slot, derived, stop_work),
            None => Err(VaultError::WrongPassphrase),
        }
    }

    /// Installs a key derived for `slot` and makes `slot` the current vault, when both the vault
    /// the screen is on and `slot`'s are at rest (or `slot` already is the screen's). Under the
    /// mutex a switch and an add also take, so **a key is only ever installed in the vault the
    /// screen is moving to, and at most one vault is open**. A refusal (`Busy`) opens nothing and
    /// drops the key (it is zeroized with the value). Order: stop the app's work for the old vault,
    /// lock it, install the new key, move the pointer; and if the old vault began something between
    /// the check and the install, the new vault is locked again and the pointer stays.
    pub(crate) fn unlock_into(
        &self,
        slot: SlotId,
        derived: crate::vault::DerivedUnlock,
        stop_work: impl FnOnce(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        self.open_into(slot, |store| store.install_unlock(derived), stop_work)
            .map(|(store, ())| store)
    }

    /// [`unlock_into`](Self::unlock_into) with what opens the vault given: an unlock's key, or a
    /// recovery's (#489). Same mutex, same order, same refusals.
    fn open_into<T>(
        &self,
        slot: SlotId,
        install: impl FnOnce(&VaultStore) -> Result<T, VaultError>,
        stop_work: impl FnOnce(),
    ) -> Result<(Arc<VaultStore>, T), VaultError> {
        let _changing = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        let Some(target) = self.nodes().position(|node| node.slot == slot) else {
            return Err(VaultError::Storage);
        };
        let from = self.current.load(Ordering::Acquire);
        let new = Arc::clone(&self.node_at(target).store);
        if target == from {
            let installed = install(&new)?;
            return Ok((new, installed));
        }
        let old = &self.node_at(from).store;
        if !old.is_at_rest() || !new.is_at_rest() {
            return Err(VaultError::Busy);
        }
        stop_work();
        old.lock();
        let installed = install(&new)?;
        if !old.is_at_rest() {
            new.lock();
            return Err(VaultError::Busy);
        }
        self.current.store(target, Ordering::Release);
        Ok((new, installed))
    }

    /// Opens the vault a typed username stands for with its recovery key and replaces its
    /// passphrase with `new_passphrase` (#489), as [`unlock_named`](Self::unlock_named) opens one
    /// with its passphrase: one attempt by name at a time (`Busy` before the name is looked up),
    /// every vault's headers read first whatever the name matched, then the key tried on the
    /// matched vault, or on a decoy when the name matched none or its vault cannot be read now
    /// (`recovery_decoy`: the same expansions and unwraps a wrong key makes), so **an unknown
    /// name, a vault that cannot be read and a wrong key are all `WrongRecoveryKey`**. A key typed
    /// wrongly (its check characters) is refused before the name is looked up, which says nothing
    /// about the name. On success the vault is the screen's and open; returns its store and
    /// whether the passphrase was replaced (`VaultStore::recover`).
    ///
    /// A refusal after the key opened the vault (`Busy`, the screen's vault or a transfer is not at
    /// rest) can come after the new passphrase is written: the vault is then locked again and
    /// opens with the new passphrase, which the person has just chosen.
    pub(crate) fn recover_named(
        &self,
        typed: &str,
        recovery_key: &str,
        new_passphrase: &str,
        stop_work: impl FnOnce(),
    ) -> Result<(Arc<VaultStore>, bool), VaultError> {
        let Some(_attempt) = self.begin_named_attempt() else {
            return Err(VaultError::Busy);
        };
        let key = crate::vault::decode_recovery_key(recovery_key)?;
        let plan = self.plan_for(typed);
        let mut pre_read: Vec<_> = self
            .nodes()
            .map(|node| (node.slot, node.store.pre_read_headers()))
            .collect();
        let run = run_plan(
            &plan,
            |slot| {
                let Some(store) = self.store_of(slot) else {
                    return RealOutcome::NotThere;
                };
                let Some(at) = pre_read.iter().position(|(s, _)| *s == slot) else {
                    return RealOutcome::NotThere;
                };
                let Ok(headers) = pre_read.swap_remove(at).1 else {
                    return RealOutcome::NotThere;
                };
                match store.derive_for_recovery(&key, headers) {
                    Ok(derived) => RealOutcome::Derived {
                        cost: crate::vault::DeriveCost::DECOY,
                        opened: Some(derived),
                    },
                    Err(failure) if failure.derived => RealOutcome::Derived {
                        cost: crate::vault::DeriveCost::DECOY,
                        opened: None,
                    },
                    Err(_) => RealOutcome::NotThere,
                }
            },
            // The recovery wrap has no cost setting (HKDF): the decoy is the same at any cost.
            |_cost| crate::vault::recovery_decoy(&key),
        );
        match run.winner {
            Some((slot, derived)) => self.open_into(
                slot,
                |store| store.install_recovery(derived, new_passphrase),
                stop_work,
            ),
            None => Err(VaultError::WrongRecoveryKey),
        }
    }

    /// Makes the screen's vault, which does not exist yet (the device's first, or a slot emptied by
    /// a set-aside), and gives it the username `name` (#489), so it is opened by the username the
    /// person chose and no longer by the default one. The order is that of an add (#562 review F5):
    /// **everything that can be refused is refused before anything is made** (a username that
    /// cannot be one, a registry that cannot be read, a username another vault holds), **then the
    /// vault, then its username**. A vault that exists is refused by `create` as ever, so this can
    /// never rename one. The name becomes durable before the vault in this slot goes live.
    fn create_named(
        &self,
        target: &Arc<VaultStore>,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
    ) -> Result<(), VaultError> {
        self.restore_named(target, name, true, &mut |before_commit| {
            target.create_before_commit(passphrase, initial_profile_name, now_ms, before_commit)
        })
    }

    fn slot_of_store(&self, target: &Arc<VaultStore>) -> Result<SlotId, VaultError> {
        self.nodes()
            .find(|node| Arc::ptr_eq(&node.store, target))
            .map(|node| node.slot)
            .ok_or(VaultError::NotFound)
    }

    fn registry_for_names(&self) -> Result<Registry, VaultError> {
        match Registry::load(&self.data_dir).map_err(registry_refusal)? {
            Some(registry) => Ok(registry),
            None => Registry::with_main(HashCost::DEVICE).map_err(registry_refusal),
        }
    }

    /// Check whether this exact empty destination can be given the requested username.
    fn check_first_name(&self, target: &Arc<VaultStore>, name: &str) -> Result<(), VaultError> {
        if !crate::vault_registry::name_is_valid(name) {
            return Err(VaultError::Invalid);
        }
        if self.registry_problem().is_some() {
            return Err(VaultError::Storage);
        }
        let slot = self.slot_of_store(target)?;
        self.registry_for_names()?
            .set_name(slot, Some(name))
            .map_err(registry_refusal)
    }

    /// The picker or confirmation may have been waiting while the registry changed. Revalidate the
    /// exact destination under the device lock and keep it held through the write. A first
    /// restore commits the name of its empty slot before the verified backup can go live.
    fn restore_named(
        &self,
        target: &Arc<VaultStore>,
        name: &str,
        first: bool,
        restore: &mut dyn FnMut(&mut BeforeVaultCommit<'_>) -> Result<(), VaultError>,
    ) -> Result<(), VaultError> {
        let _changing = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        let slot = self.slot_of_store(target)?;
        let outcome = Registry::with_lock(&self.data_dir, || {
            let mut registry = self.registry_for_names()?;
            if first {
                if !Arc::ptr_eq(self.current(), target) {
                    return Err(VaultError::Busy);
                }
                registry
                    .set_name(slot, Some(name))
                    .map_err(registry_refusal)?;
            } else if registry.slots_named(name).as_slice() != [slot] {
                return Err(VaultError::NotFound);
            }
            restore(&mut || {
                if first {
                    registry.save(&self.data_dir).map_err(registry_refusal)?;
                }
                Ok(())
            })
        })
        .map_err(registry_refusal)?;
        self.reload_registry();
        outcome
    }

    /// The vault a typed username stands for, before asking for confirmation.
    pub(crate) fn named_store(&self, typed: &str) -> Option<(SlotId, Arc<VaultStore>)> {
        let slot = *self.plan_for(typed).real.first()?;
        Some((slot, Arc::clone(self.store_of(slot)?)))
    }

    /// Rechecks the name through set-aside. If the registry write fails after moving the vault,
    /// repeat the confirmation on its empty slot to finish removing the name.
    fn set_aside_named(
        &self,
        target: &Arc<VaultStore>,
        name: &str,
        expected: [u8; 32],
    ) -> Result<(), VaultError> {
        let Some(_attempt) = self.begin_named_attempt() else {
            return Err(VaultError::Busy);
        };
        let _changing = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        let slot = self.slot_of_store(target)?;
        let outcome = Registry::with_lock(&self.data_dir, || {
            let mut registry = self.registry_for_names()?;
            if registry.slots_named(name).as_slice() != [slot] {
                return Err(VaultError::NotFound);
            }
            let default = registry.default_slot().ok_or(VaultError::Storage)?;
            if default == slot {
                return target.reset_confirmed(expected);
            }
            let fallback = if self.current_slot() == slot {
                Some(
                    self.nodes()
                        .position(|node| node.slot == default)
                        .ok_or(VaultError::Busy)?,
                )
            } else {
                None
            };
            registry.remove(slot).map_err(registry_refusal)?;
            let set_aside = target.reset_confirmed_slot(expected)?;
            if let Some(index) = fallback {
                self.current.store(index, Ordering::Release);
            }
            let saved = registry.save(&self.data_dir);
            if set_aside.moved {
                // The set-aside is durable, and the caller must finish its post-erase cleanup.
                Ok(())
            } else {
                saved.map_err(registry_refusal)
            }
        })
        .map_err(registry_refusal)?;
        self.reload_registry();
        outcome
    }

    /// Makes a new vault the owner will find by `name`, creates it with `passphrase` and its first
    /// person, and makes it the vault the screen is on (#357 4c). The order is the vault first, then
    /// its name (#562 review F5): **the vault is created in a slot folder of its own, and only then is
    /// its entry written under the device lock (`Registry::update`, which refuses a damaged or newer
    /// file untouched), the in-memory registry read again so the name finds the vault at once, the
    /// created store added to the list, and the screen moved.** If the vault cannot be created (a
    /// weak passphrase, no room) nothing was registered, so there is nothing to take out: a folder
    /// the attempt half made is left for `unregistered_slot_folders` to report. If the vault was made
    /// and its entry cannot be written (another window took the name's last place, no room, a crash
    /// in between), the vault is left made and locked and **unlisted**: "Find my other vaults" finds
    /// it with its passphrase. A name with no vault behind it can no longer happen, whatever fails.
    ///
    /// **An add needs an authenticated session** (SLOT-02): the screen's vault must be OPEN, which
    /// only its owner's passphrase did, so nobody holding a locked device can add vaults, move the
    /// screen to a new one, or learn from `AlreadyExists` how many vaults share a name. It is then
    /// **locked here, natively** (`stop_work` first, so what it was doing ends), because an add
    /// opens the new vault and must not leave two open. Everything that can be refused without
    /// touching anything (the inputs `create` would refuse, a name that cannot be a name, a registry
    /// that cannot be used, a name another vault already holds) is refused
    /// BEFORE the lock, so such a refusal leaves the vault open. A lock that does not hold (a key
    /// derivation or a transfer still running) adds nothing. What can only fail later (no room, a
    /// failed write, or another window taking the last place of a name in between) leaves the
    /// owner's vault locked: they unlock it again.
    ///
    /// One add or unlock by name runs at a time per device, so an add cannot overlap a guess. An add
    /// is not a guess and is not counted (the command refuses it while a wait is running). A name
    /// another vault already holds is `AlreadyExists`, a name that cannot be a name is `Invalid`,
    /// a locked screen is `Locked`, and a registry that cannot be read or written is `Storage`; the
    /// typed name is hashed (never stored) by the registry.
    // The command adds on a native confirmation (`add_vault_confirmed`); this plain add, which needs
    // the screen's vault open and shows no dialog, is the tests' way to exercise that authority.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn add_vault(
        &self,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
        stop_work: impl FnOnce(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        self.add_vault_as(
            AddAuthority::OpenVault,
            name,
            passphrase,
            initial_profile_name,
            now_ms,
            stop_work,
        )
    }

    /// [`VaultSlots::add_vault`] on the authority of a trusted NATIVE confirmation (`confirm`, which
    /// shows the OS dialog and says whether the person at the device agreed), so that **a new person
    /// can set up a vault from the lock screen**, and so that a page in an open vault cannot add
    /// one without a human click either (Ben's decision on #562, F2). The screen's vault may be
    /// locked or open; it is never opened, switched to or changed by the add (it is locked, as
    /// before, when it was open), and the new vault opens empty, the screen moving to it only after
    /// it exists.
    ///
    /// The order is: the refusals that need no registry state (the inputs `create` would refuse, a
    /// name that cannot be one) with no dialog; for an OPEN vault, the registry's refusals with their
    /// own words, still before any dialog; **then `confirm`** (refused: `Cancelled`, nothing written
    /// or locked); and, for a LOCKED screen only, the registry's refusals after it, all as the one
    /// `Invalid` (a full device, a name shared by as many vaults as the cap allows), so a page on a
    /// locked device learns nothing about the registry, not even from a person's click. Then, as
    /// always, the vault is created and its name written.
    pub(crate) fn add_vault_confirmed(
        &self,
        confirm: &mut dyn FnMut() -> bool,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
        stop_work: impl FnOnce(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        self.add_vault_as(
            AddAuthority::Confirmed(confirm),
            name,
            passphrase,
            initial_profile_name,
            now_ms,
            stop_work,
        )
    }

    /// The registry's refusals of an add that need its state: damaged or newer, and a name another
    /// vault already holds. There is no limit on how many vaults a device holds (Ben, 30 Nov).
    fn registry_has_room_for(&self, name: &str) -> Result<(), VaultError> {
        // Whatever the registry could not be read as at start is left exactly as it is.
        if self.registry_problem().is_some() {
            return Err(VaultError::Storage);
        }
        // Read from the file as it is now; another window adding the same name in between is only
        // found out by the write below.
        match Registry::load(&self.data_dir) {
            Ok(Some(registry)) => registry.name_has_room(name).map_err(registry_refusal)?,
            Ok(None) => {}
            Err(_) => return Err(VaultError::Storage),
        }
        Ok(())
    }

    fn add_vault_as(
        &self,
        mut authority: AddAuthority<'_>,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
        stop_work: impl FnOnce(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        let Some(_attempt) = self.begin_named_attempt() else {
            return Err(VaultError::Busy);
        };
        let locked = self.current().open_vault_id().is_none();
        // Without a native confirmation the authority is the authenticated session: the screen's
        // vault is open.
        if locked && matches!(authority, AddAuthority::OpenVault) {
            return Err(VaultError::Locked);
        }
        // A degraded (read-only) vault is repaired or backed up, not left locked behind a new one:
        // refused, as an import, a hand-over and a backup are, and before anything is locked.
        if !locked && self.current().is_open_in_recovery() {
            return Err(VaultError::RecoveryMode);
        }
        // A passphrase or name `create` would refuse registers nothing, and locks nothing; these
        // depend on what was typed alone, so they are refused before any dialog.
        crate::vault::check_new_vault_inputs(passphrase, initial_profile_name)?;
        if !crate::vault_registry::name_is_valid(name) {
            return Err(VaultError::Invalid);
        }
        // The registry's refusals keep their words, locked screen or open vault, and come before
        // any dialog: names are guessable, not secret (Ben, 30 Nov), so "that name is taken" tells
        // nobody what a guess would not, and the add is rate-limited by the command.
        self.registry_has_room_for(name)?;
        if let AddAuthority::Confirmed(confirm) = &mut authority {
            if !(*confirm)() {
                return Err(VaultError::Cancelled);
            }
        }
        // Lock the owner's vault first (a locked one stays as it is). If it does not hold,
        // nothing was added.
        stop_work();
        self.current().lock();
        if !self.current().is_at_rest() {
            return Err(VaultError::Busy);
        }
        // The vault FIRST, its name second (#562 review F5). A name that was written before the
        // vault could be left with no vault behind it (the create failing, the removal of the entry
        // failing too, or a crash between the two): typing it would be a silent wrong passphrase.
        // Made in this order, a name that cannot be written takes the new, still empty vault away
        // again (below), and only a crash between the two leaves a vault with no name (which
        // `unregistered_slot_folders` lists); never a name with no vault.
        let slot = SlotId::new_extra();
        let store = Self::new_store(&self.data_dir, &self.app_id, slot);
        store.create(passphrase, initial_profile_name, now_ms)?;
        // A vault exists from here on, listed or not (the command keeps the add's place taken).
        self.vaults_made.fetch_add(1, Ordering::AcqRel);
        #[cfg(test)]
        if tests::CRASH_AFTER_CREATE.with(std::cell::Cell::take) {
            // The app is killed here: the vault is on disk, the registry has not heard of it.
            return Err(VaultError::Storage);
        }
        // Listed now, under the device lock; `add_recovered` is the same checks as `add_extra` (the
        // name, its cap, the device's cap) for a slot that already exists. Refused, or failing to
        // write (another window took the name's last place, no room), it locks the new vault again,
        // removes it (#562: the shipped app could never reach a vault with no name) and says so.
        if let Err(error) = Registry::update(
            &self.data_dir,
            || Registry::with_main(HashCost::DEVICE),
            |registry| {
                #[cfg(test)]
                if tests::FAIL_NAME_WRITE.with(std::cell::Cell::take) {
                    return Err(RegistryError::Io);
                }
                registry.add_recovered(slot, name)
            },
        ) {
            store.lock();
            self.remove_unnamed_new_vault(slot);
            return Err(registry_refusal(error));
        }
        self.reload_registry();
        let store = Arc::clone(self.add_slot_with(slot, || store));
        let _changing = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        let target = self
            .nodes()
            .position(|node| node.slot == slot)
            .ok_or(VaultError::Storage)?;
        let from = self.current.load(Ordering::Acquire);
        if !self.node_at(from).store.is_at_rest() {
            // The old vault (locked above) was opened again while the new one was being made. The
            // new vault exists and is registered; it is locked again, and the screen stays where
            // it was.
            store.lock();
            return Err(VaultError::Busy);
        }
        self.current.store(target, Ordering::Release);
        Ok(store)
    }

    /// Looks for vaults on this device that the registry does not list and opens none of them: it
    /// tries `passphrase` on each unlisted slot folder (#357 4c-2), one derivation each, one after
    /// another, reading only the vault's header files (`VaultStore::passphrase_opens_read_only`), so
    /// **a vault it finds is left byte for byte as it was**: no history entry, no format upgrade, no
    /// cleanup, no lock file (#562 review F4). This is the owner's deliberate "Find my other vaults":
    /// after a registry that could not be read, or a vault whose creation was interrupted. It writes
    /// nothing (see [`VaultSlots::register_found`]).
    ///
    /// `before_try` runs before each derivation and may refuse it (the device counter is waiting:
    /// the search stops there and hands back what it had found); `after_try` hears how each went, so the
    /// caller counts every one on the device-wide counter and the search is no way round it. A
    /// folder with no vault in it is reported as empty and costs nothing. Only an unreadable
    /// (`Damaged`) or absent registry is searched past: a newer one (`Unsupported`) or one that
    /// cannot be read at all (`Io`) is refused as `Storage` and left alone.
    pub(crate) fn find_unlisted_vaults(
        &self,
        passphrase: &str,
        mut before_try: impl FnMut() -> Result<(), u64>,
        mut after_try: impl FnMut(crate::throttle::Outcome),
    ) -> Result<FoundVaults, FindError> {
        let Some(_attempt) = self.begin_named_attempt() else {
            return Err(FindError::Vault(VaultError::Busy));
        };
        let mut found = FoundVaults::default();
        let stopped = self.search_unlisted(passphrase, &mut found, &mut before_try, &mut after_try);
        // What was opened is remembered even when the search stopped part-way (a wait, or the vault
        // on the screen began something): those were counted tries, and the owner need not repeat them.
        let mut remembered = self.found.lock().unwrap_or_else(|p| p.into_inner());
        for slot in &found.found {
            if !remembered.contains(slot) {
                remembered.push(*slot);
            }
        }
        drop(remembered);
        match stopped {
            Ok(()) => Ok(found),
            Err(FindError::Wait { left, .. }) => Err(FindError::Wait { left, found }),
            Err(other) => Err(other),
        }
    }

    /// The loop of [`VaultSlots::find_unlisted_vaults`], filling `found` as it goes. The vault on
    /// the screen must be at rest before every derivation, not only the first: a plain unlock of it
    /// during the search would leave two vaults open together (#462 review).
    fn search_unlisted(
        &self,
        passphrase: &str,
        found: &mut FoundVaults,
        before_try: &mut impl FnMut() -> Result<(), u64>,
        after_try: &mut impl FnMut(crate::throttle::Outcome),
    ) -> Result<(), FindError> {
        if !self.current().is_at_rest() {
            return Err(FindError::Vault(VaultError::Busy));
        }
        for slot in self.unlisted_slots().map_err(FindError::Vault)? {
            if !slot_store_root(&self.data_dir, slot).exists() {
                found.empty += 1;
                continue;
            }
            // Before the try is counted, so a stop here leaves no count open.
            if !self.current().is_at_rest() {
                return Err(FindError::Vault(VaultError::Busy));
            }
            before_try().map_err(|left| FindError::Wait {
                left,
                found: FoundVaults::default(),
            })?;
            // A bare store, with no notification ledger: nothing of this vault is read but its
            // header files.
            let store = VaultStore::new(slot_store_root(&self.data_dir, slot));
            // Read-only (#562 review F4): the search looks at a vault the owner has not taken back
            // yet and must leave it as it was, not write its history or upgrade its format.
            match store.passphrase_opens_read_only(passphrase) {
                Ok(()) => {
                    after_try(crate::throttle::Outcome::Right);
                    found.found.push(slot);
                }
                Err(VaultError::WrongPassphrase) => {
                    after_try(crate::throttle::Outcome::Wrong);
                    found.not_opened += 1;
                }
                Err(_) => {
                    after_try(crate::throttle::Outcome::Neither);
                    found.not_opened += 1;
                }
            }
        }
        Ok(())
    }

    /// The extra slot folders on disk that the registry the device would use does not list. A
    /// registry that cannot be read is taken as listing nothing, and one that is newer or cannot
    /// be read at all refuses (`Storage`): nothing is guessed about what it holds.
    fn unlisted_slots(&self) -> Result<Vec<SlotId>, VaultError> {
        let registry = match self.registry_problem() {
            None => Registry::load(&self.data_dir)
                .map_err(registry_refusal)?
                .unwrap_or_else(|| {
                    Registry::new(HashCost::DEVICE).expect("the device cost is acceptable")
                }),
            Some(RegistryError::Damaged) => {
                Registry::new(HashCost::DEVICE).expect("the device cost is acceptable")
            }
            Some(_) => return Err(VaultError::Storage),
        };
        let folders = unregistered_slot_folders(&self.data_dir, &registry)
            .map_err(|_| VaultError::Storage)?;
        Ok(folders
            .iter()
            .filter_map(|path| path.file_name()?.to_str().and_then(SlotId::parse))
            .collect())
    }

    /// Lists vaults [`VaultSlots::find_unlisted_vaults`] found, each under the name the owner now
    /// gives it, so they are found by name again (#357 4c-2). Under the device lock, all or none: a
    /// registry that could not be read is first **set aside, never deleted** (it stays beside the
    /// new one as `vaults.v1.damaged-<seconds>-<id>`), then a registry with Main as the default and
    /// these vaults is written, the in-memory registry is read again and each vault gets its store.
    /// Every slot must be a folder a search opened (and could list), once; a name that cannot be one, or
    /// that another vault already has, refuses the whole call with the registry as it was. It
    /// opens nothing: the owner unlocks a recovered vault by its name like any other.
    pub(crate) fn register_found(&self, named: &[(SlotId, String)]) -> Result<(), VaultError> {
        let Some(_attempt) = self.begin_named_attempt() else {
            return Err(VaultError::Busy);
        };
        if !self.current().is_at_rest() {
            return Err(VaultError::Busy);
        }
        let listable = self.unlisted_slots()?;
        let opened = self.found.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let mut seen = Vec::new();
        for (slot, _) in named {
            // A folder a search opened with a passphrase, that still holds a vault, and once only.
            if !listable.contains(slot)
                || !opened.contains(slot)
                || !slot_store_root(&self.data_dir, *slot).exists()
                || seen.contains(slot)
            {
                return Err(VaultError::Invalid);
            }
            seen.push(*slot);
        }
        if named.is_empty() {
            return Err(VaultError::Invalid);
        }
        if self.registry_problem() == Some(RegistryError::Damaged) {
            // The new registry will hold only Main and these vaults, so a scratch registry says
            // now whether every name would be accepted: a refusal must not leave the unreadable
            // file moved aside with nothing written in its place.
            let mut scratch =
                Registry::new(HashCost::DEVICE).expect("the device cost is acceptable");
            for (slot, name) in named {
                scratch
                    .add_recovered(*slot, name)
                    .map_err(registry_refusal)?;
            }
            match set_aside_damaged(&self.data_dir) {
                // Another writer repaired it meanwhile: it is read as it now is.
                Ok(_) | Err(RegistryError::NotDamaged) => {}
                Err(_) => return Err(VaultError::Storage),
            }
        }
        write_found(&self.data_dir, named).map_err(registry_refusal)?;
        *self
            .registry_problem
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = None;
        self.reload_registry();
        self.found
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|slot| !named.iter().any(|(listed, _)| listed == slot));
        for (slot, _) in named {
            self.add_slot(*slot);
        }
        Ok(())
    }

    /// Reads the registry again from disk, so that what was just written (or taken out) is what a
    /// typed name is matched against from now on. A registry that cannot be read leaves the one in
    /// memory as it is.
    fn reload_registry(&self) {
        if let Ok(Some(registry)) = Registry::load(&self.data_dir) {
            *self.registry.lock().unwrap_or_else(|p| p.into_inner()) = registry;
        }
    }

    /// Moves the screen back to the registry's default vault after a lock (Ben's Q2: a locked
    /// screen starts on the default), running `stop_work` first if it moves. Nothing happens when it
    /// is already there, or the default is not a slot this device has. A refusal leaves it where it
    /// was, and the next lock tries again.
    pub(crate) fn return_to_default(&self, stop_work: impl FnOnce()) {
        let default = self
            .registry
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .default_slot();
        if let Some(default) = default.filter(|slot| *slot != self.current_slot()) {
            let _ = self.switch(default, stop_work);
        }
    }

    /// One tick of the document worker, on the current store (see [`VaultStore::document_tick`]).
    /// `false` once the collection has been stopped for good.
    pub(crate) fn tick_documents(&self) -> bool {
        self.current().document_tick()
    }

    /// Starts the app's one document worker (desktop): a thread that ticks the current store once a
    /// second, holding the source only weakly, until the collection is stopped at exit.
    #[cfg(desktop)]
    pub(crate) fn start_document_collection(self: &Arc<Self>) -> std::io::Result<()> {
        let weak = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("document-checks".into())
            .spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Some(slots) = weak.upgrade() else {
                    break;
                };
                if !slots.tick_documents() {
                    break;
                }
            })
            .map(|_| ())
    }
}

/// What a search for unlisted vaults found (#357 4c-2).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FoundVaults {
    /// The slots whose folders the passphrase opened, in folder order.
    pub found: Vec<SlotId>,
    /// Folders holding a vault the passphrase did not open (they stay on disk, untouched).
    pub not_opened: usize,
    /// Folders with no vault in them (an interrupted creation); never deleted by the app.
    pub empty: usize,
}

/// Why a search for unlisted vaults stopped.
#[derive(Debug)]
pub(crate) enum FindError {
    /// The device counter is waiting `left` milliseconds. `found` is what the search had opened
    /// before it stopped (each a counted try), so the screen need not make them again.
    Wait {
        left: u64,
        found: FoundVaults,
    },
    Vault(VaultError),
}

/// Lists the vaults a search found, under the device lock. Each folder is looked for again under
/// that lock: a cleanup that removed an unnamed new vault (`remove_unnamed_new_vault`) holds the
/// same lock while it removes the folder, so a slot is never listed after its folder was taken away.
fn write_found(
    data_dir: &std::path::Path,
    named: &[(SlotId, String)],
) -> Result<(), RegistryError> {
    Registry::update(
        data_dir,
        || Registry::with_main(HashCost::DEVICE),
        |registry| {
            for (slot, name) in named {
                if !slot_store_root(data_dir, *slot).exists() {
                    return Err(RegistryError::Io);
                }
                registry.add_recovered(*slot, name)?;
            }
            Ok(())
        },
    )
}

/// What a registry refusal is to the app: the owner's own mistakes keep their words, and everything
/// about the file (damaged, newer, unreadable) is the one storage refusal, never named.
fn registry_refusal(error: RegistryError) -> VaultError {
    match error {
        RegistryError::Name(_) => VaultError::Invalid,
        RegistryError::NameTaken => VaultError::AlreadyExists,
        _ => VaultError::Storage,
    }
}

impl VaultSource for VaultSlots {
    fn current(&self) -> &Arc<VaultStore> {
        &self.node_at(self.current.load(Ordering::Acquire)).store
    }

    fn all(&self) -> Vec<Arc<VaultStore>> {
        self.nodes().map(|node| Arc::clone(&node.store)).collect()
    }

    fn may_hold_unlisted(&self) -> bool {
        self.unlisted_slots()
            .map_or(true, |unlisted| !unlisted.is_empty())
    }

    fn return_to_default(&self, stop_work: &mut dyn FnMut()) {
        VaultSlots::return_to_default(self, stop_work);
    }

    fn unlock_named(
        &self,
        name: &str,
        passphrase: &str,
        stop_work: &mut dyn FnMut(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        VaultSlots::unlock_named(self, name, passphrase, stop_work)
    }

    fn recover_named(
        &self,
        name: &str,
        recovery_key: &str,
        new_passphrase: &str,
        stop_work: &mut dyn FnMut(),
    ) -> Result<(Arc<VaultStore>, bool), VaultError> {
        VaultSlots::recover_named(self, name, recovery_key, new_passphrase, stop_work)
    }

    fn named_store(&self, name: &str) -> Option<(SlotId, Arc<VaultStore>)> {
        VaultSlots::named_store(self, name)
    }

    fn set_aside_named(
        &self,
        target: &Arc<VaultStore>,
        name: &str,
        expected: [u8; 32],
    ) -> Result<(), VaultError> {
        VaultSlots::set_aside_named(self, target, name, expected)
    }

    fn vaults_folder(&self) -> Option<std::path::PathBuf> {
        Some(self.data_dir.clone())
    }

    fn check_first_name(&self, target: &Arc<VaultStore>, name: &str) -> Result<(), VaultError> {
        VaultSlots::check_first_name(self, target, name)
    }

    fn restore_named(
        &self,
        target: &Arc<VaultStore>,
        name: &str,
        first: bool,
        restore: &mut dyn FnMut(&mut BeforeVaultCommit<'_>) -> Result<(), VaultError>,
    ) -> Result<(), VaultError> {
        VaultSlots::restore_named(self, target, name, first, restore)
    }

    fn find_unlisted_vaults(
        &self,
        passphrase: &str,
        before_try: &mut dyn FnMut() -> Result<(), u64>,
        after_try: &mut dyn FnMut(crate::throttle::Outcome),
    ) -> Result<FoundVaults, FindError> {
        VaultSlots::find_unlisted_vaults(self, passphrase, before_try, after_try)
    }

    fn register_found(&self, named: &[(SlotId, String)]) -> Result<(), VaultError> {
        VaultSlots::register_found(self, named)
    }

    fn add_vault_confirmed(
        &self,
        confirm: &mut dyn FnMut() -> bool,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
        stop_work: &mut dyn FnMut(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        VaultSlots::add_vault_confirmed(
            self,
            confirm,
            name,
            passphrase,
            initial_profile_name,
            now_ms,
            stop_work,
        )
    }

    fn create_named(
        &self,
        target: &Arc<VaultStore>,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
    ) -> Result<(), VaultError> {
        VaultSlots::create_named(self, target, name, passphrase, initial_profile_name, now_ms)
    }

    fn unlisted_vault_exists(&self) -> bool {
        VaultSlots::unlisted_vault_count(self) > 0
    }

    fn vaults_made(&self) -> usize {
        self.vaults_made.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::VaultStatus;
    use crate::vault_registry::{HashCost, FILE_NAME};
    use std::cell::Cell;
    use std::fs;
    use std::path::Path;

    use uuid::Uuid;

    const PASSWORD: &str = "river-azimuth-cobalt-sparrow-934";

    fn slots_in(dir: &Path) -> VaultSlots {
        VaultSlots::open(dir.to_path_buf(), "FAKE.app".into())
    }

    /// A device whose registry lists Main and two more vaults, the last one the default.
    fn three_vault_device(dir: &Path) -> (SlotId, SlotId) {
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let second = registry.add_extra("Second").unwrap();
        let third = registry.add_extra("Third").unwrap();
        registry.set_default(third).unwrap();
        registry.save(dir).unwrap();
        (second, third)
    }

    fn make_vault(slots: &VaultSlots, slot: SlotId) {
        let store = slots.store_of(slot).unwrap();
        store.create(PASSWORD, "FAKE Person", 1).unwrap();
        store.lock();
    }

    #[test]
    fn given_a_vault_folder_the_registry_does_not_list_then_a_locked_share_has_no_only_vault() {
        use crate::inbox_receipt::{lock_screen_of, LockScreen};
        use crate::vault_source::StoreHandle;
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        let handle = StoreHandle::from_source(Arc::new(slots));
        assert!(matches!(lock_screen_of(&handle), LockScreen::OnlyVault(_)));
        // What a crashed add leaves: a second vault's folder that no registry names.
        let stray = SlotId::Extra(Uuid::from_u128(7));
        fs::create_dir_all(slot_home(temp.path(), stray)).unwrap();
        assert_eq!(handle.all().len(), 1);
        assert_eq!(lock_screen_of(&handle), LockScreen::NotSingle);
    }

    #[test]
    fn given_no_registry_file_when_opened_then_main_alone_is_the_slot_and_nothing_is_written() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        assert_eq!(slots.slots(), vec![SlotId::Main]);
        assert_eq!(slots.current_slot(), SlotId::Main);
        assert!(slots.registry_problem().is_none());
        assert_eq!(slots.all().len(), 1);
        // A one-vault device is byte for byte what it was: no registry, no lock file, no folders.
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        // Main's ledger is where it has always been.
        assert_eq!(
            slots.current().notifications_ledger_path().unwrap(),
            temp.path()
                .join("vault-home")
                .join("document-notifications-v1.json")
        );
    }

    #[test]
    fn given_a_registry_with_three_vaults_when_opened_then_each_has_a_store_and_a_ledger_of_its_own(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        assert_eq!(slots.slots(), vec![SlotId::Main, second, third]);
        // The screen starts on the registry's default.
        assert_eq!(slots.current_slot(), third);
        assert!(Arc::ptr_eq(slots.current(), slots.store_of(third).unwrap()));
        let mut ledgers = Vec::new();
        for slot in slots.slots() {
            let ledger = slots
                .store_of(slot)
                .unwrap()
                .notifications_ledger_path()
                .unwrap();
            assert_eq!(
                ledger,
                slot_home(temp.path(), slot).join(NOTIFICATIONS_FILE)
            );
            ledgers.push(ledger);
        }
        ledgers.sort();
        ledgers.dedup();
        assert_eq!(ledgers.len(), 3, "no two vaults share a ledger");
    }

    #[test]
    fn given_a_registry_without_main_when_opened_then_main_is_not_added_back() {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::new(HashCost::TEST).unwrap();
        let only = registry.add_extra("Only").unwrap();
        registry.save(temp.path()).unwrap();
        let slots = slots_in(temp.path());
        // The owner set Main's vault aside: it is not offered again as an unnamed default.
        assert_eq!(slots.slots(), vec![only]);
        assert_eq!(slots.current_slot(), only);
        assert!(slots.store_of(SlotId::Main).is_none());
    }

    #[test]
    fn given_a_session_mutex_poisoned_by_a_panic_when_asked_if_at_rest_then_it_reads_the_session() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        let store = slots.current();
        store.test_poison_session();
        // No session was open when the holder panicked: at rest, not "busy" for ever.
        assert!(store.is_at_rest());
    }

    #[test]
    fn given_a_damaged_registry_when_opened_then_main_opens_and_the_file_is_left_alone() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join(FILE_NAME), b"scribble").unwrap();
        let slots = slots_in(temp.path());
        assert_eq!(slots.slots(), vec![SlotId::Main]);
        assert_eq!(slots.registry_problem(), Some(RegistryError::Damaged));
        assert_eq!(fs::read(temp.path().join(FILE_NAME)).unwrap(), b"scribble");
    }

    #[test]
    fn given_two_vaults_when_switched_at_rest_then_commands_reach_the_other_and_work_is_stopped_once(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        make_vault(&slots, second);
        // Start on Main (the third vault, the default, has nothing made yet and is at rest too).
        slots.switch(SlotId::Main, || {}).unwrap();
        let stopped = Cell::new(0);
        slots
            .switch(second, || stopped.set(stopped.get() + 1))
            .unwrap();
        assert_eq!(stopped.get(), 1);
        assert_eq!(slots.current_slot(), second);
        assert!(Arc::ptr_eq(
            slots.current(),
            slots.store_of(second).unwrap()
        ));
        // Switching to where it already is does nothing, and stops nothing.
        slots
            .switch(second, || stopped.set(stopped.get() + 1))
            .unwrap();
        assert_eq!(stopped.get(), 1);
        // The old vault is locked and the new one unlocks with its own passphrase.
        assert!(matches!(
            slots.store_of(SlotId::Main).unwrap().status(),
            Ok(VaultStatus::Locked)
        ));
        slots.current().unlock(PASSWORD).unwrap();
        assert!(matches!(
            slots.current().status(),
            Ok(VaultStatus::Unlocked)
        ));
    }

    #[test]
    fn given_a_vault_that_is_open_when_a_switch_is_asked_then_it_is_refused_and_nothing_changes() {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        make_vault(&slots, second);
        slots.switch(SlotId::Main, || {}).unwrap();
        let ran = Cell::new(false);

        // The current vault is open.
        slots.current().unlock(PASSWORD).unwrap();
        assert_eq!(
            slots.switch(second, || ran.set(true)),
            Err(SwitchError::NotAtRest)
        );
        assert!(!ran.get(), "a refused switch stops nothing");
        assert_eq!(slots.current_slot(), SlotId::Main);
        assert!(matches!(
            slots.current().status(),
            Ok(VaultStatus::Unlocked)
        ));
        slots.current().lock();

        // The vault asked for is open (it should not be, but a switch must not make two).
        slots.store_of(second).unwrap().unlock(PASSWORD).unwrap();
        assert_eq!(
            slots.switch(second, || ran.set(true)),
            Err(SwitchError::NotAtRest)
        );
        assert!(!ran.get());
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_an_unknown_slot_when_a_switch_is_asked_then_it_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        let stranger = SlotId::Extra(uuid::Uuid::new_v4());
        assert_eq!(slots.switch(stranger, || {}), Err(SwitchError::UnknownSlot));
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_a_key_being_derived_when_a_switch_is_asked_then_it_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        slots.switch(SlotId::Main, || {}).unwrap();
        slots.current().test_hold_kdf(|| {
            assert_eq!(slots.switch(second, || {}), Err(SwitchError::NotAtRest));
        });
        assert_eq!(slots.switch(second, || {}), Ok(()));
    }

    #[test]
    fn given_a_new_slot_when_added_then_it_has_its_own_store_ledger_and_automatic_checks_off() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        let new = SlotId::Extra(uuid::Uuid::new_v4());
        let store = Arc::clone(slots.add_slot(new));
        assert_eq!(slots.slots(), vec![SlotId::Main, new]);
        assert_eq!(slots.all().len(), 2);
        assert_eq!(
            store.notifications_ledger_path().unwrap(),
            slot_home(temp.path(), new).join(NOTIFICATIONS_FILE)
        );
        assert!(!store.automatic_collection_allowed());
        assert!(!slots.current().automatic_collection_allowed());
        // Adding it again returns the same store and adds nothing.
        assert!(Arc::ptr_eq(slots.add_slot(new), &store));
        assert_eq!(slots.all().len(), 2);
        // Adding a slot does not move the screen.
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_the_document_worker_when_a_switch_happens_then_it_ticks_the_new_vault_and_never_stops()
    {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        slots.switch(SlotId::Main, || {}).unwrap();
        assert!(slots.tick_documents());
        slots.switch(second, || {}).unwrap();
        // The old vault's collection was cancelled by its lock, not stopped for good.
        assert!(slots.store_of(SlotId::Main).unwrap().document_tick());
        assert!(slots.tick_documents());
        // At exit every store's collection is stopped and the worker ends.
        for store in slots.all() {
            store.stop_document_collection();
        }
        assert!(!slots.tick_documents());
    }

    #[test]
    fn given_two_vaults_when_one_locks_or_the_screen_switches_then_only_the_old_ones_resume_state_is_dropped(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        slots.switch(SlotId::Main, || {}).unwrap();
        let (a, b) = (
            Arc::clone(slots.store_of(SlotId::Main).unwrap()),
            Arc::clone(slots.store_of(second).unwrap()),
        );
        a.test_hold_resume_cache();
        b.test_hold_resume_cache();
        assert!(a.test_has_resume_cache() && b.test_has_resume_cache());
        // A lock of A drops A's cache and leaves B's alone.
        a.lock();
        assert!(!a.test_has_resume_cache());
        assert!(b.test_has_resume_cache());
        // A switch from A to B (A's lock) drops A's cache and leaves B's own where it was.
        a.test_hold_resume_cache();
        slots.switch(second, || {}).unwrap();
        assert!(
            !a.test_has_resume_cache(),
            "the old vault's cache is gone at the switch"
        );
        assert!(b.test_has_resume_cache());
        // Not covered here: that a cycle binds its cache to its own vault id (`ResumeCache::bind`,
        // tested in document_collection_pickup) and that the worker ticks the store that is current
        // (`document_tick`, above). The Windows tick itself runs only on Windows.
    }

    const OTHER_PASSWORD: &str = "lantern-orbit-willow-cascade-572";

    /// Makes a vault in `slot` with its own passphrase and locks it.
    fn make_vault_with(slots: &VaultSlots, slot: SlotId, passphrase: &str) {
        let store = slots.store_of(slot).unwrap();
        store.create(passphrase, "FAKE Person", 1).unwrap();
        store.lock();
    }

    fn reset_counters() {
        crate::vault::DERIVATIONS.with(|count| count.set(0));
        crate::vault::HEADER_READS.with(|count| count.set(0));
    }

    fn counters() -> (usize, usize) {
        (
            crate::vault::DERIVATIONS.with(Cell::get),
            crate::vault::HEADER_READS.with(Cell::get),
        )
    }

    fn open_vaults(slots: &VaultSlots) -> Vec<SlotId> {
        slots
            .slots()
            .into_iter()
            .filter(|slot| {
                !slots.store_of(*slot).unwrap().is_at_rest()
                    && matches!(
                        slots.store_of(*slot).unwrap().status(),
                        Ok(VaultStatus::Unlocked)
                    )
            })
            .collect()
    }

    #[test]
    fn given_two_vaults_with_different_passphrases_when_unlocked_by_name_then_the_right_one_opens()
    {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        // The screen starts on the default (the third vault, none made yet).
        assert_eq!(slots.current_slot(), third);
        let stopped = Cell::new(0);

        reset_counters();
        let opened = slots
            .unlock_named("  SECOND ", OTHER_PASSWORD, || {
                stopped.set(stopped.get() + 1)
            })
            .unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(second).unwrap()));
        assert_eq!(slots.current_slot(), second);
        assert_eq!(open_vaults(&slots), vec![second]);
        assert_eq!(stopped.get(), 1, "the old vault's work was stopped once");
        // One derivation, whatever the name matched; every vault's header files were read once,
        // before any derivation.
        assert_eq!(counters(), (ONE_DERIVATION, 3));
    }

    /// Every named attempt makes one derivation: the vault's, or a decoy (unique names).
    const ONE_DERIVATION: usize = 1;

    #[test]
    fn given_a_wrong_passphrase_or_an_unknown_name_when_unlocked_by_name_then_the_work_and_the_answer_are_the_same(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        let before = slots.current_slot();
        for (name, passphrase) in [
            ("second", "a wrong passphrase 3318"),
            ("nobody", OTHER_PASSWORD),
            ("nobody", "a wrong passphrase 3318"),
            // A name whose vault was never made ("Third" is registered, its folder is empty).
            ("third", OTHER_PASSWORD),
        ] {
            reset_counters();
            let outcome = slots.unlock_named(name, passphrase, || {});
            assert!(
                matches!(outcome, Err(VaultError::WrongPassphrase)),
                "{name}"
            );
            assert_eq!(counters(), (ONE_DERIVATION, 3), "{name} with {passphrase}");
            assert!(open_vaults(&slots).is_empty());
            assert_eq!(slots.current_slot(), before);
        }
    }

    #[test]
    fn given_an_unknown_name_and_names_of_vaults_when_unlocked_then_derivations_and_header_reads_are_equal(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let sam = registry.add_extra("Sam").unwrap();
        let lone = registry.add_extra("Lone").unwrap();
        registry.save(temp.path()).unwrap();
        let slots = slots_in(temp.path());
        make_vault_with(&slots, sam, OTHER_PASSWORD);
        make_vault_with(&slots, lone, "orchard-tundra-violin-meadow-215");
        let mut seen = Vec::new();
        // An unknown name, "Lone", "SAM" and "Main" (Main's vault was never made here: it reads as
        // unknown, as it must); each with a wrong passphrase so nothing opens or moves.
        for name in ["Nobody", "Lone", "SAM", "Main"] {
            reset_counters();
            assert!(slots
                .unlock_named(name, "wrong 99887766 passphrase", || {})
                .is_err());
            seen.push(counters());
        }
        assert_eq!(seen, vec![(ONE_DERIVATION, 3); 4]);
        // The passphrase of the named vault opens THAT one.
        let opened = slots.unlock_named("sam", OTHER_PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(sam).unwrap()));
    }

    #[test]
    fn given_an_older_registry_with_a_shared_name_when_opened_then_it_is_healed_on_disk_and_the_vault_taken_out_is_found_named_and_unlocked(
    ) {
        use crate::vault_registry::Registry as R;
        let temp = tempfile::tempdir().unwrap();
        let mut older = Registry::with_main(HashCost::TEST).unwrap();
        let first = older.add_extra("Sam").unwrap();
        // What an earlier version allowed: a second vault with the same name.
        let twin = older.push_named_without_checking("Sam");
        older.save(temp.path()).unwrap();
        for (slot, passphrase) in [(first, PASSWORD), (twin, OTHER_PASSWORD)] {
            let store = VaultSlots::new_store(temp.path(), "FAKE.app", slot);
            store.create(passphrase, "FAKE Person", 1).unwrap();
            store.lock();
        }
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        assert_eq!(R::from_bytes(&before).unwrap().len(), 3);

        let slots = slots_in(temp.path());
        // Healed and written back once: the oldest keeps "Sam", the twin is out of the registry, Main
        // is named; the file on disk says so, and nothing of the twin's folder was touched.
        assert_eq!(slots.slots(), vec![SlotId::Main, first]);
        let after = fs::read(temp.path().join("vaults.v1")).unwrap();
        assert_ne!(after, before);
        assert_eq!(R::from_bytes(&after).unwrap().len(), 2);
        assert!(slot_store_root(temp.path(), twin).exists());

        // The oldest's own passphrase opens it by the shared name, as in any unique-name registry.
        let opened = slots.unlock_named("SAM", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(first).unwrap()));
        opened.lock();
        // The twin cannot be reached by that name.
        assert!(matches!(
            slots.unlock_named("sam", OTHER_PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));

        // The owner's "Find my other vaults" finds it by its passphrase, names it under a free name
        // (the shared one is taken), and then it unlocks by that name.
        let (result, _) = find(&slots, OTHER_PASSWORD);
        assert_eq!(result.unwrap().found, vec![twin]);
        assert!(matches!(
            slots.register_found(&[(twin, "Sam".into())]),
            Err(VaultError::AlreadyExists)
        ));
        slots
            .register_found(&[(twin, "Sam at the farm".into())])
            .unwrap();
        let opened = slots
            .unlock_named("sam at the FARM", OTHER_PASSWORD, || {})
            .unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(twin).unwrap()));
    }

    #[test]
    fn given_a_named_attempt_in_flight_when_another_comes_then_it_is_busy_whatever_the_name() {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        let held = slots.begin_named_attempt().expect("the device is free");
        assert!(
            slots.begin_named_attempt().is_none(),
            "one attempt at a time"
        );
        reset_counters();
        // A name that exists, one that does not, with the right and with a wrong passphrase: the
        // same answer, so an overlapping attempt tells no name apart.
        for (name, passphrase) in [
            ("second", OTHER_PASSWORD),
            ("second", "a wrong passphrase 3318"),
            ("nobody", OTHER_PASSWORD),
            ("nobody", "a wrong passphrase 3318"),
            ("", PASSWORD),
        ] {
            assert!(
                matches!(
                    slots.unlock_named(name, passphrase, || {}),
                    Err(VaultError::Busy)
                ),
                "{name:?} with {passphrase}"
            );
        }
        assert_eq!(
            counters(),
            (0, 0),
            "a refused attempt reads and derives nothing"
        );
        assert!(open_vaults(&slots).is_empty());
        // Once the first is over the device is free again, and the answers are the usual ones.
        drop(held);
        assert!(matches!(
            slots.unlock_named("nobody", "a wrong passphrase 3318", || {}),
            Err(VaultError::WrongPassphrase)
        ));
        assert!(slots.unlock_named("second", OTHER_PASSWORD, || {}).is_ok());
    }

    #[test]
    fn given_an_attempt_that_ends_by_any_path_when_another_comes_then_the_device_is_free() {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, second, OTHER_PASSWORD);
        // A refused one, a successful one, and then another.
        assert!(slots
            .unlock_named("second", "wrong 1234 passphrase", || {})
            .is_err());
        assert!(slots.begin_named_attempt().is_some());
        assert!(slots.unlock_named("second", OTHER_PASSWORD, || {}).is_ok());
        assert!(slots.begin_named_attempt().is_some());
        // A panic while it is held releases it too.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = slots.begin_named_attempt().unwrap();
            panic!("FAKE: an attempt that panics");
        }));
        assert!(slots.begin_named_attempt().is_some());
    }

    #[test]
    fn given_a_matched_vault_that_cannot_be_read_now_when_unlocked_by_name_then_it_is_wrong_passphrase_like_an_unknown_name(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, second, OTHER_PASSWORD);
        // Another derivation is running on the vault the name matches (even with the right
        // passphrase): not `Busy`, which would tell the name exists.
        let held = slots.store_of(second).unwrap().hold_kdf_work_for_test();
        let existing = slots.unlock_named("second", OTHER_PASSWORD, || {});
        let unknown = slots.unlock_named("nobody", OTHER_PASSWORD, || {});
        assert!(matches!(existing, Err(VaultError::WrongPassphrase)));
        assert!(matches!(unknown, Err(VaultError::WrongPassphrase)));
        assert!(open_vaults(&slots).is_empty());
        drop(held);
        assert!(slots.unlock_named("second", OTHER_PASSWORD, || {}).is_ok());
    }

    #[test]
    fn given_the_vault_the_name_matches_is_the_open_one_when_unlocked_by_name_then_it_is_wrong_passphrase_like_an_unknown_name(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        slots.current().unlock(PASSWORD).unwrap();
        // The empty name is the default vault, which is open: it cannot be read for an unlock.
        let open = slots.unlock_named("", PASSWORD, || {});
        let unknown = slots.unlock_named("nobody", PASSWORD, || {});
        assert!(matches!(open, Err(VaultError::WrongPassphrase)));
        assert!(matches!(unknown, Err(VaultError::WrongPassphrase)));
        assert_eq!(open_vaults(&slots), vec![SlotId::Main]);
    }

    #[test]
    fn given_the_slot_machinery_when_read_then_it_never_touches_the_notice_keys() {
        // A wrong named attempt (and a right one) must not wipe another vault's notice keys: only the
        // command, after the unlock succeeded, reaches `notice_key::after_open` (see lib.rs). The
        // notice-key store is a process-wide singleton that a unit test cannot install, so this
        // guards the structure; PR 5 makes the keys per vault and adds the behavior test.
        for (file, text) in [
            ("vault_slots.rs", include_str!("vault_slots.rs")),
            ("vault_source.rs", include_str!("vault_source.rs")),
        ] {
            let production = text.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
            assert!(
                !production.contains("notice_key"),
                "{file} touches the notice keys"
            );
        }
    }

    #[test]
    fn given_an_empty_name_when_unlocked_then_it_is_the_default_vault_with_one_derivation() {
        let temp = tempfile::tempdir().unwrap();
        let (_second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, third, PASSWORD);
        reset_counters();
        let opened = slots.unlock_named("", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(third).unwrap()));
        assert_eq!(counters().0, 1);
        assert_eq!(open_vaults(&slots), vec![third]);
    }

    #[test]
    fn given_a_vault_that_is_open_when_another_is_unlocked_by_name_then_it_is_refused_and_nothing_changes(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        slots.switch(SlotId::Main, || {}).unwrap();
        slots.current().unlock(PASSWORD).unwrap();
        let ran = Cell::new(false);
        let outcome = slots.unlock_named("second", OTHER_PASSWORD, || ran.set(true));
        assert!(matches!(outcome, Err(VaultError::Busy)));
        assert!(!ran.get());
        // The open vault is still open, the other still locked, the screen where it was.
        assert_eq!(open_vaults(&slots), vec![SlotId::Main]);
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_a_switch_between_the_derivation_and_the_install_when_the_key_is_installed_then_only_the_winner_is_open(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        make_vault_with(&slots, third, "orchard-tundra-violin-meadow-215");
        slots.switch(SlotId::Main, || {}).unwrap();
        let derive = |slot: SlotId, passphrase: &str| {
            let store = slots.store_of(slot).unwrap();
            store
                .derive_for_unlock(passphrase, store.pre_read_headers().unwrap())
                .ok()
                .unwrap()
        };

        // The key for `second` is derived while the screen is on Main; then the screen switches to
        // `third`; the install then finds the screen on `third`, locks it, and opens `second`.
        let key = derive(second, OTHER_PASSWORD);
        slots.switch(third, || {}).unwrap();
        slots.unlock_into(second, key, || {}).unwrap();
        assert_eq!(open_vaults(&slots), vec![second]);
        assert_eq!(slots.current_slot(), second);

        // The same, but the vault the screen moved to was opened meanwhile: the install is refused,
        // the key is dropped, and still only one vault is open.
        slots.current().lock();
        slots.switch(SlotId::Main, || {}).unwrap();
        let key = derive(second, OTHER_PASSWORD);
        slots.current().unlock(PASSWORD).unwrap();
        assert!(matches!(
            slots.unlock_into(second, key, || {}),
            Err(VaultError::Busy)
        ));
        assert_eq!(open_vaults(&slots), vec![SlotId::Main]);
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_a_lock_when_the_screen_returns_to_the_default_then_it_moves_unless_something_is_open()
    {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        slots.switch(second, || {}).unwrap();
        // Already off the default: it goes back, stopping the work once.
        let stopped = Cell::new(0);
        slots.return_to_default(|| stopped.set(stopped.get() + 1));
        assert_eq!(slots.current_slot(), third);
        assert_eq!(stopped.get(), 1);
        // Already there: nothing runs.
        slots.return_to_default(|| stopped.set(stopped.get() + 1));
        assert_eq!(stopped.get(), 1);
        // A vault open on the screen is never left behind: the move is refused.
        slots.switch(second, || {}).unwrap();
        slots.current().unlock(OTHER_PASSWORD).unwrap();
        slots.return_to_default(|| stopped.set(stopped.get() + 1));
        assert_eq!(slots.current_slot(), second);
        assert_eq!(stopped.get(), 1);
    }

    #[test]
    fn given_one_vault_and_no_registry_when_a_name_is_typed_then_only_the_empty_name_opens_it() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        // Through the source the app uses, as `vault_unlock_named` does.
        let handle = crate::vault_source::StoreHandle::single(Arc::clone(
            slots.store_of(SlotId::Main).unwrap(),
        ));
        assert!(matches!(
            handle.unlock_named("anyone", PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        let opened = handle.unlock_named("", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(SlotId::Main).unwrap()));
        // And through VaultSlots itself, with no registry file: a typed name matches nothing.
        slots.current().lock();
        assert!(matches!(
            slots.unlock_named("anyone", PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        assert!(slots.unlock_named("", PASSWORD, || {}).is_ok());
    }

    // ---- the first vault's username (#489) ----

    #[test]
    fn given_no_vault_when_made_with_a_username_then_that_username_opens_it_and_main_does_not() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        slots
            .create_named(slots.current(), " Robin ", PASSWORD, "FAKE Person", 1)
            .unwrap();
        // Made and open, on the screen's slot, and its username written.
        assert_eq!(slots.current_slot(), SlotId::Main);
        assert_eq!(open_vaults(&slots), vec![SlotId::Main]);
        assert_eq!(registry_slots(temp.path()), vec![SlotId::Main]);
        slots.current().lock();
        // The username finds it at once (the registry in memory was read again); the default
        // username no longer does, and both refusals are the one wrong-passphrase answer.
        assert!(matches!(
            slots.unlock_named("Main", PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        assert!(matches!(
            slots.unlock_named("robin", OTHER_PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        let opened = slots.unlock_named("ROBIN", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(SlotId::Main).unwrap()));
        // And after a restart, from the file.
        opened.lock();
        let again = slots_in(temp.path());
        assert!(again.unlock_named("robin", PASSWORD, || {}).is_ok());
    }

    #[test]
    fn given_a_vault_that_exists_when_made_with_a_username_then_it_is_refused_and_not_renamed() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        assert!(slots
            .create_named(slots.current(), "Robin", OTHER_PASSWORD, "FAKE Person", 1)
            .is_err());
        // No username was written: no registry file, and the vault still opens by the default.
        assert!(!temp.path().join(FILE_NAME).exists());
        assert!(slots.unlock_named("Main", PASSWORD, || {}).is_ok());
    }

    #[test]
    fn given_a_username_that_cannot_be_one_or_is_taken_when_made_then_nothing_is_made_or_written() {
        let temp = tempfile::tempdir().unwrap();
        // The screen is on Main, which has no vault; another vault holds "Second".
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let second = registry.add_extra("Second").unwrap();
        registry.save(temp.path()).unwrap();
        let slots = slots_in(temp.path());
        make_vault_with(&slots, second, OTHER_PASSWORD);
        let before = fs::read(temp.path().join(FILE_NAME)).unwrap();
        let too_long = "x".repeat(65);
        for (name, taken) in [
            ("   ", false),
            (too_long.as_str(), false),
            (" second ", true),
        ] {
            let error = slots
                .create_named(slots.current(), name, PASSWORD, "FAKE Person", 1)
                .unwrap_err();
            if taken {
                assert!(matches!(error, VaultError::AlreadyExists), "{error:?}");
            } else {
                assert!(matches!(error, VaultError::Invalid), "{name:?}: {error:?}");
            }
            assert!(!slots.store_of(SlotId::Main).unwrap().holds_vault_header());
            assert_eq!(fs::read(temp.path().join(FILE_NAME)).unwrap(), before);
        }
    }

    // ---- add a vault (#357 4c) ----

    fn registry_slots(dir: &Path) -> Vec<SlotId> {
        Registry::load(dir).unwrap().unwrap().slots()
    }

    /// A device with Main and one more vault, both made and locked, on the test hashing cost.
    fn two_vault_device(dir: &Path) -> (VaultSlots, SlotId) {
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let second = registry.add_extra("Second").unwrap();
        registry.save(dir).unwrap();
        let slots = slots_in(dir);
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        (slots, second)
    }

    #[test]
    fn given_a_device_when_a_vault_is_added_then_it_is_registered_made_open_and_found_by_its_name()
    {
        let temp = tempfile::tempdir().unwrap();
        let (slots, second) = two_vault_device(temp.path());
        assert_eq!(slots.current_slot(), SlotId::Main);
        // An add needs an open vault: the owner's session.
        slots.current().unlock(PASSWORD).unwrap();
        let stopped = Cell::new(0);
        let store = slots
            .add_vault("  Garden ", PASSWORD, "FAKE Gardener", 5, || {
                // Its work stops while the owner's vault is still open: it is locked after that.
                assert!(slots.current().open_vault_id().is_some());
                stopped.set(stopped.get() + 1)
            })
            .unwrap();
        // Written first: the registry lists three, the new one last, and the default is unchanged.
        let listed = registry_slots(temp.path());
        assert_eq!(listed.len(), 3);
        let added = listed[2];
        assert!(!listed[..2].contains(&added));
        assert_eq!(
            Registry::load(temp.path()).unwrap().unwrap().default_slot(),
            Some(SlotId::Main)
        );
        // The device has it, the screen is on it, it is open, and the old vault is locked.
        assert!(Arc::ptr_eq(&store, slots.store_of(added).unwrap()));
        assert_eq!(slots.current_slot(), added);
        assert_eq!(open_vaults(&slots), vec![added]);
        assert_eq!(stopped.get(), 1);
        assert!(matches!(
            slots.store_of(second).unwrap().status(),
            Ok(VaultStatus::Locked)
        ));
        // The owner's vault was locked natively by the add.
        assert!(matches!(
            slots.store_of(SlotId::Main).unwrap().status(),
            Ok(VaultStatus::Locked)
        ));
        // Locked again, its name finds it at once (the registry in memory was read again).
        store.lock();
        let opened = slots.unlock_named("GARDEN", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, &store));
        // Its home is its own folder, apart from Main's and the second vault's.
        assert!(slot_home(temp.path(), added).is_dir());
        assert_ne!(
            slot_home(temp.path(), added),
            slot_home(temp.path(), second)
        );
    }

    #[test]
    fn given_no_registry_when_a_vault_is_added_then_main_is_listed_first_and_stays_the_default() {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        slots.current().unlock(PASSWORD).unwrap();
        let store = slots
            .add_vault("Garden", OTHER_PASSWORD, "FAKE Gardener", 5, || {})
            .unwrap();
        let listed = registry_slots(temp.path());
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0], SlotId::Main);
        assert_eq!(
            Registry::load(temp.path()).unwrap().unwrap().default_slot(),
            Some(SlotId::Main)
        );
        assert!(Arc::ptr_eq(&store, slots.store_of(listed[1]).unwrap()));
        assert_eq!(slots.current_slot(), listed[1]);
    }

    #[test]
    fn given_a_name_a_vault_holds_when_another_is_added_under_it_then_it_is_refused_and_nothing_changes(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        slots
            .add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {})
            .unwrap();
        // The screen is on the new vault, which is open: the next add is from it.
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        let slot_count = slots.slots().len();
        let current = slots.current_slot();
        // However it is typed, and the first vault's own name, "Main", is taken too.
        for again in ["garden", " GARDEN ", "Main", "main"] {
            assert!(
                matches!(
                    slots.add_vault(again, PASSWORD, "FAKE Gardener", 5, || {}),
                    Err(VaultError::AlreadyExists)
                ),
                "{again:?}"
            );
        }
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert_eq!(slots.slots().len(), slot_count);
        assert_eq!(slots.current_slot(), current);
        // A capped name is refused before anything is locked: the owner's vault is still open.
        assert!(slots.current().open_vault_id().is_some());
    }

    #[test]
    fn given_inputs_create_would_refuse_when_a_vault_is_added_then_nothing_is_registered() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        for (name, passphrase, person) in [
            ("Garden", "short", "FAKE Gardener"),
            ("Garden", PASSWORD, ""),
            ("", PASSWORD, "FAKE Gardener"),
            ("Gar\u{7}den", PASSWORD, "FAKE Gardener"),
        ] {
            assert!(
                slots.add_vault(name, passphrase, person, 5, || {}).is_err(),
                "{name:?} {passphrase:?} {person:?}"
            );
        }
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert_eq!(slots.slots().len(), 2);
        assert_eq!(slots.current_slot(), SlotId::Main);
        // Refused before anything is locked: the owner's vault is still open.
        assert!(slots.current().open_vault_id().is_some());
    }

    #[test]
    fn given_a_vault_that_cannot_be_made_when_a_vault_is_added_then_its_entry_is_taken_out_again() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let before = registry_slots(temp.path());
        // The vault's first history write fails, after the entry was written.
        let outcome = {
            let _fail = crate::vault::FailAtForTest::boundary(&["history.objects-sync"]);
            slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {})
        };
        assert!(outcome.is_err());
        assert_eq!(registry_slots(temp.path()), before);
        assert_eq!(slots.current_slot(), SlotId::Main);
        assert!(open_vaults(&slots).is_empty());
        // The name finds nothing, and the owner can add it again.
        assert!(slots.unlock_named("Garden", PASSWORD, || {}).is_err());
        // The owner's vault was locked by the failed add: they unlock it and add again.
        slots.current().unlock(PASSWORD).unwrap();
        assert!(slots
            .add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {})
            .is_ok());
    }

    #[test]
    fn given_a_registry_that_cannot_be_used_when_a_vault_is_added_then_the_file_is_left_untouched()
    {
        for bytes in [b"not a registry".to_vec(), {
            let mut newer = Registry::with_main(HashCost::TEST).unwrap().to_bytes();
            newer[8] = 0xff;
            newer
        }] {
            let temp = tempfile::tempdir().unwrap();
            fs::write(temp.path().join("vaults.v1"), &bytes).unwrap();
            let slots = slots_in(temp.path());
            assert!(slots.registry_problem().is_some());
            make_vault(&slots, SlotId::Main);
            slots.current().unlock(PASSWORD).unwrap();
            assert!(matches!(
                slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {}),
                Err(VaultError::Storage)
            ));
            assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), bytes);
            assert_eq!(slots.slots(), vec![SlotId::Main]);
            // Refused before the lock: the owner's vault is still open.
            assert!(slots.current().open_vault_id().is_some());
        }
    }

    #[test]
    fn given_the_screens_vault_is_locked_when_a_vault_is_added_then_it_is_refused_and_nothing_changes(
    ) {
        // The add needs an authenticated session (SLOT-02): nobody holding a locked device can add
        // a vault, move the screen, or learn from `AlreadyExists` how many share a name.
        let temp = tempfile::tempdir().unwrap();
        let (slots, second) = two_vault_device(temp.path());
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        let stopped = Cell::new(0);
        for name in ["Garden", "Second", "", "Gar\u{7}den"] {
            assert!(
                matches!(
                    slots.add_vault(name, PASSWORD, "FAKE Gardener", 5, || stopped
                        .set(stopped.get() + 1)),
                    Err(VaultError::Locked)
                ),
                "{name:?}"
            );
        }
        assert_eq!(stopped.get(), 0);
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert_eq!(slots.slots().len(), 2);
        assert_eq!(slots.current_slot(), SlotId::Main);
        assert!(slots.store_of(second).is_some());
    }

    #[test]
    fn given_the_screens_vault_is_in_recovery_mode_when_a_vault_is_added_then_it_is_refused_and_stays_open(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        slots.current().unlock(PASSWORD).unwrap();
        slots.current().put_in_recovery_for_test();
        let stopped = Cell::new(0);
        assert!(matches!(
            slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || stopped
                .set(stopped.get() + 1)),
            Err(VaultError::RecoveryMode)
        ));
        // Nothing was stopped, locked or written: the vault is as it was, still open.
        assert_eq!(stopped.get(), 0);
        assert!(slots.current().open_vault_id().is_some());
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert_eq!(slots.slots().len(), 2);
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_a_try_under_way_when_a_vault_is_added_then_it_is_refused_with_the_vault_still_open() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        slots.current().unlock(PASSWORD).unwrap();
        // One add or unlock by name at a time per device.
        let _taken = slots.begin_named_attempt().unwrap();
        assert!(matches!(
            slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {}),
            Err(VaultError::Busy)
        ));
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert!(slots.current().open_vault_id().is_some());
    }

    #[test]
    fn given_a_lock_that_does_not_hold_when_a_vault_is_added_then_nothing_is_added() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        slots.current().unlock(PASSWORD).unwrap();
        // A key derivation starts as the add stops the vault's work: the vault is not at rest when
        // it has been locked, so the add stops there.
        // The marker only has to live until the add returns; its type is not nameable here.
        #[allow(dyn_drop)]
        let held: std::cell::RefCell<Vec<Box<dyn Drop + '_>>> = std::cell::RefCell::new(Vec::new());
        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {
            held.borrow_mut()
                .push(Box::new(slots.current().hold_kdf_work_for_test()));
        });
        assert!(matches!(outcome, Err(VaultError::Busy)));
        drop(held);
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert_eq!(slots.slots().len(), 2);
        assert_eq!(slots.current_slot(), SlotId::Main);
    }

    #[test]
    fn given_two_adds_at_once_when_they_finish_then_neither_is_lost_from_the_registry() {
        // Two windows or two instances: the registry is read, changed and written under the device
        // lock, so both entries are there. (In one process the second add is refused as Busy by the
        // device's one-at-a-time rule, which is the other half of the same guarantee.)
        let temp = tempfile::tempdir().unwrap();
        let (slots, _) = two_vault_device(temp.path());
        let other = Registry::update(
            temp.path(),
            || Registry::with_main(HashCost::TEST),
            |registry| registry.add_extra("Elsewhere"),
        )
        .unwrap();
        slots.current().unlock(PASSWORD).unwrap();
        slots
            .add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {})
            .unwrap();
        let listed = registry_slots(temp.path());
        assert_eq!(listed.len(), 4);
        assert!(listed.contains(&other));
    }

    // ---- find my other vaults (#357 4c-2) ----

    /// A device that lost its registry: Main plus two more vaults on disk (one opened by PASSWORD,
    /// one by OTHER_PASSWORD), a registry file nothing can read, and a fresh start.
    fn device_that_lost_its_registry(dir: &Path) -> (SlotId, SlotId) {
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let first = registry.add_extra("First").unwrap();
        let second = registry.add_extra("Second").unwrap();
        registry.save(dir).unwrap();
        let slots = slots_in(dir);
        make_vault_with(&slots, first, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        drop(slots);
        fs::write(dir.join("vaults.v1"), b"not a registry any more").unwrap();
        (first, second)
    }

    fn find(
        slots: &VaultSlots,
        passphrase: &str,
    ) -> (
        Result<FoundVaults, FindError>,
        Vec<crate::throttle::Outcome>,
    ) {
        let outcomes = std::cell::RefCell::new(Vec::new());
        let result = slots.find_unlisted_vaults(
            passphrase,
            || Ok(()),
            |outcome| outcomes.borrow_mut().push(outcome),
        );
        (result, outcomes.into_inner())
    }

    #[test]
    fn given_a_registry_that_cannot_be_read_when_other_vaults_are_found_then_each_folder_costs_one_counted_try(
    ) {
        use crate::throttle::Outcome;
        let temp = tempfile::tempdir().unwrap();
        let (first, second) = device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        assert_eq!(slots.registry_problem(), Some(RegistryError::Damaged));
        let before = fs::read(temp.path().join("vaults.v1")).unwrap();
        reset_counters();
        let (result, outcomes) = find(&slots, PASSWORD);
        let found = result.unwrap();
        // One derivation per folder, one after another, each told to the counter.
        assert_eq!(counters().0, 2);
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.contains(&Outcome::Right) && outcomes.contains(&Outcome::Wrong));
        assert_eq!(found.found, vec![first]);
        assert_eq!((found.not_opened, found.empty), (1, 0));
        // It writes nothing: the unreadable file is as it was, and every vault is locked again.
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), before);
        assert!(open_vaults(&slots).is_empty());
        let (result, _) = find(&slots, OTHER_PASSWORD);
        assert_eq!(result.unwrap().found, vec![second]);
        let (result, _) = find(&slots, "no-such-passphrase-anywhere-1234");
        let nothing = result.unwrap();
        assert!(nothing.found.is_empty());
        assert_eq!(nothing.not_opened, 2);
    }

    #[test]
    fn given_a_waiting_counter_when_other_vaults_are_found_then_the_search_stops_before_a_derivation(
    ) {
        let temp = tempfile::tempdir().unwrap();
        device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        reset_counters();
        let result = slots.find_unlisted_vaults(PASSWORD, || Err(30_000), |_| {});
        assert!(matches!(
            result,
            Err(FindError::Wait { left: 30_000, ref found }) if *found == FoundVaults::default()
        ));
        assert_eq!(counters().0, 0);
        // A wait that starts after the first try stops the rest, and what was tried was counted.
        let tried = std::cell::Cell::new(0);
        let result = slots.find_unlisted_vaults(
            PASSWORD,
            || {
                if tried.get() == 1 {
                    Err(5_000)
                } else {
                    Ok(())
                }
            },
            |_| tried.set(tried.get() + 1),
        );
        // What it had opened before the wait comes back with the wait (one folder was tried).
        let Err(FindError::Wait { left: 5_000, found }) = result else {
            panic!("expected a wait");
        };
        assert_eq!(found.found.len() + found.not_opened, 1);
        assert_eq!(tried.get(), 1);
    }

    #[test]
    fn given_found_vaults_when_they_are_named_then_a_new_registry_lists_main_first_and_the_old_file_is_kept(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (first, second) = device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        let damaged = fs::read(temp.path().join("vaults.v1")).unwrap();
        // A folder no search has opened is not given a name.
        assert!(matches!(
            slots.register_found(&[(first, "Garden".into())]),
            Err(VaultError::Invalid)
        ));
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), damaged);
        assert_eq!(find(&slots, PASSWORD).0.unwrap().found, vec![first]);
        assert_eq!(find(&slots, OTHER_PASSWORD).0.unwrap().found, vec![second]);
        slots
            .register_found(&[(first, "Garden".into()), (second, "Study".into())])
            .unwrap();
        // The unreadable file was set aside, not deleted, and a registry was written.
        let kept: Vec<_> = fs::read_dir(temp.path())
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.starts_with("vaults.v1.damaged-"))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read(temp.path().join(&kept[0])).unwrap(), damaged);
        let listed = Registry::load(temp.path()).unwrap().unwrap();
        assert_eq!(listed.slots(), vec![SlotId::Main, first, second]);
        assert_eq!(listed.default_slot(), Some(SlotId::Main));
        assert!(slots.registry_problem().is_none());
        // Each is found by its name and opens with its own passphrase.
        let opened = slots.unlock_named("garden", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(first).unwrap()));
        opened.lock();
        slots.return_to_default(|| {});
        let opened = slots
            .unlock_named(" STUDY ", OTHER_PASSWORD, || {})
            .unwrap();
        assert!(Arc::ptr_eq(&opened, slots.store_of(second).unwrap()));
        // A second search finds nothing left to list.
        opened.lock();
        let (result, _) = find(&slots, PASSWORD);
        assert_eq!(result.unwrap(), FoundVaults::default());
    }

    #[test]
    fn given_a_name_that_cannot_be_one_or_a_slot_not_found_when_named_then_nothing_is_written() {
        let temp = tempfile::tempdir().unwrap();
        let (first, second) = device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        let damaged = fs::read(temp.path().join("vaults.v1")).unwrap();
        // Both were opened by a search, so each refusal below is about the names or the slots.
        find(&slots, PASSWORD).0.unwrap();
        find(&slots, OTHER_PASSWORD).0.unwrap();
        for named in [
            vec![],
            vec![(first, "a".to_owned()), (first, "b".to_owned())],
            vec![(SlotId::Main, "main".to_owned())],
            vec![(SlotId::Extra(Uuid::new_v4()), "x".to_owned())],
            vec![(first, "Garden".to_owned()), (second, "".to_owned())],
        ] {
            assert!(slots.register_found(&named).is_err(), "{named:?}");
        }
        // Refused with the file exactly as it was, nothing set aside, and still damaged.
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), damaged);
        assert_eq!(
            fs::read_dir(temp.path())
                .unwrap()
                .filter(|e| {
                    e.as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .contains("damaged")
                })
                .count(),
            0
        );
        assert_eq!(slots.registry_problem(), Some(RegistryError::Damaged));
    }

    #[test]
    fn given_a_newer_registry_or_an_open_vault_when_other_vaults_are_found_then_it_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let (first, _) = device_that_lost_its_registry(temp.path());
        let mut newer = Registry::with_main(HashCost::TEST).unwrap().to_bytes();
        newer[8] = 0xff;
        fs::write(temp.path().join("vaults.v1"), &newer).unwrap();
        let slots = slots_in(temp.path());
        assert!(matches!(
            find(&slots, PASSWORD).0,
            Err(FindError::Vault(VaultError::Storage))
        ));
        assert!(matches!(
            slots.register_found(&[(first, "Garden".into())]),
            Err(VaultError::Storage)
        ));
        assert_eq!(fs::read(temp.path().join("vaults.v1")).unwrap(), newer);
        // An open vault is not left open beside a search that opens others.
        let temp = tempfile::tempdir().unwrap();
        device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        slots.current().unlock(PASSWORD).unwrap();
        assert!(matches!(
            find(&slots, PASSWORD).0,
            Err(FindError::Vault(VaultError::Busy))
        ));
    }

    #[test]
    fn given_the_vault_on_the_screen_unlocked_during_a_search_when_the_next_try_is_due_then_it_stops(
    ) {
        let temp = tempfile::tempdir().unwrap();
        device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, SlotId::Main);
        let tried = std::cell::Cell::new(0);
        reset_counters();
        // The first derivation is allowed; during it the vault on the screen is unlocked by a plain
        // unlock. The search must not go on to a second derivation beside an open vault.
        let result = slots.find_unlisted_vaults(
            PASSWORD,
            || {
                if tried.get() == 0 {
                    slots.current().unlock(PASSWORD).unwrap();
                }
                Ok(())
            },
            |_| tried.set(tried.get() + 1),
        );
        assert!(matches!(result, Err(FindError::Vault(VaultError::Busy))));
        // One counted try was made and told to the counter; none was begun and left open.
        assert_eq!(tried.get(), 1);
        slots.current().lock();
    }

    #[test]
    fn given_a_good_registry_and_an_interrupted_creation_when_found_then_a_folder_with_no_vault_is_reported_and_kept(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        // A creation that never reached the registry: a vault of its own, and an empty folder.
        let lost = SlotId::Extra(Uuid::new_v4());
        let stray = SlotId::Extra(Uuid::new_v4());
        let lost_store = VaultSlots::new_store(temp.path(), "FAKE.app", lost);
        lost_store.create(PASSWORD, "FAKE Person", 1).unwrap();
        lost_store.lock();
        fs::create_dir_all(slot_home(temp.path(), stray)).unwrap();
        let (result, outcomes) = find(&slots, PASSWORD);
        let found = result.unwrap();
        assert_eq!(found.found, vec![lost]);
        assert_eq!((found.not_opened, found.empty), (0, 1));
        assert_eq!(outcomes.len(), 1);
        // The empty folder was never opened, and holds no vault: it cannot be given a name.
        assert!(matches!(
            slots.register_found(&[(stray, "Empty".into())]),
            Err(VaultError::Invalid)
        ));
        slots.register_found(&[(lost, "Recovered".into())]).unwrap();
        // The registry kept what it had, in order, and added the recovered vault.
        let listed = registry_slots(temp.path());
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[2], lost);
        // The empty folder was not touched.
        assert!(slot_home(temp.path(), stray).is_dir());
    }

    // ---- #562 review F2 to F5 ----------------------------------------------------------------

    thread_local! {
        /// Makes the next add stop right after the vault was created and before its name is
        /// written, as a crash there would (see `add_vault`).
        pub(super) static CRASH_AFTER_CREATE: Cell<bool> = const { Cell::new(false) };
        /// Makes the next add's registry write fail after the vault was created, as a full disk or
        /// a name taken meanwhile by another window would.
        pub(super) static FAIL_NAME_WRITE: Cell<bool> = const { Cell::new(false) };
        /// Runs once inside the cleanup of an unnamed new vault, after it found the slot unlisted
        /// and before it removes the folder: where another process could act.
        pub(super) static AFTER_UNLISTED_CHECK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
            const { std::cell::RefCell::new(None) };
    }

    /// Every file under `dir` with its bytes, and every folder (as an empty entry): what a search
    /// must leave exactly as it found it.
    fn tree(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Option<Vec<u8>>> {
        fn walk(
            base: &Path,
            at: &Path,
            into: &mut std::collections::BTreeMap<std::path::PathBuf, Option<Vec<u8>>>,
        ) {
            for entry in fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(base).unwrap().to_path_buf();
                if path.is_dir() {
                    into.insert(relative, None);
                    walk(base, &path, into);
                } else if path.file_name().is_some_and(|name| name == "vault-v1.lock") {
                    // Windows prevents reads of the held storage lock. It must stay empty and
                    // its path must still be included so the comparison can catch removal.
                    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
                    into.insert(relative, Some(Vec::new()));
                } else {
                    into.insert(relative, Some(fs::read(&path).unwrap()));
                }
            }
        }
        let mut into = std::collections::BTreeMap::new();
        walk(dir, dir, &mut into);
        into
    }

    #[test]
    fn given_other_vaults_when_they_are_found_then_not_one_file_of_the_device_changes() {
        let temp = tempfile::tempdir().unwrap();
        device_that_lost_its_registry(temp.path());
        let slots = slots_in(temp.path());
        let before = tree(temp.path());
        // Both vaults opened by their passphrases, then a passphrase that opens neither: the search
        // writes no history entry, upgrades no format, cleans nothing up and leaves no lock file.
        assert_eq!(find(&slots, PASSWORD).0.unwrap().found.len(), 1);
        assert_eq!(find(&slots, OTHER_PASSWORD).0.unwrap().found.len(), 1);
        assert_eq!(
            find(&slots, "no-such-passphrase-anywhere-1234")
                .0
                .unwrap()
                .not_opened,
            2
        );
        assert_eq!(tree(temp.path()), before);
        assert!(open_vaults(&slots).is_empty());
    }

    #[test]
    fn given_a_crash_between_the_vault_and_its_name_when_added_then_no_name_matches_and_find_gets_the_vault_back(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let registry_before = fs::read(temp.path().join("vaults.v1")).unwrap();
        CRASH_AFTER_CREATE.with(|crash| crash.set(true));

        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {});

        // The add was cut short: nothing says it worked, and no name was written for a vault.
        assert!(matches!(outcome, Err(VaultError::Storage)));
        assert_eq!(
            fs::read(temp.path().join("vaults.v1")).unwrap(),
            registry_before
        );
        assert_eq!(slots.slots().len(), 2);
        let plan = slots.plan_for("Garden");
        assert!(
            plan.real.is_empty(),
            "no registered name for a vault that has no entry"
        );
        // The vault itself exists on disk, unlisted, and is the one thing that can be lost: the
        // owner's "Find my other vaults" opens it with its passphrase and can name it again.
        let (result, _) = find(&slots, PASSWORD);
        let found = result.unwrap();
        assert_eq!(found.found.len(), 1);
        slots
            .register_found(&[(found.found[0], "Garden".into())])
            .unwrap();
        assert_eq!(registry_slots(temp.path()).len(), 3);
        assert_eq!(slots_in(temp.path()).plan_for("Garden").real.len(), 1);
    }

    #[test]
    fn given_a_name_that_cannot_be_written_when_a_vault_is_added_then_the_new_vault_is_removed_and_none_is_left_unreachable(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let registry_before = fs::read(temp.path().join("vaults.v1")).unwrap();
        FAIL_NAME_WRITE.with(|fail| fail.set(true));

        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {});

        assert!(matches!(outcome, Err(VaultError::Storage)));
        assert_eq!(
            fs::read(temp.path().join("vaults.v1")).unwrap(),
            registry_before
        );
        assert_eq!(slots.slots().len(), 2);
        assert!(slots.plan_for("Garden").real.is_empty());
        // No slot folder is left that the registry does not list: the vault the add made is gone
        // with its name, so there is nothing the app could no longer reach.
        let registry = Registry::load(temp.path()).unwrap().unwrap();
        assert_eq!(
            unregistered_slot_folders(temp.path(), &registry).unwrap(),
            Vec::<std::path::PathBuf>::new()
        );
        let (result, _) = find(&slots, PASSWORD);
        let found = result.unwrap();
        assert!(found.found.is_empty());
        assert_eq!((found.not_opened, found.empty), (0, 0));
        // The listed vaults are untouched: the other registered vault still holds its vault and
        // opens with its own passphrase, and the next add works (from an open vault, as ever).
        assert!(slots.store_of(second).unwrap().holds_vault_header());
        slots
            .store_of(second)
            .unwrap()
            .unlock(OTHER_PASSWORD)
            .unwrap();
        slots.store_of(second).unwrap().lock();
        slots.current().unlock(PASSWORD).unwrap();
        assert!(slots
            .add_vault("Garden", PASSWORD, "FAKE Gardener", 6, || {})
            .is_ok());
        assert_eq!(registry_slots(temp.path()).len(), 3);
    }

    #[test]
    fn given_another_process_listing_the_slot_during_the_cleanup_then_no_name_is_left_without_its_vault(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        FAIL_NAME_WRITE.with(|fail| fail.set(true));
        let racer = std::rc::Rc::new(std::cell::RefCell::new(None));
        let dir = temp.path().to_path_buf();
        let handle = std::rc::Rc::clone(&racer);
        AFTER_UNLISTED_CHECK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                // Another process that found the unnamed vault with its passphrase lists it now.
                let registry = Registry::load(&dir).unwrap().unwrap();
                let folder = unregistered_slot_folders(&dir, &registry)
                    .unwrap()
                    .remove(0);
                let slot = SlotId::parse(folder.file_name().unwrap().to_str().unwrap()).unwrap();
                let (done, finished) = std::sync::mpsc::channel();
                let thread_dir = dir.clone();
                *handle.borrow_mut() = Some(std::thread::spawn(move || {
                    let result = write_found(&thread_dir, &[(slot, "Other window".into())]);
                    let _ = done.send(());
                    result
                }));
                // Where nothing holds the device lock it lands at once; under the lock it waits.
                let _ = finished.recv_timeout(std::time::Duration::from_millis(500));
            }));
        });

        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {});

        assert!(matches!(outcome, Err(VaultError::Storage)));
        if let Some(thread) = racer.borrow_mut().take() {
            let _ = thread.join();
        }
        let registry = Registry::load(temp.path()).unwrap().unwrap();
        for slot in registry.slots() {
            assert!(
                slot_store_root(temp.path(), slot).exists(),
                "a listed vault has no folder: {slot:?}"
            );
        }
        assert_eq!(registry.slots().len(), 2);
    }

    #[test]
    fn given_a_removal_that_fails_half_way_when_an_unnamed_vault_is_cleaned_up_then_no_folder_is_left_under_a_slot_name(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        FAIL_NAME_WRITE.with(|fail| fail.set(true));
        crate::vault::tests_hooks::FAIL_UNNAMED_REMOVAL.with(|fail| fail.set(true));

        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {});

        assert!(matches!(outcome, Err(VaultError::Storage)));
        // Whatever the failed removal left is not a slot folder: no search lists it and no count
        // takes it for a vault the device has.
        let registry = Registry::load(temp.path()).unwrap().unwrap();
        assert_eq!(
            unregistered_slot_folders(temp.path(), &registry).unwrap(),
            Vec::<std::path::PathBuf>::new()
        );
        assert_eq!(slots.unlisted_vault_count(), 0);
    }

    /// The names directly in the slots folder, sorted.
    fn slots_folder_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.join(crate::vault_registry::SLOTS_FOLDER))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn given_a_folder_a_failed_cleanup_left_when_the_app_starts_again_then_it_is_gone_and_every_vault_is_untouched(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        FAIL_NAME_WRITE.with(|fail| fail.set(true));
        crate::vault::tests_hooks::FAIL_UNNAMED_REMOVAL.with(|fail| fail.set(true));
        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {});
        assert!(matches!(outcome, Err(VaultError::Storage)));
        drop(slots);
        // The real leftover of the real failure: one folder, renamed away from its slot name.
        let leftovers: Vec<String> = slots_folder_names(temp.path())
            .into_iter()
            .filter(|name| name.contains(".removing-"))
            .collect();
        assert_eq!(leftovers.len(), 1, "{leftovers:?}");
        let leftover = temp
            .path()
            .join(crate::vault_registry::SLOTS_FOLDER)
            .join(&leftovers[0]);
        // The test's failed removal had taken the folder's one child; a real one stops anywhere, so
        // files are still in it.
        fs::create_dir(leftover.join("vault-home")).unwrap();
        fs::write(leftover.join("vault-home").join("left.bin"), b"FAKE").unwrap();
        let vaults_before = [
            tree(&slot_home(temp.path(), SlotId::Main)),
            tree(&slot_home(temp.path(), second)),
        ];
        let registry_before = fs::read(temp.path().join(FILE_NAME)).unwrap();

        let slots = slots_in(temp.path());

        assert!(!leftover.exists());
        assert_eq!(
            slots_folder_names(temp.path()),
            vec![second.text()],
            "only the registered vault's folder is left"
        );
        assert_eq!(
            [
                tree(&slot_home(temp.path(), SlotId::Main)),
                tree(&slot_home(temp.path(), second)),
            ],
            vaults_before
        );
        assert_eq!(
            fs::read(temp.path().join(FILE_NAME)).unwrap(),
            registry_before
        );
        assert_eq!(slots.slots(), vec![SlotId::Main, second]);
        slots.current().unlock(PASSWORD).unwrap();
        slots
            .store_of(second)
            .unwrap()
            .unlock(OTHER_PASSWORD)
            .unwrap();
    }

    #[test]
    fn given_names_that_only_resemble_a_leftover_when_the_app_starts_then_each_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, second) = two_vault_device(temp.path());
        drop(slots);
        let folder = temp.path().join(crate::vault_registry::SLOTS_FOLDER);
        let id = Uuid::new_v4().hyphenated().to_string();
        let other = Uuid::new_v4().hyphenated().to_string();
        // An unlisted slot folder (a vault the owner may still recover), a listed slot's name with
        // some other ending, ids that are not canonical, a missing half, and extra text.
        let kept_folders = [
            id.clone(),
            format!("{}.removing-", second.text()),
            format!("{id}.removing-not-an-id"),
            format!("not-an-id.removing-{other}"),
            // A fixed id of its own: on a file system that ignores case, `id` in capitals would
            // be the same name as the real leftover below.
            format!("ABCDEF00-0000-4000-8000-00000000000A.removing-{other}"),
            format!("{id}.removing-{other}.kept"),
            format!("{id}.removed-{other}"),
            format!(".removing-{other}"),
        ];
        for name in &kept_folders {
            fs::create_dir(folder.join(name)).unwrap();
            fs::write(folder.join(name).join("inside.txt"), b"FAKE").unwrap();
        }
        // A file of the exact name is not a folder a cleanup left.
        let file_name = format!("{id}.removing-{}", Uuid::new_v4().hyphenated());
        fs::write(folder.join(&file_name), b"FAKE").unwrap();
        // Nor is a link of the exact name: what it points at (here a registered vault) stays.
        #[cfg(unix)]
        let link_name = format!("{id}.removing-{}", Uuid::new_v4().hyphenated());
        #[cfg(unix)]
        std::os::unix::fs::symlink(folder.join(second.text()), folder.join(&link_name)).unwrap();
        // One real leftover beside them, so the sweep does run.
        let real = folder.join(format!("{id}.removing-{other}"));
        fs::create_dir(&real).unwrap();
        fs::write(real.join("inside.txt"), b"FAKE").unwrap();
        let second_before = tree(&slot_home(temp.path(), second));

        let _slots = slots_in(temp.path());

        assert!(!real.exists());
        for name in &kept_folders {
            assert_eq!(
                fs::read(folder.join(name).join("inside.txt")).unwrap(),
                b"FAKE",
                "{name}"
            );
        }
        assert_eq!(fs::read(folder.join(&file_name)).unwrap(), b"FAKE");
        #[cfg(unix)]
        assert!(fs::symlink_metadata(folder.join(&link_name))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(tree(&slot_home(temp.path(), second)), second_before);
    }

    #[test]
    fn given_a_device_with_no_leftover_when_the_app_starts_then_nothing_is_written() {
        let temp = tempfile::tempdir().unwrap();
        // No registry and no slots folder: a device that never added a vault.
        let _slots = slots_in(temp.path());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        // A slots folder with only an unlisted slot folder in it: still nothing to sweep.
        let folder = temp.path().join(crate::vault_registry::SLOTS_FOLDER);
        fs::create_dir_all(folder.join(Uuid::new_v4().hyphenated().to_string())).unwrap();
        let before = tree(temp.path());

        let _slots = slots_in(temp.path());

        assert_eq!(tree(temp.path()), before);
    }

    // ---- an add on a native confirmation, from the lock screen (Ben's decision on #562) -------------

    const THIRD_PASSWORD: &str = "harbor-quartz-meadow-ember-318";

    /// A confirmation that answers `agree` and counts how often it was asked.
    fn dialog(agree: bool, asked: &Cell<usize>) -> impl FnMut() -> bool + '_ {
        move || {
            asked.set(asked.get() + 1);
            agree
        }
    }

    #[test]
    fn given_a_locked_screen_when_the_dialog_is_refused_then_nothing_is_created_or_written() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        assert!(open_vaults(&slots).is_empty());
        let before = tree(temp.path());
        let asked = Cell::new(0);

        let outcome = slots.add_vault_confirmed(
            &mut dialog(false, &asked),
            "Garden",
            THIRD_PASSWORD,
            "FAKE Gardener",
            5,
            || panic!("a refused dialog stops nothing"),
        );

        assert!(matches!(outcome, Err(VaultError::Cancelled)));
        assert_eq!(asked.get(), 1);
        assert_eq!(tree(temp.path()), before);
        assert_eq!((slots.vaults_made(), slots.unlisted_vault_count()), (0, 0));
        assert_eq!(slots.slots().len(), 2);
        assert!(open_vaults(&slots).is_empty());
    }

    #[test]
    fn given_a_locked_screen_when_the_dialog_is_confirmed_then_a_new_vault_is_made_and_the_others_are_untouched(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, second) = two_vault_device(temp.path());
        let main_before = tree(&slot_home(temp.path(), SlotId::Main));
        let second_before = tree(&slot_home(temp.path(), second));
        let asked = Cell::new(0);

        let store = slots
            .add_vault_confirmed(
                &mut dialog(true, &asked),
                "  Garden ",
                THIRD_PASSWORD,
                "FAKE Gardener",
                5,
                || {},
            )
            .unwrap();

        // Made, counted, listed under its name, and the screen is on it, open and empty.
        assert_eq!(asked.get(), 1);
        assert_eq!(slots.vaults_made(), 1);
        let listed = registry_slots(temp.path());
        assert_eq!(listed.len(), 3);
        let added = listed[2];
        assert!(Arc::ptr_eq(&store, slots.store_of(added).unwrap()));
        assert_eq!(slots.current_slot(), added);
        assert_eq!(open_vaults(&slots), vec![added]);
        assert_eq!(slots_in(temp.path()).plan_for("garden").real, vec![added]);
        // No existing vault was opened, switched to or written to: their folders are byte for byte
        // what they were.
        assert_eq!(tree(&slot_home(temp.path(), SlotId::Main)), main_before);
        assert_eq!(tree(&slot_home(temp.path(), second)), second_before);
        // The new vault opens with its own passphrase and holds only the first person.
        store.lock();
        store.unlock(THIRD_PASSWORD).unwrap();
    }

    #[test]
    fn given_a_locked_screen_when_the_inputs_are_not_valid_then_no_dialog_is_shown() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        let asked = Cell::new(0);
        for (name, passphrase, person) in [
            ("Garden", "short", "FAKE Gardener"),
            ("   ", THIRD_PASSWORD, "FAKE Gardener"),
            ("Garden", THIRD_PASSWORD, ""),
        ] {
            let outcome = slots.add_vault_confirmed(
                &mut dialog(true, &asked),
                name,
                passphrase,
                person,
                5,
                || {},
            );
            assert!(outcome.is_err(), "{name:?} {person:?}");
        }
        // What was typed alone decides these, so nobody is asked about them.
        assert_eq!(asked.get(), 0);
        assert_eq!(slots.vaults_made(), 0);
    }

    #[test]
    fn given_a_locked_screen_when_the_name_is_taken_then_it_is_said_so_before_any_dialog_and_nothing_changes(
    ) {
        // A name another vault holds: names are guessable, not secret (Ben, 30 Nov), so the lock
        // screen says it is taken, and nobody is asked to confirm an add that cannot happen.
        let taken = tempfile::tempdir().unwrap();
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        registry.add_extra("Garden").unwrap();
        registry.save(taken.path()).unwrap();
        let slots = slots_in(taken.path());
        let before = tree(taken.path());
        let asked = Cell::new(0);

        let outcome = slots.add_vault_confirmed(
            &mut dialog(true, &asked),
            "Garden",
            THIRD_PASSWORD,
            "FAKE Gardener",
            5,
            || {},
        );

        assert!(matches!(outcome, Err(VaultError::AlreadyExists)));
        assert_eq!(asked.get(), 0);
        assert_eq!(tree(taken.path()), before);
    }

    #[test]
    fn given_any_number_of_vaults_when_another_is_added_then_there_is_no_device_limit() {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        for index in 1..40 {
            registry.add_extra(&format!("Vault {index}")).unwrap();
        }
        registry.save(temp.path()).unwrap();
        let slots = slots_in(temp.path());
        assert!(slots.registry_has_room_for("One more").is_ok());
    }

    #[test]
    fn given_an_open_vault_when_the_dialog_is_refused_then_nothing_is_locked_or_written_and_it_stays_open(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let asked = Cell::new(0);

        let refused = slots.add_vault_confirmed(
            &mut dialog(false, &asked),
            "Garden",
            THIRD_PASSWORD,
            "FAKE Gardener",
            5,
            || panic!("a refused dialog stops nothing"),
        );

        // Nothing was locked or written: the owner is still in their vault.
        assert!(matches!(refused, Err(VaultError::Cancelled)));
        assert_eq!(asked.get(), 1);
        assert!(slots.current().open_vault_id().is_some());
        assert_eq!(slots.vaults_made(), 0);
    }

    #[test]
    fn given_an_open_vault_when_the_dialog_is_confirmed_then_it_is_locked_first_and_the_new_vault_opens(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let asked = Cell::new(0);
        let stopped = Cell::new(0);

        let store = slots
            .add_vault_confirmed(
                &mut dialog(true, &asked),
                "Garden",
                THIRD_PASSWORD,
                "FAKE Gardener",
                5,
                || {
                    assert!(slots.current().open_vault_id().is_some());
                    stopped.set(stopped.get() + 1)
                },
            )
            .unwrap();

        assert_eq!((asked.get(), stopped.get(), slots.vaults_made()), (1, 1, 1));
        assert_eq!(open_vaults(&slots), vec![slots.current_slot()]);
        assert!(Arc::ptr_eq(&store, slots.current()));
    }

    #[test]
    fn given_a_locked_screen_when_added_without_a_confirmation_then_it_is_refused_as_locked() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        let before = tree(temp.path());

        let outcome = slots.add_vault("Garden", THIRD_PASSWORD, "FAKE Gardener", 5, || {});

        assert!(matches!(outcome, Err(VaultError::Locked)));
        assert_eq!(tree(temp.path()), before);
    }

    #[test]
    fn given_a_store_root_with_no_header_when_asked_then_it_is_not_counted_as_a_vault() {
        // A create that failed before writing a header (no room) leaves a folder, not a vault: it
        // must not stop a right passphrase clearing the owner's typos for good (#562 review).
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        let stray = SlotId::new_extra();
        fs::create_dir_all(slot_store_root(temp.path(), stray)).unwrap();

        assert_eq!(slots.unlisted_vault_count(), 0);
    }

    #[test]
    fn given_a_vault_made_but_not_listed_when_asked_then_it_is_counted_as_made_and_as_unlisted() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        assert_eq!((slots.vaults_made(), slots.unlisted_vault_count()), (0, 0));
        CRASH_AFTER_CREATE.with(|crash| crash.set(true));

        let outcome = slots.add_vault("Garden", PASSWORD, "FAKE Gardener", 5, || {});

        // The add failed, and a vault was made all the same: the command keeps the add's place
        // taken, and the device has one more vault than its registry lists.
        assert!(outcome.is_err());
        assert_eq!((slots.vaults_made(), slots.unlisted_vault_count()), (1, 1));
        // A refused add that made nothing (a name that cannot be one) changes neither.
        slots.current().unlock(PASSWORD).unwrap();
        assert!(slots
            .add_vault("   ", PASSWORD, "FAKE Gardener", 5, || {})
            .is_err());
        assert_eq!((slots.vaults_made(), slots.unlisted_vault_count()), (1, 1));
    }

    #[test]
    fn given_a_name_of_tens_of_megabytes_when_added_then_it_is_refused_before_it_is_read() {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        slots.current().unlock(PASSWORD).unwrap();
        let huge = "a".repeat(64 * 1024 * 1024);
        let started = std::time::Instant::now();

        let outcome = slots.add_vault(&huge, PASSWORD, "FAKE Gardener", 5, || {
            panic!("a refused add stops nothing")
        });

        assert!(matches!(outcome, Err(VaultError::Invalid)));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "refused by its length, not worked through: {:?}",
            started.elapsed()
        );
        assert!(slots.current().open_vault_id().is_some());
    }

    #[test]
    fn given_a_name_too_long_to_read_when_a_vault_is_unlocked_by_name_then_it_is_a_name_that_matches_nothing(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (slots, _second) = two_vault_device(temp.path());
        let huge = "a".repeat(64 * 1024 * 1024);
        let started = std::time::Instant::now();

        let plan = slots.plan_for(&huge);

        // As for any other name no vault has: no match, and the same fixed number of derivations.
        assert!(plan.real.is_empty());
        assert_eq!(plan.decoys, 1);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(matches!(
            slots.unlock_named(&huge, PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        assert!(open_vaults(&slots).is_empty());
    }

    // ---- recovery by username (#489) ------------------------------------------------------------

    /// The passphrase a recovery sets in these tests.
    const NEW_PASSWORD: &str = "harbor-quartz-meadow-signal-481";

    /// Makes a vault in `slot` with `passphrase` and a recovery key, locks it, and gives the key.
    fn make_vault_with_key(slots: &VaultSlots, slot: SlotId, passphrase: &str) -> String {
        let store = slots.store_of(slot).unwrap();
        store.create(passphrase, "FAKE Person", 1).unwrap();
        let key = recovery_key_of(store, passphrase);
        store.lock();
        key
    }

    /// Sets a recovery key on an open store and gives it, typed back as the app sends it.
    fn recovery_key_of(store: &VaultStore, passphrase: &str) -> String {
        let key = store.begin_recovery_key(passphrase).unwrap().to_string();
        let groups: Vec<String> = key.split('-').map(str::to_owned).collect();
        let typed: Vec<(usize, &str)> = groups.iter().map(String::as_str).enumerate().collect();
        store.confirm_recovery_key(&typed, 2).unwrap();
        key
    }

    /// A key that is well formed and opens no vault of the device.
    fn foreign_key() -> String {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Other", 1).unwrap();
        recovery_key_of(&store, PASSWORD)
    }

    fn reset_recovery_counters() {
        reset_counters();
        crate::vault::RECOVERY_EXPANSIONS.with(|count| count.set(0));
    }

    fn recovery_counters() -> (usize, usize) {
        (
            crate::vault::RECOVERY_EXPANSIONS.with(Cell::get),
            crate::vault::HEADER_READS.with(Cell::get),
        )
    }

    /// Every failed recovery by name makes one expansion per header copy (two), real or decoy.
    const FAILED_RECOVERY_EXPANSIONS: usize = 2;

    #[test]
    fn given_two_vaults_with_recovery_keys_when_recovered_by_username_then_that_one_opens_with_the_new_passphrase(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        let _main_key = make_vault_with_key(&slots, SlotId::Main, PASSWORD);
        let second_key = make_vault_with_key(&slots, second, OTHER_PASSWORD);
        assert_eq!(slots.current_slot(), third);
        let stopped = Cell::new(0);

        reset_recovery_counters();
        let (opened, replaced) = slots
            .recover_named("  SECOND ", &second_key, NEW_PASSWORD, || {
                stopped.set(stopped.get() + 1)
            })
            .unwrap();
        assert!(replaced);
        assert!(Arc::ptr_eq(&opened, slots.store_of(second).unwrap()));
        assert_eq!(slots.current_slot(), second);
        assert_eq!(open_vaults(&slots), vec![second]);
        assert_eq!(stopped.get(), 1, "the old vault's work was stopped once");
        // Every vault's header files were read once, before the key was tried.
        assert_eq!(recovery_counters().1, 3);

        // The new passphrase opens that vault, the old one no longer does, and the other vault is
        // untouched.
        opened.lock();
        assert!(matches!(
            slots.unlock_named("second", OTHER_PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        let again = slots.unlock_named("second", NEW_PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&again, slots.store_of(second).unwrap()));
        again.lock();
        let main = slots.unlock_named("Main", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&main, slots.store_of(SlotId::Main).unwrap()));
    }

    #[test]
    fn given_a_wrong_key_an_unknown_username_or_a_vault_without_a_key_when_recovered_then_the_work_and_the_answer_are_the_same(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        let main_key = make_vault_with_key(&slots, SlotId::Main, PASSWORD);
        // "Second" has no recovery key; "Third" is registered and was never made.
        make_vault_with(&slots, second, OTHER_PASSWORD);
        let foreign = foreign_key();
        let before = slots.current_slot();
        for (name, key) in [
            ("Main", foreign.as_str()),
            ("nobody", main_key.as_str()),
            ("second", main_key.as_str()),
            ("third", main_key.as_str()),
        ] {
            reset_recovery_counters();
            let outcome = slots.recover_named(name, key, NEW_PASSWORD, || {});
            assert!(
                matches!(outcome, Err(VaultError::WrongRecoveryKey)),
                "{name}"
            );
            assert_eq!(
                recovery_counters(),
                (FAILED_RECOVERY_EXPANSIONS, 3),
                "{name}"
            );
            assert!(open_vaults(&slots).is_empty());
            assert_eq!(slots.current_slot(), before);
        }
        // Nothing was changed: Main still opens with its own passphrase.
        assert!(slots.unlock_named("Main", PASSWORD, || {}).is_ok());
    }

    #[test]
    fn given_a_key_typed_wrongly_when_recovered_by_username_then_it_is_refused_before_anything_is_read(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        let second_key = make_vault_with_key(&slots, second, OTHER_PASSWORD);
        // One character changed: the key's check characters no longer match.
        let mut typo = second_key.clone();
        let last = typo.pop().unwrap();
        // O is read as 0, so neither may stand in for the other.
        typo.push(if matches!(last, '0' | 'O' | 'o') {
            '2'
        } else {
            '0'
        });
        for name in ["second", "nobody"] {
            reset_recovery_counters();
            crate::vault_registry::NAME_HASHES.with(|count| count.set(0));
            assert!(matches!(
                slots.recover_named(name, &typo, NEW_PASSWORD, || {}),
                Err(VaultError::RecoveryKeyTypo)
            ));
            // Nothing read, nothing tried, no name looked up: the answer is the same for any name.
            assert_eq!(recovery_counters(), (0, 0), "{name}");
            assert_eq!(crate::vault_registry::NAME_HASHES.with(Cell::get), 0);
        }
    }

    #[test]
    fn given_an_empty_username_when_recovered_then_it_is_the_default_vault() {
        let temp = tempfile::tempdir().unwrap();
        let (_second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        let third_key = make_vault_with_key(&slots, third, OTHER_PASSWORD);
        let (opened, replaced) = slots
            .recover_named("", &third_key, NEW_PASSWORD, || {})
            .unwrap();
        assert!(replaced);
        assert!(Arc::ptr_eq(&opened, slots.store_of(third).unwrap()));
    }

    #[test]
    fn given_a_named_attempt_in_flight_when_a_recovery_comes_then_it_is_busy_whatever_the_name() {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        let second_key = make_vault_with_key(&slots, second, OTHER_PASSWORD);
        let held = slots.begin_named_attempt().expect("the device is free");
        reset_recovery_counters();
        for name in ["second", "nobody", ""] {
            assert!(matches!(
                slots.recover_named(name, &second_key, NEW_PASSWORD, || {}),
                Err(VaultError::Busy)
            ));
        }
        assert_eq!(recovery_counters(), (0, 0));
        drop(held);
        assert!(slots
            .recover_named("second", &second_key, NEW_PASSWORD, || {})
            .is_ok());
    }

    // ---- erase by username (#489) ---------------------------------------------------------------

    /// The slot a username stands for in the registry file on disk, as a new run would read it.
    fn slot_on_disk(dir: &Path, name: &str) -> Option<SlotId> {
        Registry::load(dir)
            .unwrap()
            .unwrap()
            .slots_named(name)
            .first()
            .copied()
    }

    fn erase_confirmed(slots: &VaultSlots, name: &str) -> Result<(), VaultError> {
        let (_, target) = slots.named_store(name).ok_or(VaultError::NotFound)?;
        slots.set_aside_named(&target, name, target.replacement_fingerprint()?)
    }

    #[test]
    fn a_rebound_name_does_not_move_or_restore_either_vault_after_confirmation() {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, second);
        make_vault(&slots, third);
        let (_, target) = slots.named_store("Second").unwrap();
        let fingerprint = target.replacement_fingerprint().unwrap();
        let before_second = tree(&slot_home(temp.path(), second));
        let before_third = tree(&slot_home(temp.path(), third));
        Registry::update(
            temp.path(),
            || unreachable!(),
            |registry| {
                registry.set_name(second, Some("Renamed"))?;
                registry.set_name(third, Some("Second"))
            },
        )
        .unwrap();

        assert!(matches!(
            slots.set_aside_named(&target, "Second", fingerprint),
            Err(VaultError::NotFound)
        ));
        assert!(matches!(
            slots.restore_named(&target, "Second", false, &mut |_| panic!(
                "stale restore ran"
            )),
            Err(VaultError::NotFound)
        ));
        assert_eq!(tree(&slot_home(temp.path(), second)), before_second);
        assert_eq!(tree(&slot_home(temp.path(), third)), before_third);
    }

    #[test]
    fn switching_slots_prevents_first_vault_work_from_naming_the_new_current_slot() {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        let target = Arc::clone(slots.current());
        assert_eq!(slots.current_slot(), third);
        make_vault(&slots, second);
        let opened = slots.unlock_named("Second", PASSWORD, || {}).unwrap();
        opened.lock();

        assert!(matches!(
            slots.create_named(&target, "FAKE new name", PASSWORD, "FAKE Person", 1),
            Err(VaultError::Busy)
        ));
        assert!(matches!(
            slots.restore_named(&target, "FAKE new name", true, &mut |_| panic!(
                "stale first restore ran"
            )),
            Err(VaultError::Busy)
        ));
        assert_eq!(slot_on_disk(temp.path(), "Second"), Some(second));
        assert_eq!(slot_on_disk(temp.path(), "Third"), Some(third));
        assert_eq!(slot_on_disk(temp.path(), "FAKE new name"), None);
        assert_eq!(target.status().unwrap(), VaultStatus::Absent);
    }

    #[test]
    fn erasing_the_active_non_default_vault_selects_the_registered_default() {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, second);
        make_vault(&slots, third);
        slots
            .unlock_named("Second", PASSWORD, || {})
            .unwrap()
            .lock();
        assert_eq!(slots.current_slot(), second);

        erase_confirmed(&slots, "Second").unwrap();

        assert_eq!(slots.current_slot(), third);
        assert!(Arc::ptr_eq(slots.current(), slots.store_of(third).unwrap()));
        assert_eq!(slot_on_disk(temp.path(), "Second"), None);
    }

    #[test]
    fn a_failed_erase_registry_write_keeps_the_set_aside_vault_and_selects_the_default() {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault(&slots, second);
        make_vault(&slots, third);
        let target = slots.unlock_named("Second", PASSWORD, || {}).unwrap();
        target.lock();

        crate::vault_registry::FAIL_NEXT_SAVE.with(|fail| fail.set(true));
        erase_confirmed(&slots, "Second").unwrap();

        assert_eq!(slots.current_slot(), third);
        assert_eq!(target.status().unwrap(), VaultStatus::Absent);
        let destination = target.set_aside_folder().unwrap();
        let mut saved = fs::read_dir(destination).unwrap();
        let saved_vault = VaultStore::new(saved.next().unwrap().unwrap().path());
        assert!(saved.next().is_none());
        saved_vault.unlock(PASSWORD).unwrap();
        assert_eq!(slot_on_disk(temp.path(), "Second"), Some(second));

        // A new confirmation of the empty slot can now persist the pending name cleanup.
        erase_confirmed(&slots, "Second").unwrap();
        assert_eq!(slot_on_disk(temp.path(), "Second"), None);
        assert!(saved_vault.open_vault_id().is_some());
    }

    #[test]
    fn a_failed_first_restore_registry_write_leaves_no_live_vault_and_allows_named_retry() {
        use crate::vault::RestoreCredential;
        use crate::vault_source::StoreHandle;
        use std::io::Cursor;

        let temp = tempfile::tempdir().unwrap();
        let source = VaultStore::new(temp.path().join("source-vault"));
        source.create(PASSWORD, "FAKE Person", 1).unwrap();
        let mut backup = Vec::new();
        source.backup(&mut backup, 2).unwrap();
        let slots = Arc::new(slots_in(&temp.path().join("device")));
        let handle = StoreHandle::from_source(slots.clone()).pin();
        let target = handle.arc();
        let preview = target
            .inspect_backup(
                Cursor::new(backup.clone()),
                RestoreCredential::Passphrase(PASSWORD),
            )
            .unwrap();

        let restore = |before_commit: &mut BeforeVaultCommit<'_>| {
            target.restore_confirmed_before_commit(
                Cursor::new(backup.clone()),
                RestoreCredential::Passphrase(PASSWORD),
                &preview,
                before_commit,
            )
        };
        crate::vault_registry::FAIL_NEXT_SAVE.with(|fail| fail.set(true));
        let result = handle.restore_named("FAKE New", true, restore);

        assert!(matches!(result, Err(VaultError::Storage)));
        assert_eq!(slots.current_slot(), SlotId::Main);
        assert_eq!(target.status().unwrap(), VaultStatus::Absent);
        assert!(slots.named_store("FAKE New").is_none());

        handle.restore_named("FAKE New", true, restore).unwrap();
        assert_eq!(target.status().unwrap(), VaultStatus::Locked);
        let opened = handle.unlock_named("FAKE New", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&opened, target));
        assert_eq!(
            opened.snapshot().unwrap().profiles[0].display_name,
            "FAKE Person"
        );
    }

    #[test]
    fn given_three_vaults_when_one_is_erased_by_username_then_no_other_vault_folder_or_entry_changes(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        make_vault_with(&slots, third, PASSWORD);
        let main_before = tree(&slot_home(temp.path(), SlotId::Main));
        let third_before = tree(&slot_home(temp.path(), third));
        assert!(!main_before.is_empty() && !third_before.is_empty());

        let (slot, store) = slots.named_store("  SECOND ").unwrap();
        assert_eq!(slot, second);
        assert!(Arc::ptr_eq(&store, slots.store_of(second).unwrap()));
        erase_confirmed(&slots, "Second").unwrap();

        // The other vaults' folders are byte for byte as they were, and their entries too.
        assert_eq!(tree(&slot_home(temp.path(), SlotId::Main)), main_before);
        assert_eq!(tree(&slot_home(temp.path(), third)), third_before);
        assert_eq!(slot_on_disk(temp.path(), "Main"), Some(SlotId::Main));
        assert_eq!(slot_on_disk(temp.path(), "Third"), Some(third));
        let registry = Registry::load(temp.path()).unwrap().unwrap();
        assert_eq!(registry.slots(), vec![SlotId::Main, third]);
        assert_eq!(registry.default_slot(), Some(third));

        // The erased vault's username is free again, here and on disk, and opens nothing.
        assert_eq!(slot_on_disk(temp.path(), "Second"), None);
        assert!(slots.named_store("second").is_none());
        assert!(registry.name_has_room("Second").is_ok());
        assert!(matches!(
            slots.unlock_named("second", OTHER_PASSWORD, || {}),
            Err(VaultError::WrongPassphrase)
        ));
        // Set aside, not deleted: its folder holds what was moved, and no vault where it was.
        let set_aside = slots.store_of(second).unwrap().set_aside_folder().unwrap();
        assert_eq!(fs::read_dir(set_aside).unwrap().count(), 1);
        assert!(!slots.store_of(second).unwrap().holds_vault_header());

        // The others still open with their own passphrases.
        let main = slots.unlock_named("Main", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&main, slots.store_of(SlotId::Main).unwrap()));
        main.lock();
        let default = slots.unlock_named("third", PASSWORD, || {}).unwrap();
        assert!(Arc::ptr_eq(&default, slots.store_of(third).unwrap()));
    }

    #[test]
    fn given_the_default_vault_when_erased_by_username_then_its_entry_and_username_stay() {
        let temp = tempfile::tempdir().unwrap();
        let (second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        make_vault_with(&slots, second, OTHER_PASSWORD);
        make_vault_with(&slots, third, PASSWORD);
        let registry_before = fs::read(temp.path().join(FILE_NAME)).unwrap();
        let second_before = tree(&slot_home(temp.path(), second));

        let (slot, _) = slots.named_store("Third").unwrap();
        assert_eq!(slot, third);
        erase_confirmed(&slots, "Third").unwrap();

        // The screen sets a new vault up in its place, under the same username.
        assert!(!slots.store_of(third).unwrap().holds_vault_header());
        assert_eq!(
            fs::read(temp.path().join(FILE_NAME)).unwrap(),
            registry_before
        );
        assert_eq!(slot_on_disk(temp.path(), "Third"), Some(third));
        assert_eq!(tree(&slot_home(temp.path(), second)), second_before);
    }

    #[test]
    fn given_a_device_without_a_registry_when_its_vault_is_erased_by_username_then_nothing_is_written(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let slots = slots_in(temp.path());
        make_vault_with(&slots, SlotId::Main, PASSWORD);
        let (slot, _) = slots.named_store("Main").unwrap();
        assert_eq!(slot, SlotId::Main);
        erase_confirmed(&slots, "Main").unwrap();
        assert!(!slots.store_of(SlotId::Main).unwrap().holds_vault_header());
        assert!(!temp.path().join(FILE_NAME).exists());
    }

    #[test]
    fn given_an_unknown_username_then_no_vault_is_named_for_an_erase() {
        let temp = tempfile::tempdir().unwrap();
        let (_second, third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        assert!(slots.named_store("nobody").is_none());
        // An empty username is the default vault, as for an unlock.
        assert_eq!(slots.named_store("   ").unwrap().0, third);
    }

    #[test]
    fn given_an_attempt_by_username_in_flight_when_erased_then_busy_and_nothing_moves() {
        let temp = tempfile::tempdir().unwrap();
        let (second, _third) = three_vault_device(temp.path());
        let slots = slots_in(temp.path());
        make_vault_with(&slots, second, OTHER_PASSWORD);
        let registry_before = fs::read(temp.path().join(FILE_NAME)).unwrap();
        let second_before = tree(&slot_home(temp.path(), second));
        {
            let _attempt = slots.begin_named_attempt().unwrap();
            assert!(matches!(
                erase_confirmed(&slots, "Second"),
                Err(VaultError::Busy)
            ));
        }
        assert_eq!(
            fs::read(temp.path().join(FILE_NAME)).unwrap(),
            registry_before
        );
        assert_eq!(tree(&slot_home(temp.path(), second)), second_before);
        erase_confirmed(&slots, "Second").unwrap();
    }
}
