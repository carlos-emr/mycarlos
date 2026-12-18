//! Keeps the app's data out of device backups on iOS (#422, App Store guideline 5.1.3(ii): no
//! personal health information in iCloud).
//!
//! The vault, its manifests and the files beside it are ciphertext, but a backup would still copy
//! them to iCloud or a computer: the vault's existence, sizes and dates, and the header that
//! holds the key wrapping. The patient's own copy is the encrypted backup file they choose to
//! save (`vault_backup_*`), not an operating-system backup (PRIVACY_NOTICE_DRAFT.md).
//!
//! iOS excludes a file or folder from backups when it carries the attribute
//! `com.apple.MobileBackup` = 1, which is what `URLResourceValues.isExcludedFromBackup` sets
//! (Apple QA1719). A folder's flag covers everything inside it, files made later included, so
//! one call on the app's data folder at start is enough. Android is handled by the manifest
//! (`configure-android-security.mjs`); Windows and Linux have no such attribute and nothing is done.
//!
//! On a Mac the patient chooses (#696, Ben's decision): Settings > Preferences > "Include in Time
//! Machine", off unless they turn it on, so by default the data folder is kept out of Time Machine
//! as it is kept out of iCloud on iOS. The folder carries `NSURLIsExcludedFromBackupKey`, which
//! Time Machine honours for the folder and all it holds. The choice is kept in the data folder
//! (`time-machine-v1.json`); a missing or unreadable file reads as off. While it is off the
//! exclusion is enforced as on iOS: a vault is not created or opened while it cannot be set.

use crate::vault::VaultError;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder to keep out of backups, set once at start (`configure`).
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Remembers the folder and excludes it. An error here does not stop the app from starting:
/// creating, unlocking and recovering a vault call `ensure`, which refuses while it fails.
pub(crate) fn configure(dir: PathBuf) -> Result<(), VaultError> {
    let _ = DATA_DIR.set(dir);
    ensure()
}

/// Ben's decision: the vault stays out of Apple backups, so when the flag cannot be set the vault
/// is neither created nor opened ("This phone could not keep the vault out of device backups; try
/// again"). The flag is set again on every call, so a failure that goes away stops refusing. Off iOS
/// it is the no-op `keep_out_of_device_backups` is.
pub(crate) fn ensure() -> Result<(), VaultError> {
    ensure_using(|| match DATA_DIR.get() {
        Some(dir) => keep_out_of_device_backups(dir),
        // No folder configured (tests, or before setup): nothing to exclude.
        None => Ok(()),
    })
}

fn ensure_using(attempt: impl FnOnce() -> io::Result<()>) -> Result<(), VaultError> {
    attempt().map_err(|_| VaultError::BackupExclusionFailed)
}

/// The attribute iOS reads as "exclude this from backups".
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
const IOS_EXCLUDE_ATTRIBUTE: &str = "com.apple.MobileBackup";

/// Excludes `dir` (made if it is missing) and all it will hold from iOS backups, and on a Mac from
/// Time Machine unless the patient chose to include it. Nothing on any other platform.
pub(crate) fn keep_out_of_device_backups(dir: &Path) -> io::Result<()> {
    #[cfg(target_os = "ios")]
    {
        std::fs::create_dir_all(dir)?;
        set_flag(dir, IOS_EXCLUDE_ATTRIBUTE)?;
        // Read back: a flag that did not stick is reported, not assumed.
        if flag_is_set(dir, IOS_EXCLUDE_ATTRIBUTE)? {
            Ok(())
        } else {
            Err(io::Error::other("the backup exclusion flag did not stick"))
        }
    }
    #[cfg(target_os = "macos")]
    {
        std::fs::create_dir_all(dir)?;
        ensure_on_mac_using(dir, time_machine_included(dir), apply_on_mac)
    }
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    {
        let _ = dir;
        Ok(())
    }
}

// --- The Mac's choice (#696) -----------------------------------------------------------------

/// The file, in the data folder, that holds the patient's Time Machine choice.
const MAC_CHOICE_FILE: &str = "time-machine-v1.json";
const MAC_CHOICE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MacChoiceFile {
    version: u32,
    included: bool,
}

