//! #12: genuine disk-full behaviour on a real, small filesystem. No injected error: the vault
//! home lives on a filesystem that these tests fill with `filler-*` files, so every write the
//! vault makes meets the kernel's own ENOSPC.
//!
//! Ignored by default. Run one case at a time with `MYCARLOS_DISKFULL_DIR` set to an empty folder
//! on a filesystem of at most 128 MiB (a tmpfs); a case refuses to fill anything larger. Every
//! filler is removed by a guard when the case ends, and the shell that runs the case removes any
//! `filler-*` left by a killed run.
//!
//! The patient name, documents and passphrase are made up for these tests.

use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::io::Cursor;
use std::rc::Rc;

const PASSWORD: &str = "lagoon-ferric-thistle-ember-552";
const CANARY: &[u8] = b"FAKE-DISKFULL-CANARY-plaintext-must-never-appear";
const NAME_CANARY: &str = "FAKE Diskfull Patient";
const MAX_FILESYSTEM: u64 = 128 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

fn log(line: impl AsRef<str>) {
    eprintln!("[diskfull] {}", line.as_ref());
}

/// The case's own folder on the small filesystem (removed with everything in it when the case
/// ends, panic included), or `None` when the variable is not set.
fn case_dir(name: &str) -> Option<(tempfile::TempDir, PathBuf)> {
    let Ok(base) = std::env::var("MYCARLOS_DISKFULL_DIR") else {
        log("MYCARLOS_DISKFULL_DIR is not set: skipped");
        return None;
    };
    let base = PathBuf::from(base);
    let total = filesystem_total(&base);
    assert!(
        total <= MAX_FILESYSTEM,
        "refusing to fill a filesystem of {total} bytes (at most {MAX_FILESYSTEM})"
    );
    let temp = tempfile::Builder::new()
        .prefix(&format!("{name}-"))
        .tempdir_in(&base)
        .unwrap();
    let dir = temp.path().to_path_buf();
    log(format!(
        "case {name}: filesystem {} MiB, free {} bytes",
        total / MIB,
        free(&dir)
    ));
    Some((temp, dir))
}

fn filesystem_total(dir: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).unwrap();
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is NUL-terminated and `stat` is a valid out-pointer.
    assert_eq!(unsafe { libc::statvfs(path.as_ptr(), &mut stat) }, 0);
    stat.f_blocks as u64 * stat.f_frsize as u64
}

fn free(dir: &Path) -> u64 {
    crate::disk_space::free_bytes(dir).unwrap()
}

type FillerList = Rc<RefCell<Vec<PathBuf>>>;

/// Filler files, removed when dropped.
#[derive(Default)]
struct Fillers(FillerList);

impl Fillers {
    /// Fills `dir`'s filesystem until `headroom` bytes stay free (`None`: until it is full).
    fn fill(&self, dir: &Path, headroom: Option<u64>) {
        fill_into(&self.0, dir, headroom);
    }

    // The fillers are this test's own `filler-*` files beside the vault home, never a vault file, so
    // they are not removed through remove_owned_file (#71), which only names the vault's own files.
    #[allow(clippy::disallowed_methods)]
    fn release(&self) {
        for path in self.0.borrow_mut().drain(..) {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for Fillers {
    fn drop(&mut self) {
        self.release();
    }
}

/// Adds a filler to `list` (whose owner removes it), as `Fillers::fill` describes.
fn fill_into(list: &FillerList, dir: &Path, headroom: Option<u64>) {
    {
        let path = dir.join(format!("filler-{}", list.borrow().len()));
        list.borrow_mut().push(path.clone());
        let mut file = File::create_new(&path).unwrap();
        let mut left = headroom.map(|keep| free(dir).saturating_sub(keep));
        let chunk = vec![0xa5_u8; MIB as usize];
        loop {
            let want = left.map_or(chunk.len() as u64, |left| left.min(chunk.len() as u64));
            if want == 0 {
                break;
            }
            match file.write(&chunk[..want as usize]) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(left) = left.as_mut() {
                        *left -= n as u64;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::StorageFull && headroom.is_none() => {
                    break
                }
                Err(error) => panic!("filling: {error}"),
            }
        }
        log(format!(
            "filled ({}): {} bytes free now",
            headroom.map_or("until full".to_owned(), |h| format!("leaving {h}")),
            free(dir)
        ));
    }
}

/// `length` bytes of a synthetic document, the canary repeated through it.
fn document(length: usize, seed: u8) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(length);
    let mut n = seed as u32;
    while bytes.len() < length {
        if bytes.len() % 4096 == 0 {
            bytes.extend_from_slice(CANARY);
        } else {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            bytes.push((n >> 16) as u8);
        }
    }
    bytes.truncate(length);
    bytes
}

fn source(name: &str, bytes: &[u8]) -> ImportSource {
    ImportSource {
        display_name: name.to_owned(),
        reader: Box::new(Cursor::new(bytes.to_vec())),
    }
}

/// Every file and folder below `dir`, fillers left out.
fn listing(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if folder == dir && name.starts_with("filler-") {
                continue;
            }
            let relative = entry
                .path()
                .strip_prefix(dir)
                .unwrap()
                .display()
                .to_string();
            if entry.file_type().unwrap().is_dir() {
                found.insert(format!("{relative}/"));
                pending.push(entry.path());
            } else {
                found.insert(format!(
                    "{relative} ({} bytes)",
                    entry.metadata().unwrap().len()
                ));
            }
        }
    }
    found
}

