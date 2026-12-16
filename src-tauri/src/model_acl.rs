//! Windows: lets the model helper read the models folder (#72).
//!
//! The helper runs in an AppContainer (`mycarlos.modelhelper`) that can read
//! nothing of the user's by default, and the engine opens the model by path.
//! So the folder `models/` gets one inheritable read ACE for that
//! AppContainer's SID, added to whatever access it already has (nothing is
//! replaced): files added later inherit it. Done when the folder is made and
//! again for an existing one before the model is reported installed. The
//! folder holds only a public model file.

use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    GetSecurityInfo, SetEntriesInAclW, SetSecurityInfo, EXPLICIT_ACCESS_W, GRANT_ACCESS,
    NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows::Win32::Security::{
    FreeSid, ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};

/// The model helper's AppContainer name (`pdf_unlock`'s model profile).
pub(crate) use crate::model_helper::APP_CONTAINER;

/// Frees the SID when dropped.
struct Sid(PSID);

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: the SID came from DeriveAppContainerSidFromAppContainerName
        // and is freed once.
        unsafe {
            FreeSid(self.0);
        }
    }
}

/// Frees a block Windows allocated with LocalAlloc when dropped.
struct Local(*mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by the security calls below; freed once.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
        }
    }
}

/// Adds the inheritable read ACE for `container` to `dir`'s DACL. `false`
/// when it could not be set: the helper could then not read the model, so
/// the caller does not report the model installed.
///
/// The folder is opened as itself and the access is read from and set on that handle, never by
/// path (#681): a junction put where the folder should be is refused, so the helper's read
/// access cannot be sent to whatever folder a junction names, and the folder cannot be swapped
/// between the read of its access and the write.
pub(crate) fn grant_read(dir: &Path, container: &str) -> bool {
    let wide_name: Vec<u16> = container.encode_utf16().chain([0]).collect();
    let Ok(folder) = open_folder(dir) else {
        return false;
    };
    let handle = HANDLE(folder.as_raw_handle());
    // SAFETY: every pointer below is to a buffer or struct that outlives its
    // call; the SID and the allocated security blocks are freed by their
    // guards; the new ACL is built from the old one, so nothing is lost.
    unsafe {
        let Ok(sid) = DeriveAppContainerSidFromAppContainerName(PCWSTR(wide_name.as_ptr())) else {
            return false;
        };
        let sid = Sid(sid);
        let mut old_acl: *mut ACL = std::ptr::null_mut();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        if GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut old_acl),
            None,
            Some(&mut descriptor),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let _descriptor = Local(descriptor.0);
        let access = EXPLICIT_ACCESS_W {
            grfAccessPermissions: FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: PWSTR(sid.0 .0 as *mut u16),
            },
        };
        let mut new_acl: *mut ACL = std::ptr::null_mut();
        if SetEntriesInAclW(Some(&[access]), Some(old_acl), &mut new_acl) != ERROR_SUCCESS {
            return false;
        }
        let _new_acl = Local(new_acl.cast());
        SetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(new_acl),
            None,
        ) == ERROR_SUCCESS
    }
}

/// READ_CONTROL and WRITE_DAC: to read the folder's access list and to write it.
const READ_AND_WRITE_ACCESS_LIST: u32 = 0x0002_0000 | 0x0004_0000;
/// FILE_SHARE_READ, FILE_SHARE_WRITE and FILE_SHARE_DELETE: the folder stays usable meanwhile.
const SHARE_ALL: u32 = 1 | 2 | 4;
/// FILE_FLAG_BACKUP_SEMANTICS (needed to open a folder) and FILE_FLAG_OPEN_REPARSE_POINT (a
/// junction at the end of the path is opened as itself).
const FOLDER_AS_ITSELF: u32 = 0x0200_0000 | 0x0020_0000;
/// FILE_ATTRIBUTE_REPARSE_POINT.
const REPARSE_POINT: u32 = 0x0400;

/// Opens the folder at `dir` to read and write its access list, and refuses anything that is not
/// a plain folder: what was opened is checked from the handle, not from the path.
fn open_folder(dir: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    let folder = std::fs::OpenOptions::new()
        .access_mode(READ_AND_WRITE_ACCESS_LIST)
        .share_mode(SHARE_ALL)
        .custom_flags(FOLDER_AS_ITSELF)
        .open(dir)?;
    let metadata = folder.metadata()?;
    if !metadata.is_dir() || metadata.file_attributes() & REPARSE_POINT != 0 {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through the real calls: after `grant_read`, the folder's DACL holds an
    /// ACE for the AppContainer's SID that its files inherit, and the owner's
    /// own access is still there.
    #[test]
    fn the_models_folder_is_readable_by_the_helper_container_and_keeps_its_other_access() {
        let dir = tempfile::tempdir().unwrap();
        let models = dir.path().join("models");
        std::fs::create_dir(&models).unwrap();
        assert!(grant_read(&models, APP_CONTAINER));
        // Idempotent: a second grant changes nothing that breaks.
        assert!(grant_read(&models, APP_CONTAINER));
        // The owner can still write a file into it, and read it back.
        let file = models.join("file.gguf");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"x");
        // icacls lists the container's SID with an inherited read on the file.
        let sid = {
            let wide: Vec<u16> = APP_CONTAINER.encode_utf16().chain([0]).collect();
            // SAFETY: valid NUL-terminated name; freed below.
            unsafe {
                let sid = DeriveAppContainerSidFromAppContainerName(PCWSTR(wide.as_ptr())).unwrap();
                let mut text = PWSTR::null();
                windows::Win32::Security::Authorization::ConvertSidToStringSidW(sid, &mut text)
                    .unwrap();
                let s = text.to_string().unwrap();
                let _ = LocalFree(Some(HLOCAL(text.0.cast())));
                FreeSid(sid);
                s
            }
        };
        let out = std::process::Command::new("icacls")
            .arg(&file)
            .output()
            .unwrap();
        let listing = String::from_utf8_lossy(&out.stdout);
        assert!(listing.contains(&sid), "{listing}");
    }

    /// What `icacls` says of `path`: its access list as text.
    fn access_list(path: &Path) -> String {
        let out = std::process::Command::new("icacls")
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// A junction where the models folder should be (#681): the grant is refused, and the folder
    /// the junction names keeps the access list it had. Set by path, the helper's read access
    /// went to that other folder.
    #[test]
    fn a_junction_in_place_of_the_models_folder_gets_no_grant_and_neither_does_what_it_names() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("FAKE-other-folder");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("FAKE-note.txt"), b"FAKE").unwrap();
        let before = access_list(&other);
        let models = dir.path().join("models");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&models)
            .arg(&other)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        // The control: the junction is there and leads to the other folder.
        assert!(models.join("FAKE-note.txt").exists());

        assert!(!grant_read(&models, APP_CONTAINER));
        assert_eq!(access_list(&other), before);

        // A plain folder in the same place is granted, and a file is not a folder.
        std::fs::remove_dir(&models).unwrap();
        std::fs::create_dir(&models).unwrap();
        assert!(grant_read(&models, APP_CONTAINER));
        assert!(!grant_read(&other.join("FAKE-note.txt"), APP_CONTAINER));
    }
}