/// What the Preferences row shows: whether there is a choice to make here (a Mac), the choice, and
/// whether a folder the patient chose to include is still left out of Time Machine (`left_out`:
/// its exclusion could not be removed, or could not be read back), so the switch never says more
/// than is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TimeMachineStatus {
    supported: bool,
    included: bool,
    left_out: bool,
}

/// Whether the patient chose to include the data folder in Time Machine. Off when the file is
/// missing, damaged or of another version: the exclusion is the default.
fn time_machine_included(dir: &Path) -> bool {
    std::fs::read(dir.join(MAC_CHOICE_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<MacChoiceFile>(&bytes).ok())
        .is_some_and(|file| file.version == MAC_CHOICE_VERSION && file.included)
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn save_time_machine_choice(dir: &Path, included: bool) -> io::Result<()> {
    use atomicwrites::{AllowOverwrite, AtomicFile};
    use std::io::Write;
    let text = serde_json::to_vec(&MacChoiceFile {
        version: MAC_CHOICE_VERSION,
        included,
    })
    .map_err(io::Error::other)?;
    std::fs::create_dir_all(dir)?;
    AtomicFile::new(dir.join(MAC_CHOICE_FILE), AllowOverwrite)
        .write(|file| file.write_all(&text))
        .map_err(|error| io::Error::other(error.to_string()))
}

/// The choice as the Preferences row shows it. Off a Mac there is none to make.
pub(crate) fn time_machine_status() -> TimeMachineStatus {
    status_for(
        cfg!(target_os = "macos"),
        DATA_DIR.get().map(PathBuf::as_path),
        folder_excluded,
    )
}

/// Whether the folder carries the Time Machine exclusion now, as Foundation reads it back.
#[cfg(target_os = "macos")]
fn folder_excluded(dir: &Path) -> io::Result<bool> {
    mac::is_excluded(dir)
}

/// Off a Mac there is no exclusion to read (and no choice: `status_for` never asks).
#[cfg(not(target_os = "macos"))]
fn folder_excluded(_dir: &Path) -> io::Result<bool> {
    Ok(false)
}

/// The status from the saved choice and, when the choice is "include", the folder's flag read back
/// with `excluded`. A flag that cannot be read counts as still left out: the switch must not say
/// Time Machine has the vault when that is not known.
fn status_for(
    mac: bool,
    dir: Option<&Path>,
    excluded: impl Fn(&Path) -> io::Result<bool>,
) -> TimeMachineStatus {
    let Some(dir) = dir.filter(|_| mac) else {
        return TimeMachineStatus {
            supported: false,
            included: false,
            left_out: false,
        };
    };
    let included = time_machine_included(dir);
    TimeMachineStatus {
        supported: true,
        included,
        left_out: included && excluded(dir).unwrap_or(true),
    }
}

/// Saves the patient's choice and applies it to the data folder. A Mac only.
pub(crate) fn set_time_machine(included: bool) -> Result<TimeMachineStatus, VaultError> {
    #[cfg(target_os = "macos")]
    {
        let dir = DATA_DIR.get().ok_or(VaultError::Storage)?;
        set_choice_using(dir, included, apply_on_mac)?;
        Ok(time_machine_status())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = included;
        Err(VaultError::Storage)
    }
}

/// Saves `included`, then applies it with `apply`. Turning it on is kept even when the folder could
/// not be put back into Time Machine: the status then reads the flag back and reports the folder as
/// still left out (`left_out`), Preferences says so, and every start tries again (`ensure`).
/// Turning it off is kept even when the exclusion could not be set: the vault then refuses to open
/// (`ensure`) until it can be, as on iOS, and the refusal is reported here too.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn set_choice_using(
    dir: &Path,
    included: bool,
    apply: impl Fn(&Path, bool) -> io::Result<()>,
) -> Result<(), VaultError> {
    save_time_machine_choice(dir, included).map_err(|_| VaultError::Storage)?;
    match apply(dir, included) {
        Ok(()) => Ok(()),
        // Reported through the status's `left_out`, which reads the flag itself.
        Err(_) if included => Ok(()),
        Err(_) => Err(VaultError::BackupExclusionFailed),
    }
}

/// What `ensure` does on a Mac: a folder the patient chose to include that cannot be put back into
/// Time Machine is not a reason to refuse the vault. It stays out of Time Machine, so it is only
/// ever LESS backed up than chosen, never more, and Preferences says so (`left_out`). An exclusion
/// that cannot be set is a reason to refuse.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn ensure_on_mac_using(
    dir: &Path,
    included: bool,
    apply: impl Fn(&Path, bool) -> io::Result<()>,
) -> io::Result<()> {
    match apply(dir, included) {
        Err(_) if included => Ok(()),
        other => other,
    }
}

