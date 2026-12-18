//! Where a command finds "the" vault (#357, step 2 of the "vault slots" design). Today the app has
//! one `VaultStore`; the multi-vault design gives the device several, one per slot, and only one of
//! them is the vault the screen is on. This module is the seam: every command, the idle thread and
//! the shutdown hook ask a [`StoreHandle`], which asks a [`VaultSource`] for the current store.
//!
//! With the one source here, [`SingleVault`], nothing changes: the handle derefs to the same
//! `Arc<VaultStore>` the app managed before, so a command's body is as it was and only its parameter
//! type changes (`State<'_, Arc<VaultStore>>` to `State<'_, StoreHandle>`). That change is made by
//! `scripts/vault-store-handle-codemod.py`, which is kept so it can be run again over a command a
//! later-merged change adds with the old type; `no_command_takes_the_store_directly` fails the build
//! until it is. The slot-aware source, the switch and the unlock path come in later steps.
//!
//! `current` returns a reference borrowed from the source, so a handle needs no unsafe code and no
//! lock to hand out a store; a source that can change which store is current keeps every store it has
//! made for as long as it lives (the single store lives as long as the app does, today).

use std::ops::Deref;
use std::sync::Arc;

use crate::vault::{BeforeVaultCommit, VaultError, VaultStore};
use crate::vault_registry::SlotId;