/// What changed below `dir`, as names without sizes (a manifest may be rewritten in place).
fn new_entries(before: &BTreeSet<String>, after: &BTreeSet<String>) -> Vec<String> {
    let names = |set: &BTreeSet<String>| -> BTreeSet<String> {
        set.iter()
            .map(|entry| entry.split(" (").next().unwrap().to_owned())
            .collect()
    };
    let (before, after) = (names(before), names(after));
    after.difference(&before).cloned().collect()
}

/// Files below `dir` that hold the document canary or the patient's name in the clear.
fn plaintext_in(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name().to_string_lossy().starts_with("filler-") {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                pending.push(entry.path());
                continue;
            }
            let bytes = fs::read(entry.path()).unwrap();
            let holds = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
            if holds(CANARY) || holds(NAME_CANARY.as_bytes()) {
                found.push(entry.path().display().to_string());
            }
        }
    }
    found
}

fn record_named(store: &VaultStore, name: &str) -> VaultRecord {
    store
        .snapshot()
        .unwrap()
        .records
        .into_iter()
        .find(|record| record.display_name == name)
        .unwrap_or_else(|| panic!("no record named {name}"))
}

/// Opens the vault the way a restarted app does, while the disk may still be full, and says
/// what happened. A full disk may refuse the unlock (NoSpace) but must not damage anything.
/// An unlock that has to repair a redundant slot and cannot write opens read-only, in
/// `WriteFailed` recovery ("a later unlock retries the repair"), where verifying for a backup is
/// refused; any other recovery reason would mean damage. `opens_and_verifies` then requires the
/// repair to succeed once there is room.
fn reopen_while_full(home: &Path) {
    let fresh = VaultStore::new(home.to_path_buf());
    let status = fresh.status();
    let unlocked = fresh.unlock(PASSWORD);
    let recovery = unlocked
        .as_ref()
        .ok()
        .map(|()| fresh.snapshot().unwrap().recovery);
    let verified = unlocked.as_ref().ok().map(|()| fresh.verify_for_backup());
    log(format!(
        "reopened while full: status {status:?}, unlock {unlocked:?}, recovery {recovery:?}, verify {verified:?}"
    ));
    assert!(matches!(unlocked, Ok(()) | Err(VaultError::NoSpace)));
    match (recovery, verified) {
        (None, None) => {}
        (Some(None), Some(verified)) => verified.unwrap(),
        (Some(Some(RecoveryReason::WriteFailed)), Some(verified)) => {
            assert!(matches!(verified, Err(VaultError::RecoveryMode)));
        }
        (recovery, verified) => {
            panic!("reopen while full: recovery {recovery:?}, verify {verified:?}")
        }
    }
    fresh.lock();
}

/// Opens the vault fresh with room again, verifies every object and compares the documents.
fn opens_and_verifies(home: &Path, expected: &[(&str, &[u8])]) {
    let fresh = VaultStore::new(home.to_path_buf());
    assert_eq!(fresh.status().unwrap(), VaultStatus::Locked);
    fresh.unlock(PASSWORD).unwrap();
    fresh.verify_for_backup().unwrap();
    let snapshot = fresh.snapshot().unwrap();
    assert_eq!(snapshot.recovery, None);
    assert_eq!(snapshot.records.len(), expected.len());
    for (name, bytes) in expected {
        let mut out = Vec::new();
        fresh
            .export(record_named(&fresh, name).id, &mut out)
            .unwrap();
        assert_eq!(&out[..], *bytes, "{name} reads back changed");
    }
    log(format!(
        "opened fresh, verified {} documents, contents equal",
        expected.len()
    ));
    fresh.lock();
}