/// Sets the Time Machine exclusion of `dir` to the opposite of `included`, and reads it back: an
/// exclusion that did not stick is reported, not assumed.
#[cfg(target_os = "macos")]
fn apply_on_mac(dir: &Path, included: bool) -> io::Result<()> {
    let excluded = !included;
    mac::set_excluded(dir, excluded)?;
    if mac::is_excluded(dir)? == excluded {
        Ok(())
    } else {
        Err(io::Error::other("the Time Machine exclusion did not stick"))
    }
}

/// `NSURLIsExcludedFromBackupKey` on the folder's file URL (Foundation; what `tmutil addexclusion`
/// sets without `-p`): Time Machine leaves the folder and everything in it out.
#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSNumber, NSString, NSURLIsExcludedFromBackupKey, NSURL};
    use std::io;
    use std::path::Path;

    fn url(dir: &Path) -> io::Result<Retained<NSURL>> {
        let path = dir
            .to_str()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(NSURL::fileURLWithPath_isDirectory(
            &NSString::from_str(path),
            true,
        ))
    }

    pub(super) fn set_excluded(dir: &Path, excluded: bool) -> io::Result<()> {
        let url = url(dir)?;
        let value = NSNumber::numberWithBool(excluded);
        let value: &AnyObject = value.as_ref();
        // SAFETY: the key's value is an NSNumber holding a BOOL, as Foundation documents it.
        unsafe { url.setResourceValue_forKey_error(Some(value), NSURLIsExcludedFromBackupKey) }
            .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
    }

    pub(super) fn is_excluded(dir: &Path) -> io::Result<bool> {
        let url = url(dir)?;
        let mut value: Option<Retained<AnyObject>> = None;
        // SAFETY: as above: the value read back is an NSNumber (or nothing), checked below.
        unsafe { url.getResourceValue_forKey_error(&mut value, NSURLIsExcludedFromBackupKey) }
            .map_err(|error| io::Error::other(error.localizedDescription().to_string()))?;
        Ok(value
            .and_then(|value| value.downcast::<NSNumber>().ok())
            .is_some_and(|number| number.boolValue()))
    }
}