/// Where the vault that commands act on comes from.
pub(crate) trait VaultSource: Send + Sync + 'static {
    /// The vault commands act on now. A source that has several only changes which one this is while
    /// every one of them is locked.
    fn current(&self) -> &Arc<VaultStore>;

    /// Every store this source has made, for what must reach them all, such as stopping each store's
    /// document collection when the app exits.
    fn all(&self) -> Vec<Arc<VaultStore>>;

    /// Whether the disk holds, or may hold, a vault that [`VaultSource::all`] does not give: one the
    /// registry does not list (#357). True also when that cannot be told. The one vault has none.
    fn may_hold_unlisted(&self) -> bool {
        false
    }

    /// Called once a vault has locked: a source with several vaults moves the screen back to its
    /// default vault, running `stop_work` first if it does move (what the app was doing for the old
    /// vault, and what the OS offered the app, must not follow the owner into another vault). A
    /// refusal (a transfer is still winding down) leaves the screen where it was; the next lock
    /// tries again. The single vault has nowhere to go.
    fn return_to_default(&self, _stop_work: &mut dyn FnMut()) {}

    /// Unlocks the vault a typed `name` and `passphrase` stand for and makes it the current one,
    /// giving its store (see `VaultSlots::unlock_named`). With the one vault there is no name: an
    /// empty one is that vault's own passphrase unlock, and any other is "no such vault", reported
    /// as a wrong passphrase.
    fn unlock_named(
        &self,
        name: &str,
        passphrase: &str,
        _stop_work: &mut dyn FnMut(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        let store = self.current();
        if !crate::vault_registry::normalise_name(name).is_empty() {
            return Err(VaultError::WrongPassphrase);
        }
        store.unlock(passphrase)?;
        Ok(Arc::clone(store))
    }

    /// Opens the vault a typed `name` stands for with its recovery key, sets `new_passphrase`, and
    /// makes it the current one (see `VaultSlots::recover_named`), giving its store and whether the
    /// passphrase was replaced. With the one vault: a key typed wrongly is refused first, an empty
    /// name is that vault's own recovery, and any other is "no such vault", a wrong key.
    fn recover_named(
        &self,
        name: &str,
        recovery_key: &str,
        new_passphrase: &str,
        _stop_work: &mut dyn FnMut(),
    ) -> Result<(Arc<VaultStore>, bool), VaultError> {
        let store = self.current();
        crate::vault::decode_recovery_key(recovery_key)?;
        if !crate::vault_registry::normalise_name(name).is_empty() {
            return Err(VaultError::WrongRecoveryKey);
        }
        let replaced = store.recover(recovery_key, new_passphrase)?;
        Ok((Arc::clone(store), replaced))
    }

    /// The vault a typed username stands for, for an erase or a restore from the unlock screen (see
    /// `VaultSlots::named_store`). With the one vault, only an empty name is a vault: that one.
    fn named_store(&self, name: &str) -> Option<(SlotId, Arc<VaultStore>)> {
        crate::vault_registry::normalise_name(name)
            .is_empty()
            .then(|| (SlotId::Main, Arc::clone(self.current())))
    }

    /// Sets a vault aside after an erase by username was confirmed, and takes it off the device's
    /// list unless it is the default (see `VaultSlots::set_aside_named`). The one vault is the
    /// default: it is set aside, as an erase always did.
    fn set_aside_named(
        &self,
        target: &Arc<VaultStore>,
        _name: &str,
        expected: [u8; 32],
    ) -> Result<(), VaultError> {
        target.reset_confirmed(expected)
    }

    /// The folder a named erase's dialog points to for removing what was set aside: the same
    /// whatever username was typed, so the dialog says nothing about which usernames exist (each
    /// vault's own set-aside folder is under it). The one vault: its own set-aside folder.
    fn vaults_folder(&self) -> Option<std::path::PathBuf> {
        self.current().set_aside_folder()
    }

    /// Whether the screen's empty slot could be given the username `name` (see
    /// `VaultSlots::check_first_name`). The one vault has no usernames: any valid one is fine,
    /// and it is not kept.
    fn check_first_name(&self, _target: &Arc<VaultStore>, name: &str) -> Result<(), VaultError> {
        if crate::vault_registry::name_is_valid(name) {
            Ok(())
        } else {
            Err(VaultError::Invalid)
        }
    }

    /// Restores into the pinned destination while its registry binding is protected. For the
    /// single-vault source there is no registry; the restore still checks the destination itself.
    fn restore_named(
        &self,
        _target: &Arc<VaultStore>,
        _name: &str,
        _first: bool,
        restore: &mut dyn FnMut(&mut BeforeVaultCommit<'_>) -> Result<(), VaultError>,
    ) -> Result<(), VaultError> {
        restore(&mut || Ok(()))
    }

    /// Looks for vaults the registry does not list (see `VaultSlots::find_unlisted_vaults`). The
    /// one vault has none to find: nothing is searched or counted.
    fn find_unlisted_vaults(
        &self,
        _passphrase: &str,
        _before_try: &mut dyn FnMut() -> Result<(), u64>,
        _after_try: &mut dyn FnMut(crate::throttle::Outcome),
    ) -> Result<crate::vault_slots::FoundVaults, crate::vault_slots::FindError> {
        Ok(crate::vault_slots::FoundVaults::default())
    }

    /// Lists vaults a search found under the names the owner gave (see
    /// `VaultSlots::register_found`). The one vault has nothing to list: `Invalid`.
    fn register_found(
        &self,
        _named: &[(crate::vault_registry::SlotId, String)],
    ) -> Result<(), VaultError> {
        Err(VaultError::Invalid)
    }

    /// Adds a vault the owner will find by `name`, creates it with `passphrase` and its first
    /// person, and makes it the one the screen is on, on a trusted native confirmation, so it also
    /// works with the screen's vault locked (see `VaultSlots::add_vault_confirmed`). The one vault
    /// has nowhere to add one: the refusal is `Invalid`, nothing is written.
    fn add_vault_confirmed(
        &self,
        _confirm: &mut dyn FnMut() -> bool,
        _name: &str,
        _passphrase: &str,
        _initial_profile_name: &str,
        _now_ms: u64,
        _stop_work: &mut dyn FnMut(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        Err(VaultError::Invalid)
    }

    /// Whether a vault the registry does not list is on this device (a creation whose name was not
    /// written, a registry that was lost): such a vault is another vault for what a right
    /// passphrase may clear (#562 review). A doubt (a registry that cannot be read) is `true`. The
    /// one vault has no registry and nothing unlisted.
    /// Makes the screen's vault, which does not exist yet, and gives it the username `name`
    /// (#489): the device's first vault is opened by a username the person chose, as every vault
    /// added later is. A source with no registry has no usernames: refused, nothing made.
    fn create_named(
        &self,
        _target: &Arc<VaultStore>,
        _name: &str,
        _passphrase: &str,
        _initial_profile_name: &str,
        _now_ms: u64,
    ) -> Result<(), VaultError> {
        Err(VaultError::Invalid)
    }

    fn unlisted_vault_exists(&self) -> bool {
        false
    }

    /// How many vaults an add has made since the app started, listed or not, so that a caller can
    /// tell whether a refused add made one (see `VaultSlots::add_vault`).
    fn vaults_made(&self) -> usize {
        0
    }
}

/// The only vault the device has, as before: a source whose current store never changes. The app
/// itself uses `VaultSlots` now (one slot is the same thing); this is what the tests' mock apps and
/// the seam tests manage.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct SingleVault {
    store: Arc<VaultStore>,
}

impl VaultSource for SingleVault {
    fn current(&self) -> &Arc<VaultStore> {
        &self.store
    }

    fn all(&self) -> Vec<Arc<VaultStore>> {
        vec![Arc::clone(&self.store)]
    }
}

/// What the app manages and commands take (`State<'_, StoreHandle>`): a cheap handle that derefs to
/// the current store. Clones share the one source.
#[derive(Clone)]
pub(crate) struct StoreHandle {
    source: Arc<dyn VaultSource>,
    /// The store a pinned handle is fixed to (see [`StoreHandle::pin`]); `None` follows the source.
    pinned: Option<Arc<VaultStore>>,
}

impl StoreHandle {
    #[cfg_attr(not(test), allow(dead_code))] // used by `single`, which the mock apps use
    pub(crate) fn new(source: impl VaultSource) -> Self {
        Self {
            source: Arc::new(source),
            pinned: None,
        }
    }

    /// A handle over a source the caller keeps a share of (the document worker holds the same one).
    pub(crate) fn from_source(source: Arc<dyn VaultSource>) -> Self {
        Self {
            source,
            pinned: None,
        }
    }

    /// A handle fixed to the store that is current NOW. A command takes one at its start
    /// (`let store = store.pin();`, put there by the codemod), so every step of it, before and after
    /// an `await`, acts on the same vault even if the screen switches meanwhile: a command that
    /// began on vault A never finishes on vault B.
    pub(crate) fn pin(&self) -> Self {
        Self {
            source: Arc::clone(&self.source),
            pinned: Some(Arc::clone(self.arc())),
        }
    }

    /// A handle that follows the screen again, from one that may be pinned: for the rare step of a
    /// command that asks which vault the screen is on NOW, after a dialog during which it may have
    /// moved, and not which one it was on when the command began.
    pub(crate) fn following(&self) -> Self {
        Self {
            source: Arc::clone(&self.source),
            pinned: None,
        }
    }

    /// See [`VaultSource::return_to_default`]. Goes to the source even on a pinned handle: it is
    /// about where the screen goes, not about the store this command acts on.
    pub(crate) fn return_to_default(&self, mut stop_work: impl FnMut()) {
        self.source.return_to_default(&mut stop_work);
    }

    /// See [`VaultSource::unlock_named`]. Goes to the source even on a pinned handle: moving the
    /// screen to the vault the name stands for is its whole purpose.
    pub(crate) fn unlock_named(
        &self,
        name: &str,
        passphrase: &str,
        mut stop_work: impl FnMut(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        self.source.unlock_named(name, passphrase, &mut stop_work)
    }

    /// A handle pinned to the vault a typed username stands for, with its slot (see
    /// [`VaultSource::named_store`]); `None` when no vault has the username.
    pub(crate) fn named(&self, name: &str) -> Option<(SlotId, StoreHandle)> {
        self.source
            .named_store(name)
            .map(|(slot, store)| (slot, self.with_store(store)))
    }

    pub(crate) fn with_store(&self, store: Arc<VaultStore>) -> Self {
        Self {
            source: Arc::clone(&self.source),
            pinned: Some(store),
        }
    }

    /// See [`VaultSource::set_aside_named`]. Goes to the source even on a pinned handle.
    pub(crate) fn set_aside_named(&self, name: &str, expected: [u8; 32]) -> Result<(), VaultError> {
        self.source.set_aside_named(self.arc(), name, expected)
    }

    /// See [`VaultSource::vaults_folder`].
    pub(crate) fn vaults_folder(&self) -> Option<std::path::PathBuf> {
        self.source.vaults_folder()
    }

    /// See [`VaultSource::check_first_name`].
    pub(crate) fn check_first_name(&self, name: &str) -> Result<(), VaultError> {
        self.source.check_first_name(self.arc(), name)
    }

    /// See [`VaultSource::restore_named`].
    pub(crate) fn restore_named(
        &self,
        name: &str,
        first: bool,
        mut restore: impl FnMut(&mut BeforeVaultCommit<'_>) -> Result<(), VaultError>,
    ) -> Result<(), VaultError> {
        self.source
            .restore_named(self.arc(), name, first, &mut restore)
    }

    /// See [`VaultSource::recover_named`]. Goes to the source even on a pinned handle, as
    /// `unlock_named` does: it moves the screen to the vault the name stands for.
    pub(crate) fn recover_named(
        &self,
        name: &str,
        recovery_key: &str,
        new_passphrase: &str,
        mut stop_work: impl FnMut(),
    ) -> Result<(Arc<VaultStore>, bool), VaultError> {
        self.source
            .recover_named(name, recovery_key, new_passphrase, &mut stop_work)
    }

    /// See [`VaultSource::find_unlisted_vaults`].
    pub(crate) fn find_unlisted_vaults(
        &self,
        passphrase: &str,
        mut before_try: impl FnMut() -> Result<(), u64>,
        mut after_try: impl FnMut(crate::throttle::Outcome),
    ) -> Result<crate::vault_slots::FoundVaults, crate::vault_slots::FindError> {
        self.source
            .find_unlisted_vaults(passphrase, &mut before_try, &mut after_try)
    }

    /// See [`VaultSource::register_found`].
    pub(crate) fn register_found(
        &self,
        named: &[(crate::vault_registry::SlotId, String)],
    ) -> Result<(), VaultError> {
        self.source.register_found(named)
    }

    /// See [`VaultSource::add_vault_confirmed`]. Goes to the source even on a pinned handle: the new
    /// vault becomes the screen's.
    pub(crate) fn add_vault_confirmed(
        &self,
        mut confirm: impl FnMut() -> bool,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
        mut stop_work: impl FnMut(),
    ) -> Result<Arc<VaultStore>, VaultError> {
        self.source.add_vault_confirmed(
            &mut confirm,
            name,
            passphrase,
            initial_profile_name,
            now_ms,
            &mut stop_work,
        )
    }

    /// See [`VaultSource::create_named`]. Goes to the source: only it can write the username.
    pub(crate) fn create_named(
        &self,
        name: &str,
        passphrase: &str,
        initial_profile_name: &str,
        now_ms: u64,
    ) -> Result<(), VaultError> {
        self.source
            .create_named(self.arc(), name, passphrase, initial_profile_name, now_ms)
    }

    /// See [`VaultSource::unlisted_vault_exists`].
    pub(crate) fn unlisted_vault_exists(&self) -> bool {
        self.source.unlisted_vault_exists()
    }

    /// See [`VaultSource::vaults_made`].
    pub(crate) fn vaults_made(&self) -> usize {
        self.source.vaults_made()
    }

    /// A handle for the one vault the device has (the tests' mock apps).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn single(store: Arc<VaultStore>) -> Self {
        Self::new(SingleVault { store })
    }

    /// The current store as the `Arc` the old `State<Arc<VaultStore>>::inner()` gave, for the calls
    /// that take `&Arc<VaultStore>` (`run_blocking`, `after_open`) or clone it into a worker.
    pub(crate) fn arc(&self) -> &Arc<VaultStore> {
        self.pinned
            .as_ref()
            .unwrap_or_else(|| self.source.current())
    }

    /// Every store the source has made (see [`VaultSource::all`]).
    pub(crate) fn all(&self) -> Vec<Arc<VaultStore>> {
        self.source.all()
    }

    /// See [`VaultSource::may_hold_unlisted`].
    pub(crate) fn may_hold_unlisted(&self) -> bool {
        self.source.may_hold_unlisted()
    }
}

impl Deref for StoreHandle {
    type Target = Arc<VaultStore>;

    fn deref(&self) -> &Arc<VaultStore> {
        self.arc()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_a_single_vault_when_the_handle_is_used_then_it_is_that_store_every_time() {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("vault")));
        let handle = StoreHandle::single(Arc::clone(&store));
        // Derefs to the same Arc the app managed before: commands see no difference.
        assert!(Arc::ptr_eq(&*handle, &store));
        assert!(Arc::ptr_eq(&*handle.clone(), &store));
        let all = handle.all();
        assert_eq!(all.len(), 1);
        assert!(Arc::ptr_eq(&all[0], &store));
        // Method calls reach the store through the handle.
        assert!(handle.status().is_ok());
    }

    fn single_vault() -> (tempfile::TempDir, Arc<VaultStore>, StoreHandle) {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("vault")));
        let handle = StoreHandle::single(Arc::clone(&store));
        (temp, store, handle)
    }

    /// A device with one vault has no names: only the empty name is its vault, however the
    /// emptiness is typed, and any other name is nobody's.
    #[test]
    fn given_a_single_vault_when_a_name_is_asked_for_then_only_no_name_is_the_vault() {
        let (_temp, store, handle) = single_vault();
        for no_name in ["", "   ", "\t\n", "\u{200b}"] {
            let (slot, named) = handle
                .named(no_name)
                .unwrap_or_else(|| panic!("{no_name:?} is no name"));
            assert_eq!(slot, SlotId::Main, "{no_name:?}");
            assert!(Arc::ptr_eq(named.arc(), &store), "{no_name:?}");
        }
        for name in ["Sam", " sam ", "0"] {
            assert!(handle.named(name).is_none(), "{name:?}");
        }
    }

    /// With a name typed, a single vault refuses before it tries anything: the answer is the one a
    /// wrong passphrase gets, the vault's folder is not touched, and no work is stopped.
    #[test]
    fn given_a_single_vault_when_it_is_unlocked_by_a_name_then_it_refuses_without_trying() {
        let (temp, _store, handle) = single_vault();
        let mut stopped = 0;
        let refused = handle.unlock_named("Sam", "FAKE passphrase", || stopped += 1);
        assert!(matches!(refused, Err(VaultError::WrongPassphrase)));
        assert_eq!(stopped, 0);
        assert!(!temp.path().join("vault").exists());
    }

    /// A recovery key that is not a key is said first, with or without a name, and nothing is
    /// stopped or written for it.
    #[test]
    fn given_a_single_vault_when_a_mistyped_recovery_key_is_given_then_the_key_is_refused_first() {
        let (temp, _store, handle) = single_vault();
        let expected = std::mem::discriminant(
            &crate::vault::decode_recovery_key("not a recovery key").unwrap_err(),
        );
        for name in ["", "Sam"] {
            let mut stopped = 0;
            let refused = handle
                .recover_named(name, "not a recovery key", "FAKE new passphrase", || {
                    stopped += 1
                })
                .map(|_| ())
                .unwrap_err();
            assert_eq!(std::mem::discriminant(&refused), expected, "{name:?}");
            assert!(!matches!(refused, VaultError::WrongRecoveryKey), "{name:?}");
            assert_eq!(stopped, 0, "{name:?}");
        }
        assert!(!temp.path().join("vault").exists());
    }

    /// What only a device with several vaults can do, a single vault refuses or answers with
    /// nothing: no vault is added or created by name, none is found, none is registered, and it
    /// says it has none hidden and has made none.
    #[test]
    fn given_a_single_vault_when_more_vaults_are_asked_of_it_then_it_has_none_and_adds_none() {
        let (temp, _store, handle) = single_vault();
        assert!(!handle.may_hold_unlisted());
        assert!(!handle.unlisted_vault_exists());
        assert_eq!(handle.vaults_made(), 0);

        // A search finds nothing and never asks the throttle or tells it anything.
        let (mut asked, mut told) = (0, 0);
        let found = handle.find_unlisted_vaults(
            "FAKE passphrase",
            || {
                asked += 1;
                Ok(())
            },
            |_| told += 1,
        );
        assert_eq!(found.ok(), Some(crate::vault_slots::FoundVaults::default()));
        assert_eq!((asked, told), (0, 0));

        assert!(matches!(
            handle.register_found(&[(SlotId::Main, "Sam".to_owned())]),
            Err(VaultError::Invalid)
        ));
        assert!(matches!(
            handle.register_found(&[]),
            Err(VaultError::Invalid)
        ));
        // Adding a vault is refused before the person is asked to confirm and before work stops.
        let (mut confirmed, mut stopped) = (0, 0);
        let added = handle.add_vault_confirmed(
            || {
                confirmed += 1;
                true
            },
            "Sam",
            "FAKE passphrase",
            "FAKE person",
            1,
            || stopped += 1,
        );
        assert!(matches!(added, Err(VaultError::Invalid)));
        assert_eq!((confirmed, stopped), (0, 0));
        assert!(matches!(
            handle.create_named("Sam", "FAKE passphrase", "FAKE person", 1),
            Err(VaultError::Invalid)
        ));
        assert!(!temp.path().join("vault").exists());
    }

    /// A first name is checked by the name rules alone on a single vault: a name that can be a
    /// vault's name passes, and no name, or one past the length a name may have, does not.
    #[test]
    fn given_a_single_vault_when_a_first_name_is_checked_then_only_the_name_rules_decide() {
        let (_temp, _store, handle) = single_vault();
        assert!(handle.check_first_name("Sam").is_ok());
        assert!(handle.check_first_name("  Sam  Lee ").is_ok());
        for refused in ["", "   ", "\u{200b}"] {
            assert!(
                matches!(handle.check_first_name(refused), Err(VaultError::Invalid)),
                "{refused:?}"
            );
        }
        let too_long = "a".repeat(100_000);
        assert!(matches!(
            handle.check_first_name(&too_long),
            Err(VaultError::Invalid)
        ));
    }

    /// An erase by username on a single vault is the erase it always was: it needs the answer the
    /// dialog was shown for, sets that vault aside whatever name was typed, and a stale answer
    /// leaves the vault where it is.
    #[test]
    fn given_a_single_vault_when_an_erase_is_confirmed_then_only_the_shown_vault_is_set_aside() {
        let (temp, store, handle) = single_vault();
        let root = temp.path().join("vault");
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Sam", 1)
            .unwrap();
        store.lock();
        let (shown, _) = store.reset_target().unwrap();
        let mut stale = shown;
        stale[0] ^= 1;
        assert!(matches!(
            handle.set_aside_named("Sam", stale),
            Err(VaultError::Invalid)
        ));
        assert!(root.exists());
        handle.set_aside_named("Sam", shown).unwrap();
        assert!(!root.exists());
    }

    /// A restore on a single vault runs the restore once, with a commit step that always agrees,
    /// and passes its answer on; the vault's folder for set-aside vaults is the store's own.
    #[test]
    fn given_a_single_vault_when_a_backup_is_restored_then_the_restore_runs_once_and_its_answer_is_kept(
    ) {
        let (_temp, store, handle) = single_vault();
        let mut runs = 0;
        let done = handle.restore_named("Sam", true, |before_commit| {
            runs += 1;
            before_commit()
        });
        assert!(done.is_ok());
        assert_eq!(runs, 1);
        let failed = handle.restore_named("", false, |_| Err(VaultError::BackupUnreadable));
        assert!(matches!(failed, Err(VaultError::BackupUnreadable)));
        assert_eq!(handle.vaults_folder(), store.set_aside_folder());

        // Returning to the default vault is nothing to do: no work is stopped for it.
        let mut stopped = 0;
        handle.return_to_default(|| stopped += 1);
        assert_eq!(stopped, 0);
        assert!(Arc::ptr_eq(handle.arc(), &store));
    }

    /// A source with two stores that can change which is current, to see the handle follow it. It is
    /// shared with the test through an `Arc`, which is how a slot-aware source will be switched.
    struct Two {
        stores: [Arc<VaultStore>; 2],
        current: std::sync::atomic::AtomicUsize,
    }

    struct SharedTwo(Arc<Two>);

    impl VaultSource for SharedTwo {
        fn current(&self) -> &Arc<VaultStore> {
            let index = self.0.current.load(std::sync::atomic::Ordering::Acquire);
            &self.0.stores[index]
        }

        fn all(&self) -> Vec<Arc<VaultStore>> {
            self.0.stores.iter().map(Arc::clone).collect()
        }
    }

    #[test]
    fn given_a_source_that_changes_its_current_store_when_a_handle_is_used_then_it_follows() {
        let temp = tempfile::tempdir().unwrap();
        let first = Arc::new(VaultStore::new(temp.path().join("one")));
        let second = Arc::new(VaultStore::new(temp.path().join("two")));
        let two = Arc::new(Two {
            stores: [Arc::clone(&first), Arc::clone(&second)],
            current: std::sync::atomic::AtomicUsize::new(0),
        });
        let handle = StoreHandle::new(SharedTwo(Arc::clone(&two)));
        let shared = handle.clone();
        assert!(Arc::ptr_eq(&*handle, &first));
        // A clone shares the source, so a change shows through both.
        two.current.store(1, std::sync::atomic::Ordering::Release);
        assert!(Arc::ptr_eq(&*handle, &second));
        assert!(Arc::ptr_eq(&*shared, &second));
        assert_eq!(handle.all().len(), 2);
    }

    /// What `vault_reset` asks after its dialog: the command began on the first vault, the screen
    /// moved to the second meanwhile, and "is the vault to erase the one on screen?" must be
    /// answered for the second. The pinned handle alone would answer for the first.
    #[test]
    fn given_a_pinned_handle_when_the_source_switches_then_following_sees_the_new_store() {
        let temp = tempfile::tempdir().unwrap();
        let first = Arc::new(VaultStore::new(temp.path().join("one")));
        let second = Arc::new(VaultStore::new(temp.path().join("two")));
        let two = Arc::new(Two {
            stores: [Arc::clone(&first), Arc::clone(&second)],
            current: std::sync::atomic::AtomicUsize::new(0),
        });
        let handle = StoreHandle::from_source(Arc::new(SharedTwo(Arc::clone(&two))));
        let pinned = handle.pin();
        assert!(Arc::ptr_eq(pinned.following().arc(), &first));
        two.current.store(1, std::sync::atomic::Ordering::Release);
        // The control: the pin still holds the vault the command began on.
        assert!(Arc::ptr_eq(pinned.arc(), &first));
        assert!(Arc::ptr_eq(pinned.following().arc(), &second));
        // And it is no pin of its own: it goes on following.
        two.current.store(0, std::sync::atomic::Ordering::Release);
        assert!(Arc::ptr_eq(pinned.following().arc(), &first));
    }

    #[test]
    fn given_a_pinned_handle_when_the_source_switches_then_the_pin_keeps_its_store() {
        let temp = tempfile::tempdir().unwrap();
        let first = Arc::new(VaultStore::new(temp.path().join("one")));
        let second = Arc::new(VaultStore::new(temp.path().join("two")));
        let two = Arc::new(Two {
            stores: [Arc::clone(&first), Arc::clone(&second)],
            current: std::sync::atomic::AtomicUsize::new(0),
        });
        let handle = StoreHandle::from_source(Arc::new(SharedTwo(Arc::clone(&two))));
        let pinned = handle.pin();
        two.current.store(1, std::sync::atomic::Ordering::Release);
        assert!(Arc::ptr_eq(&*handle, &second));
        assert!(
            Arc::ptr_eq(&*pinned, &first),
            "a pin does not follow the switch"
        );
        assert!(Arc::ptr_eq(&*pinned.pin(), &first));
    }

    /// Every command takes the store through the handle: a command that still takes
    /// `State<'_, Arc<VaultStore>>` (or reads it with `app.state::<Arc<VaultStore>>()`) would keep
    /// working only while the device has one vault, and an app or test that still manages the bare
    /// `Arc<VaultStore>` would panic at the first command (the extraction acceptance test did). The
    /// scan covers every source file under `src/`, ignores white space and line breaks, and accepts
    /// any lifetime name and any path before `Arc` and `VaultStore`. Run
    /// `scripts/vault-store-handle-codemod.py` to fix a command.
    #[test]
    fn no_source_file_takes_or_manages_the_store_directly() {
        let mut offences = Vec::new();
        let mut folders = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(folder) = folders.pop() {
            for item in std::fs::read_dir(&folder).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && path
                        .file_name()
                        .is_some_and(|name| name != "vault_source.rs")
                {
                    let source = std::fs::read_to_string(&path).unwrap();
                    if let Some(found) = takes_store_directly(&source) {
                        offences.push(format!("{}: {found}", path.display()));
                    }
                }
            }
        }
        assert!(
            offences.is_empty(),
            "run scripts/vault-store-handle-codemod.py (and wrap a managed store in \
             StoreHandle::single): {offences:#?}"
        );
    }

    /// A command that takes the handle pins it first, so an `await` in the middle of it cannot move
    /// it to another vault. Run `scripts/vault-store-handle-codemod.py` to add the line.
    #[test]
    fn every_command_pins_the_store_before_anything_else() {
        let mut offences = Vec::new();
        let mut folders = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(folder) = folders.pop() {
            for item in std::fs::read_dir(&folder).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && path
                        .file_name()
                        .is_some_and(|name| name != "vault_source.rs")
                {
                    let source = std::fs::read_to_string(&path).unwrap();
                    offences.extend(
                        unpinned_commands(&source)
                            .into_iter()
                            .map(|name| format!("{}: {name}", path.display())),
                    );
                }
            }
        }
        assert!(
            offences.is_empty(),
            "no `let store = store.pin();` first: {offences:#?}"
        );
    }

    #[test]
    fn the_pin_scan_finds_a_command_without_the_pin_and_accepts_one_with_it() {
        let pinned = "async fn a(store: State<'_, StoreHandle>) -> R {\n    let store = store.pin();\n    run(store.arc()).await\n}";
        let bare = "async fn b(\n    store: State<'_, StoreHandle>,\n    x: u8,\n) -> R {\n    run(store.arc()).await\n}";
        let late = "fn c(vault: State<'_, StoreHandle>) -> R {\n    let n = 1;\n    let vault = vault.pin();\n    n\n}";
        let other = "fn d(picks: State<'_, Arc<PendingPicks>>) -> R {\n    picks.clear()\n}";
        assert!(unpinned_commands(pinned).is_empty());
        assert_eq!(unpinned_commands(bare), vec!["b".to_owned()]);
        assert_eq!(unpinned_commands(late), vec!["c".to_owned()]);
        assert!(unpinned_commands(other).is_empty());
        // The spellings a plain text match would miss: a path in front of `State`, a named
        // lifetime, a fully qualified handle type, an alias for `State`, a generic function (also
        // one whose bounds contain `->`), a helper that takes `&StoreHandle`, and the handle by value.
        for (name, source) in [
            ("pathed", "async fn pathed(on: bool, store: tauri::State<'_, StoreHandle>) -> R {\n    on\n}"),
            ("named", "fn named(store: State<'a, StoreHandle>) -> R {\n    run()\n}"),
            ("qualified", "fn qualified(store: State<'_, crate::vault_source::StoreHandle>) -> R {\n    run()\n}"),
            ("aliased", "fn aliased(store: S<'_, StoreHandle>) -> R {\n    run()\n}"),
            ("generic", "async fn generic<T: Send>(store: State<'_, StoreHandle>, x: T) -> R {\n    run()\n}"),
            ("arrow", "fn arrow<F: Fn() -> u8>(store: State<'_, StoreHandle>, f: F) -> R {\n    run()\n}"),
            ("helper", "fn helper(store: &StoreHandle) -> R {\n    run(store.arc())\n}"),
            ("owned", "fn owned(store: StoreHandle) -> R {\n    run(store.arc())\n}"),
        ] {
            assert_eq!(unpinned_commands(source), vec![name.to_owned()], "{name}");
        }
        for source in [
            "fn g<T: Send>(store: State<'_, StoreHandle>, x: T) -> R {\n    let store = store.pin();\n    x\n}",
            "fn h(store: &StoreHandle) -> R {\n    let store = store.pin();\n    run(store.arc())\n}",
            "fn i(store: &Arc<VaultStore>) -> R {\n    run(store)\n}",
            "trait T {\n    fn j(store: &StoreHandle);\n}",
        ] {
            assert!(unpinned_commands(source).is_empty(), "{source}");
        }
    }

    /// The functions in `source` with a parameter whose type is the handle (`State<'_, StoreHandle>`
    /// in any spelling, `&StoreHandle` or `StoreHandle`) and that do not begin with
    /// `let <name> = <name>.pin();` for that parameter.
    fn unpinned_commands(source: &str) -> Vec<String> {
        let bytes = source.as_bytes();
        let mut found = Vec::new();
        for (at, _) in source.match_indices("fn ") {
            if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                continue;
            }
            let rest = &source[at + 3..];
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                continue;
            }
            // After the name: optional generics (balanced, `->` inside a bound is not a bracket),
            // then the parameter list up to its matching parenthesis.
            let after_name = rest.trim_start()[name.len()..].trim_start();
            let Some(params_at) = skip_generics(after_name) else {
                continue;
            };
            let Some(list) = after_name[params_at..].strip_prefix('(') else {
                continue;
            };
            let Some(close) = matching_close(list, '(', ')') else {
                continue;
            };
            let params = &list[..close];
            let tail = &list[close + 1..];
            // A declaration with no body (`fn x(..);`) has nothing to begin with.
            let (Some(brace), semicolon) = (tail.find('{'), tail.find(';')) else {
                continue;
            };
            if semicolon.is_some_and(|semi| semi < brace) {
                continue;
            }
            let body: String = tail[brace + 1..]
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(80)
                .collect();
            for param in split_top_level(params) {
                let compact: String = param.chars().filter(|c| !c.is_whitespace()).collect();
                let Some(colon) = single_colon(&compact) else {
                    continue;
                };
                let (param_name, ty) = (&compact[..colon], &compact[colon + 1..]);
                if is_handle_type(ty)
                    && !body.starts_with(&format!("let{param_name}={param_name}.pin();"))
                {
                    found.push(name.clone());
                    break;
                }
            }
        }
        found
    }

    /// Whether `ty` (no white space) is the handle: `StoreHandle`, `&StoreHandle`, `&'a mut
    /// StoreHandle`, or one wrapper with a lifetime around it (`State<'_, path::StoreHandle>`).
    fn is_handle_type(ty: &str) -> bool {
        let core = ty.trim_end_matches('>');
        core.ends_with("StoreHandle")
            && !ty.contains("Arc<")
            && (ty.starts_with('&') || ty.contains("<'") || !ty.contains('<'))
    }

    /// The offset of the `(` after optional generics, or `None` when there is none.
    fn skip_generics(text: &str) -> Option<usize> {
        if !text.starts_with('<') {
            return text.starts_with('(').then_some(0);
        }
        let mut depth = 0usize;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            match chars[i].1 {
                '-' if chars.get(i + 1).is_some_and(|(_, c)| *c == '>') => i += 1,
                '<' => depth += 1,
                '>' => {
                    depth -= 1;
                    if depth == 0 {
                        let after = chars.get(i + 1).map_or(text.len(), |(at, _)| *at);
                        let rest = text[after..].trim_start();
                        return rest.starts_with('(').then(|| text.len() - rest.len());
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// The offset of the bracket closing an already-opened `open`.
    fn matching_close(text: &str, open: char, close: char) -> Option<usize> {
        let mut depth = 1usize;
        for (index, c) in text.char_indices() {
            if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
        }
        None
    }

    /// The parameters of a list, split at commas that are not inside brackets (`->` is not one).
    fn split_top_level(list: &str) -> Vec<&str> {
        let mut parts = Vec::new();
        let (mut depth, mut start) = (0i32, 0usize);
        let chars: Vec<(usize, char)> = list.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            match chars[i].1 {
                '-' if chars.get(i + 1).is_some_and(|(_, c)| *c == '>') => i += 1,
                '(' | '[' | '<' => depth += 1,
                ')' | ']' | '>' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&list[start..chars[i].0]);
                    start = chars[i].0 + 1;
                }
                _ => {}
            }
            i += 1;
        }
        parts.push(&list[start..]);
        parts
    }

    /// The offset of the first `:` that is not half of a `::`.
    fn single_colon(text: &str) -> Option<usize> {
        let bytes = text.as_bytes();
        (0..bytes.len()).find(|&i| {
            bytes[i] == b':' && bytes.get(i + 1) != Some(&b':') && (i == 0 || bytes[i - 1] != b':')
        })
    }

    #[test]
    fn the_scan_finds_every_spelling_of_the_old_type_and_leaves_the_new_one_alone() {
        for old in [
            "fn f(store: State<'_, Arc<VaultStore>>) {}",
            "fn f(store: State<'a,Arc<crate::vault::VaultStore>>) {}",
            "fn f(store: State<\n    '_,\n    std::sync::Arc<vault::VaultStore>,\n>) {}",
            "fn f(store: State<Arc<VaultStore>>) {}",
            "let s = app.state::<Arc<VaultStore>>();",
            "let s = app . state :: < Arc < VaultStore > > ();",
            "tauri::test::mock_builder().manage(Arc::clone(&store)).build()",
            "app.manage(Arc::new(VaultStore::new(root)));",
            "app.manage(\n    Arc::new(crate::vault::VaultStore::new(root)),\n);",
            "app.manage(store);",
        ] {
            assert!(takes_store_directly(old).is_some(), "{old}");
        }
        for fine in [
            "fn f(store: State<'_, StoreHandle>) {}",
            "fn f(picks: State<'_, Arc<PendingPicks>>) {}",
            "let s = app.state::<StoreHandle>();",
            "app.manage(StoreHandle::single(Arc::clone(&store)));",
            "app.manage(Arc::clone(&picks));",
            "fn g(store: &Arc<VaultStore>) {}",
        ] {
            assert!(takes_store_directly(fine).is_none(), "{fine}");
        }
    }

    /// The first spelling of the old type, or of a managed bare store, in `source`.
    fn takes_store_directly(source: &str) -> Option<String> {
        // No white space, and no trailing comma in a type argument list (`Arc<..>,>`).
        let text: String = source
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .replace(",>", ">");
        for opener in ["State<", "state::<"] {
            for (at, _) in text.match_indices(opener) {
                let rest = &text[at + opener.len()..];
                // The type argument ends at the first `>>`: `Arc<..VaultStore>>`.
                if let Some(end) = rest.find(">>") {
                    let argument = &rest[..end];
                    if argument.contains("Arc<") && argument.ends_with("VaultStore") {
                        return Some(format!("{opener}{argument}>>"));
                    }
                }
            }
        }
        for manage in [
            ".manage(Arc::clone(&store))",
            ".manage(store)",
            "manage(Arc::new(",
        ] {
            for (at, _) in text.match_indices(manage) {
                let rest = &text[at..text.len().min(at + 80)];
                if manage != "manage(Arc::new(" || rest.contains("VaultStore::new") {
                    return Some(manage.to_owned());
                }
            }
        }
        None
    }
}