#[test]
#[ignore = "fills a real small filesystem: run by hand with MYCARLOS_DISKFULL_DIR (#12)"]
fn an_import_that_meets_a_full_disk_midway_leaves_nothing_and_succeeds_with_room() {
    let Some((_temp, dir)) = case_dir("import") else {
        return;
    };
    let home = dir.join("home").join("vault");
    let store = VaultStore::new(home.clone());
    store.create(PASSWORD, NAME_CANARY, 1).unwrap();
    let profile = store.snapshot().unwrap().profiles[0].id;
    let first = document(256 * 1024, 1);
    store
        .import(profile, vec![], vec![source("first.pdf", &first)], 2)
        .unwrap();
    let before = listing(&dir);

    // A 12 MiB document with 3 MiB free: the write runs out part of the way through.
    let fillers = Fillers::default();
    fillers.fill(&dir, Some(3 * MIB));
    let second = document(12 * MIB as usize, 2);
    // ImportOutcome has no Debug: report which side came back, and the error if any.
    let outcome = store
        .import(profile, vec![], vec![source("second.pdf", &second)], 3)
        .map(|_| "imported");
    log(format!("import with 3 MiB free: {outcome:?}"));
    assert!(matches!(outcome, Err(VaultError::NoSpace)), "{outcome:?}");
    let left = new_entries(&before, &listing(&dir));
    log(format!("left behind by the failed import: {left:?}"));
    assert!(left.is_empty(), "the failed import left {left:?}");
    assert_eq!(plaintext_in(&dir), Vec::<String>::new());
    assert_eq!(store.snapshot().unwrap().records.len(), 1);
    store.lock();
    reopen_while_full(&home);

    fillers.release();
    log(format!("fillers removed: {} bytes free", free(&dir)));
    opens_and_verifies(&home, &[("first.pdf", &first)]);

    // With room again the same import works.
    let store = VaultStore::new(home.clone());
    store.unlock(PASSWORD).unwrap();
    let profile = store.snapshot().unwrap().profiles[0].id;
    let retried = store
        .import(profile, vec![], vec![source("second.pdf", &second)], 4)
        .unwrap();
    assert_eq!(retried.imported.len(), 1);
    store.lock();
    opens_and_verifies(&home, &[("first.pdf", &first), ("second.pdf", &second)]);
    assert_eq!(plaintext_in(&dir), Vec::<String>::new());
    log("CASE import: PASS");
}

#[test]
#[ignore = "fills a real small filesystem: run by hand with MYCARLOS_DISKFULL_DIR (#12)"]
fn a_backup_save_on_a_full_disk_keeps_the_previous_backup_and_succeeds_with_room() {
    let Some((_temp, dir)) = case_dir("backup") else {
        return;
    };
    let home = dir.join("home").join("vault");
    let backups = dir.join("backups");
    fs::create_dir(&backups).unwrap();
    let destination = backups.join("myCarlos backup.mcbackup");
    let store = VaultStore::new(home.clone());
    store.create(PASSWORD, NAME_CANARY, 1).unwrap();
    let profile = store.snapshot().unwrap().profiles[0].id;
    let (first, second) = (document(MIB as usize, 3), document(2 * MIB as usize, 4));
    store
        .import(
            profile,
            vec![],
            vec![source("first.pdf", &first), source("second.pdf", &second)],
            2,
        )
        .unwrap();
    // An earlier backup is already at the destination; a failed save must leave it whole.
    store.backup_atomic(&destination, 3).unwrap();
    let previous = fs::read(&destination).unwrap();
    let needed = store
        .backup_size_planned(&store.plan_backup(false).unwrap())
        .unwrap()
        .total_bytes;
    log(format!(
        "backup needs {needed} bytes; previous backup {} bytes",
        previous.len()
    ));
    let before = listing(&dir);

    // (a) Too little room from the start: refused before any byte is written.
    let fillers = Fillers::default();
    fillers.fill(&dir, Some(needed / 2));
    let outcome = store.backup_atomic(&destination, 4);
    log(format!(
        "backup with {} bytes free: {outcome:?}",
        free(&dir)
    ));
    assert!(matches!(outcome, Err(VaultError::NoSpace)), "{outcome:?}");
    assert_eq!(fs::read(&destination).unwrap(), previous);
    assert_eq!(new_entries(&before, &listing(&dir)), Vec::<String>::new());
    fillers.release();

    // (b) Room at the check, then another program fills the disk while the backup is written.
    fillers.fill(&dir, Some(needed + 512 * 1024));
    // The action holds only the list: `fillers` still owns (and removes) every filler.
    let (list, reached) = (fillers.0.clone(), Rc::new(Cell::new(false)));
    let (dir_for_action, reached_for_action) = (dir.clone(), reached.clone());
    AT_TEST_BOUNDARY.with(|slot| {
        *slot.borrow_mut() = Some((
            "save.backup.during",
            Box::new(move || {
                reached_for_action.set(true);
                fill_into(&list, &dir_for_action, None);
            }),
        ));
    });
    let outcome = store.backup_atomic(&destination, 5);
    AT_TEST_BOUNDARY.with(|slot| slot.borrow_mut().take());
    log(format!("backup that met a full disk midway: {outcome:?}"));
    assert!(reached.get(), "the disk was not filled during the save");
    assert!(matches!(outcome, Err(VaultError::NoSpace)), "{outcome:?}");
    assert_eq!(
        fs::read(&destination).unwrap(),
        previous,
        "the earlier backup changed"
    );
    let left = new_entries(&before, &listing(&dir));
    log(format!("left behind by the failed save: {left:?}"));
    assert!(left.is_empty(), "the failed save left {left:?}");
    assert_eq!(plaintext_in(&dir), Vec::<String>::new());
    store.lock();
    reopen_while_full(&home);

    fillers.release();
    log(format!("fillers removed: {} bytes free", free(&dir)));
    opens_and_verifies(&home, &[("first.pdf", &first), ("second.pdf", &second)]);

    // With room again the save works, and the new backup restores elsewhere.
    let store = VaultStore::new(home.clone());
    store.unlock(PASSWORD).unwrap();
    store.backup_atomic(&destination, 6).unwrap();
    store.lock();
    let saved = fs::read(&destination).unwrap();
    assert_ne!(saved, previous);
    assert!(!saved.windows(CANARY.len()).any(|w| w == CANARY));
    let restored_home = dir.join("restored").join("vault");
    let restored = VaultStore::new(restored_home.clone());
    restored
        .restore(
            File::open(&destination).unwrap(),
            RestoreCredential::Passphrase(PASSWORD),
            false,
        )
        .unwrap();
    opens_and_verifies(
        &restored_home,
        &[("first.pdf", &first), ("second.pdf", &second)],
    );
    assert_eq!(plaintext_in(&dir), Vec::<String>::new());
    log("CASE backup: PASS");
}