/// Sets the one-byte flag attribute `name` to 1 on `path`, as iOS expects for its backup flag.
#[cfg(any(target_os = "ios", all(test, unix)))]
fn set_flag(path: &Path, name: &str) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let name = CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let value = [1u8];
    // SAFETY: both strings are NUL-terminated and `value` is one readable byte.
    #[cfg(target_vendor = "apple")]
    let status = unsafe {
        libc::setxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    // SAFETY: as above.
    #[cfg(not(target_vendor = "apple"))]
    let status = unsafe {
        libc::setxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Whether the one-byte flag attribute `name` on `path` is set to 1.
#[cfg(any(target_os = "ios", all(test, unix)))]
fn flag_is_set(path: &Path, name: &str) -> io::Result<bool> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let name = CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut value = [0u8; 4];
    // SAFETY: both strings are NUL-terminated and `value` is four writable bytes.
    #[cfg(target_vendor = "apple")]
    let length = unsafe {
        libc::getxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    // SAFETY: as above.
    #[cfg(not(target_vendor = "apple"))]
    let length = unsafe {
        libc::getxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
        )
    };
    if length < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(length == 1 && value[0] == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_attribute_is_the_one_ios_reads_as_excluded_from_backup() {
        assert_eq!(IOS_EXCLUDE_ATTRIBUTE, "com.apple.MobileBackup");
    }

    #[test]
    fn a_failed_exclusion_refuses_and_a_later_success_stops_refusing() {
        let fail = || Err(io::Error::other("FAKE the attribute could not be set"));
        assert!(matches!(
            ensure_using(fail),
            Err(VaultError::BackupExclusionFailed)
        ));
        // Retried on every call: nothing is remembered between them.
        assert!(ensure_using(|| Ok(())).is_ok());
        assert!(matches!(
            ensure_using(fail),
            Err(VaultError::BackupExclusionFailed)
        ));
    }

    #[test]
    fn the_refusal_is_said_in_its_own_words() {
        let public = crate::PublicError::from(VaultError::BackupExclusionFailed);
        assert_eq!(public.code, "backup_exclusion_failed");
        // A Mac names Time Machine and the switch shown under it; the phone's words are iOS's.
        let expected = if cfg!(target_os = "macos") {
            "timeMachine.excludeFailed"
        } else {
            "native.backupExclusionFailed"
        };
        assert_eq!(public.message_key, expected);
        assert!(crate::ui_text_ids::MessageId::from_legacy_key(public.message_key).is_some());
    }

    /// Creating, unlocking, recovering and restoring a vault refuse before anything is read or
    /// written: right after the store is pinned (the multi-vault seam's first statement, which
    /// `vault_source` pins), and before the store is used.
    #[test]
    fn the_commands_that_open_a_vault_refuse_before_touching_it() {
        let lib = include_str!("lib.rs");
        for command in [
            "vault_create",
            "vault_unlock",
            "vault_recover",
            "vault_restore",
        ] {
            let start = lib
                .find(&format!("async fn {command}(\n"))
                .unwrap_or_else(|| panic!("{command} exists"));
            // The whole function: its first use of the store can sit well down it (a restore by
            // username is metered before it looks the username up).
            let body = &lib[start..];
            let body = &body[..body.find("\n}\n").expect("the function ends")];
            let pin = body
                .find("let store = store.pin();")
                .expect("it pins the store");
            let guard = body
                .find("backup_exclusion::ensure()")
                .unwrap_or_else(|| panic!("{command} calls the guard"));
            assert!(pin < guard, "{command}: the store is pinned first");
            // A command can also hand the store to a blocking task (`store.clone()`, as
            // `vault_create` does for a vault made with a username).
            let used = body
                .find("store.arc()")
                .into_iter()
                .chain(body.find("run_blocking("))
                .chain(body.find("store.clone()"))
                // A restore by vault username first reads the pinned store to choose its vault.
                .chain(body.find("restore_target(&store"))
                .min()
                .expect("it uses the store");
            assert!(
                guard < used,
                "{command}: the guard comes before the store is used"
            );
        }
    }

    /// A slot-creating command writes a new vault into the folder too. None exists yet (the
    /// registry's `add_slot` is not a command), so this fails when one is added, as a reminder to
    /// call `backup_exclusion::ensure()` first in it and to list it in the test above.
    #[test]
    fn no_command_creates_a_vault_slot_without_the_guard_yet() {
        let lib = include_str!("lib.rs");
        let production = lib.split("#[cfg(test)]").next().unwrap();
        assert!(
            !production.contains(".add_slot("),
            "a command now adds a vault slot: call backup_exclusion::ensure() first in it and add it \
             to the_commands_that_open_a_vault_refuse_before_touching_it"
        );
    }

    /// What creating, unlocking and recovering a vault actually call (`ensure`), before and after
    /// start-up remembers the data folder (`configure`): off iOS neither refuses, and the folder is
    /// not made or touched. The only test that sets the folder; off iOS that changes nothing for
    /// the other tests in this binary, which call `ensure` through the vault commands. The folder
    /// stays set after this test's temporary directory is deleted: where `ensure` makes the folder
    /// (iOS, and a Mac once #696 is in), a later `ensure` in the binary makes it again under the
    /// system's temporary folder, which is harmless; no iOS job runs these tests.
    #[test]
    fn ensure_accepts_before_and_after_the_data_folder_is_configured_off_ios() {
        let temp = tempfile::tempdir().unwrap();
        let data_home = temp.path().join("FAKE-data-home");
        // Nothing configured yet: no other test calls `configure`.
        assert!(ensure().is_ok());
        assert!(configure(data_home.clone()).is_ok());
        assert!(ensure().is_ok());
        // As `nothing_changes_off_ios` will say once the Mac's Time Machine choice (#696) is in:
        // a Mac makes the folder too.
        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
        assert!(!data_home.exists(), "only iOS and a Mac make the folder");
    }

    #[test]
    fn nothing_changes_off_ios() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("not-made");
        keep_out_of_device_backups(&missing).unwrap();
        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
        assert!(!missing.exists(), "only iOS and a Mac make the folder");
    }

    // --- The Mac's choice (#696): the file and the rules run everywhere; Foundation only on a Mac.

    #[test]
    fn the_time_machine_choice_is_off_unless_saved_on() {
        let temp = tempfile::tempdir().unwrap();
        assert!(!time_machine_included(temp.path()), "no file: off");
        save_time_machine_choice(temp.path(), true).unwrap();
        assert!(time_machine_included(temp.path()));
        save_time_machine_choice(temp.path(), false).unwrap();
        assert!(!time_machine_included(temp.path()));
        for damaged in [
            &b"{"[..],
            br#"{"version":2,"included":true}"#,
            br#"{"version":1,"included":true,"more":1}"#,
            br#"{"version":1,"included":"yes"}"#,
        ] {
            std::fs::write(temp.path().join(MAC_CHOICE_FILE), damaged).unwrap();
            assert!(!time_machine_included(temp.path()), "damaged: off");
        }
    }

    #[test]
    fn only_a_mac_with_its_folder_set_has_the_choice() {
        let temp = tempfile::tempdir().unwrap();
        save_time_machine_choice(temp.path(), true).unwrap();
        let back_in = |_: &Path| Ok(false);
        let off_a_mac = status_for(false, Some(temp.path()), back_in);
        assert!(!off_a_mac.supported && !off_a_mac.included && !off_a_mac.left_out);
        let no_folder = status_for(true, None, back_in);
        assert!(!no_folder.supported && !no_folder.included && !no_folder.left_out);
        assert_eq!(
            status_for(true, Some(temp.path()), back_in),
            TimeMachineStatus {
                supported: true,
                included: true,
                left_out: false
            }
        );
        assert_eq!(
            serde_json::to_value(status_for(true, Some(temp.path()), back_in)).unwrap(),
            serde_json::json!({ "supported": true, "included": true, "leftOut": false })
        );
    }

    #[test]
    fn a_folder_chosen_in_but_still_excluded_is_reported_as_left_out() {
        let temp = tempfile::tempdir().unwrap();
        save_time_machine_choice(temp.path(), true).unwrap();
        let still_out = status_for(true, Some(temp.path()), |_| Ok(true));
        assert!(still_out.included && still_out.left_out);
        // A flag that cannot be read is not taken as "Time Machine has it".
        let unread = status_for(true, Some(temp.path()), |_| {
            Err(io::Error::other("FAKE could not read"))
        });
        assert!(unread.included && unread.left_out);
        // Off, the folder is meant to be out: nothing to warn about, and the flag is not read.
        save_time_machine_choice(temp.path(), false).unwrap();
        let off = status_for(true, Some(temp.path()), |_| -> io::Result<bool> {
            panic!("the flag is read only when the choice is on")
        });
        assert!(!off.included && !off.left_out);
    }

    #[test]
    fn turning_time_machine_on_that_fails_is_kept_and_reported_as_left_out() {
        let temp = tempfile::tempdir().unwrap();
        let failed = |_: &Path, _: bool| Err(io::Error::other("FAKE could not set"));
        set_choice_using(temp.path(), true, failed).unwrap();
        // The patient's choice is kept, so every start tries again; the status, which reads the
        // flag back, says the folder is still left out until one succeeds.
        assert!(time_machine_included(temp.path()));
        assert!(status_for(true, Some(temp.path()), |_| Ok(true)).left_out);
        set_choice_using(temp.path(), true, |_, _| Ok(())).unwrap();
        assert!(time_machine_included(temp.path()));
        assert!(!status_for(true, Some(temp.path()), |_| Ok(false)).left_out);
    }

    #[test]
    fn turning_time_machine_off_is_kept_even_when_the_exclusion_fails() {
        let temp = tempfile::tempdir().unwrap();
        save_time_machine_choice(temp.path(), true).unwrap();
        let failed = |_: &Path, _: bool| Err(io::Error::other("FAKE could not set"));
        assert!(matches!(
            set_choice_using(temp.path(), false, failed),
            Err(VaultError::BackupExclusionFailed)
        ));
        // Off is what the patient chose: the vault now refuses until the exclusion can be set.
        assert!(!time_machine_included(temp.path()));
        let applied = std::cell::Cell::new(None);
        set_choice_using(temp.path(), false, |_, included| {
            applied.set(Some(included));
            Ok(())
        })
        .unwrap();
        assert_eq!(applied.get(), Some(false));
    }

    #[test]
    fn at_start_only_a_failed_exclusion_refuses() {
        let temp = tempfile::tempdir().unwrap();
        let failed = |_: &Path, _: bool| Err(io::Error::other("FAKE could not set"));
        assert!(ensure_on_mac_using(temp.path(), false, failed).is_err());
        assert!(ensure_on_mac_using(temp.path(), true, failed).is_ok());
        assert!(ensure_on_mac_using(temp.path(), false, |_, _| Ok(())).is_ok());
    }

    /// The Foundation calls on a real Mac (the macOS CI job): "off" must EXCLUDE the folder and
    /// "on" must include it again. Each call reads its own result back, so an inverted choice
    /// would still report success; the folder's flag is read here, and by `tmutil isexcluded`,
    /// what Time Machine itself goes by.
    #[cfg(target_os = "macos")]
    #[test]
    fn on_a_mac_off_excludes_the_folder_from_time_machine_and_on_includes_it() {
        // In the home folder: the system's temporary folders are left out of Time Machine by
        // path, which tmutil would report whatever the folder's own flag says.
        let home = std::env::var_os("HOME").expect("HOME is set");
        let temp = tempfile::tempdir_in(home).unwrap();
        let dir = temp.path().join("FAKE data");
        let tmutil_says_excluded = || {
            let output = std::process::Command::new("tmutil")
                .arg("isexcluded")
                .arg(&dir)
                .output()
                .expect("tmutil runs");
            assert!(output.status.success(), "{output:?}");
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            match (text.contains("[Excluded]"), text.contains("[Included]")) {
                (true, false) => true,
                (false, true) => false,
                _ => panic!("tmutil said: {text}"),
            }
        };

        // No choice saved: the default, off, excludes it at start.
        keep_out_of_device_backups(&dir).unwrap();
        assert!(mac::is_excluded(&dir).unwrap());
        assert!(tmutil_says_excluded());

        set_choice_using(&dir, true, apply_on_mac).unwrap();
        assert!(time_machine_included(&dir));
        assert!(!mac::is_excluded(&dir).unwrap());
        assert!(!tmutil_says_excluded());
        // A start with the choice on leaves it included.
        keep_out_of_device_backups(&dir).unwrap();
        assert!(!mac::is_excluded(&dir).unwrap());
        assert!(!status_for(true, Some(&dir), mac::is_excluded).left_out);
        // Chosen in, but the folder is out again (as when the flag could not be removed): the
        // status reads the real flag and says the vault is still left out; a start puts it back.
        mac::set_excluded(&dir, true).unwrap();
        assert!(tmutil_says_excluded());
        assert!(status_for(true, Some(&dir), mac::is_excluded).left_out);
        keep_out_of_device_backups(&dir).unwrap();
        assert!(!status_for(true, Some(&dir), mac::is_excluded).left_out);
        assert!(!tmutil_says_excluded());

        set_choice_using(&dir, false, apply_on_mac).unwrap();
        assert!(!time_machine_included(&dir));
        assert!(mac::is_excluded(&dir).unwrap());
        assert!(tmutil_says_excluded());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_flag_is_written_as_one_byte_of_value_one_and_read_back() {
        let temp = tempfile::tempdir().unwrap();
        let name = "user.mycarlos-backup-flag-test";
        // The user namespace stands in for iOS's attribute, which only iOS honours.
        match set_flag(temp.path(), name) {
            // A file system without user attributes (some tmpfs and overlay set-ups): nothing to read back.
            Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => return,
            other => other.unwrap(),
        }
        assert!(flag_is_set(temp.path(), name).unwrap());
        // A folder that never had the flag is not reported as flagged.
        let other = temp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        assert!(flag_is_set(&other, name).is_err());
    }

    /// The module must be built on every platform: iOS calls it. A `#[cfg]` line left above it
    /// (the line above a `mod` is whatever gate its neighbour had) built it for Linux and
    /// Windows only, which broke the iOS build and never excluded the vault.
    #[test]
    fn lib_declares_the_module_for_every_platform_and_keeps_the_camera_gate() {
        let lib = include_str!("lib.rs");
        let lines: Vec<&str> = lib.lines().collect();
        let at = lines
            .iter()
            .position(|line| *line == "mod backup_exclusion;")
            .expect("lib.rs declares backup_exclusion");
        assert!(
            !lines[at - 1].trim_start().starts_with("#["),
            "backup_exclusion must have no attribute above it: {}",
            lines[at - 1]
        );
        let camera = lines
            .iter()
            .position(|line| *line == "mod camera_permission;")
            .expect("lib.rs declares camera_permission");
        assert_eq!(
            lines[camera - 1],
            "#[cfg(any(target_os = \"linux\", windows))]",
            "camera_permission keeps its desktop gate"
        );
    }

    /// iOS is the only place the exclusion does anything, and it is not built here: the call
    /// site is pinned by source. It runs before any vault is opened, so nothing is written
    /// into a folder that a backup could take first.
    #[test]
    fn setup_excludes_the_data_folder_before_any_vault_opens() {
        let lib = include_str!("lib.rs");
        let selected = lib
            .find("let data_dir = data_home::local_data_dir(&*app)?;")
            .expect("setup resolves the data folder");
        let call = lib
            .find("backup_exclusion::configure(data_dir.clone())")
            .expect("setup excludes the selected data folder");
        let open = lib
            .find("vault_slots::VaultSlots::open(")
            .expect("setup opens the vaults");
        assert!(
            selected < call && call < open,
            "exclude the selected folder before opening vaults"
        );
    }

    /// A share sealed while the vault is locked is written beside the vault: the sealer asks the
    /// same guard first, so a start whose exclusion failed writes nothing there (#696).
    #[test]
    fn the_locked_sealer_writes_nothing_while_the_exclusion_fails() {
        let source = include_str!("inbox_receipt.rs");
        let seal = source
            .find("fn seal(&self, sources: &[ReceivedSource])")
            .expect("the sealer seals");
        let body = &source[seal..];
        let guard = body
            .find("if crate::backup_exclusion::ensure().is_err() {\n            return None;")
            .expect("the sealer checks the exclusion");
        let folder = body
            .find("InboxFolder::for_locked_vault(")
            .expect("the sealer finds the inbox");
        assert!(
            guard < folder,
            "the guard comes before the inbox is touched"
        );
    }

    /// The commands are in the handler list, the app manifest and the capability, together.
    #[test]
    fn the_time_machine_commands_are_registered_everywhere() {
        let lib = include_str!("lib.rs");
        let build = include_str!("../build.rs");
        let capability = include_str!("../capabilities/default.json");
        for (command, permission) in [
            (
                "backup_time_machine_status",
                "allow-backup-time-machine-status",
            ),
            ("backup_set_time_machine", "allow-backup-set-time-machine"),
        ] {
            assert!(lib.contains(&format!("async fn {command}(")), "{command}");
            assert!(
                lib.contains(&format!("            {command},\n")),
                "{command} handled"
            );
            assert!(
                build.contains(&format!("\"{command}\",")),
                "{command} in build.rs"
            );
            assert!(
                capability.contains(&format!("\"{permission}\"")),
                "{permission}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_path_is_an_error_not_a_panic() {
        let temp = tempfile::tempdir().unwrap();
        assert!(set_flag(&temp.path().join("gone"), "user.x").is_err());
    }
}