#[test]
#[ignore = "fills a real small filesystem: run by hand with MYCARLOS_DISKFULL_DIR (#12)"]
fn a_rename_and_a_move_on_a_full_disk_change_nothing_and_succeed_with_room() {
    let Some((_temp, dir)) = case_dir("rename-move") else {
        return;
    };
    let home = dir.join("home").join("vault");
    let store = VaultStore::new(home.clone());
    store.create(PASSWORD, NAME_CANARY, 1).unwrap();
    let first_person = store.snapshot().unwrap().profiles[0].id;
    let second_person = store.create_profile("FAKE Second Person", 2).unwrap();
    let letter = document(512 * 1024, 5);
    store
        .import(first_person, vec![], vec![source("letter.pdf", &letter)], 3)
        .unwrap();
    let record = record_named(&store, "letter.pdf").id;
    let before = listing(&dir);

    let fillers = Fillers::default();
    fillers.fill(&dir, None);
    let renamed = store.rename_record(record, "clinic letter.pdf");
    log(format!("rename on a full disk: {renamed:?}"));
    let moved = store.move_to_profile(vec![record], second_person, vec![]);
    log(format!(
        "move on a full disk: {:?}",
        moved.as_ref().map(|_| "moved")
    ));
    assert!(matches!(renamed, Err(VaultError::NoSpace)), "{renamed:?}");
    assert!(matches!(moved, Err(VaultError::NoSpace)));
    // The open vault shows what is on disk: neither change.
    let shown = record_named(&store, "letter.pdf");
    assert_eq!(shown.profile_id, first_person);
    let left = new_entries(&before, &listing(&dir));
    log(format!(
        "left behind by the failed rename and move: {left:?}"
    ));
    assert!(left.is_empty(), "left {left:?}");
    assert_eq!(plaintext_in(&dir), Vec::<String>::new());
    store.lock();
    reopen_while_full(&home);

    fillers.release();
    log(format!("fillers removed: {} bytes free", free(&dir)));
    opens_and_verifies(&home, &[("letter.pdf", &letter)]);
    let check = VaultStore::new(home.clone());
    check.unlock(PASSWORD).unwrap();
    assert_eq!(record_named(&check, "letter.pdf").profile_id, first_person);

    // With room again both work, and both are there after a restart.
    check.rename_record(record, "clinic letter.pdf").unwrap();
    check
        .move_to_profile(vec![record], second_person, vec![])
        .unwrap();
    check.lock();
    opens_and_verifies(&home, &[("clinic letter.pdf", &letter)]);
    let after = VaultStore::new(home.clone());
    after.unlock(PASSWORD).unwrap();
    assert_eq!(
        record_named(&after, "clinic letter.pdf").profile_id,
        second_person
    );
    after.lock();
    assert_eq!(plaintext_in(&dir), Vec::<String>::new());
    log("CASE rename-move: PASS");
}
