//! Which file the checked model is (#681).
//!
//! On Windows the model helper is given the model by path, because the model runtime opens a
//! file by its name. myCarlos checks the file's SHA-256 and keeps it open with writers denied,
//! but a path can lead somewhere else by the time the helper opens it: the models folder is
//! writable by the patient's other programs, and one of them could make it (or a folder above
//! it) a junction and point that at another folder afterwards.
//!
//! So the helper is told two more things, both read from the handle myCarlos holds:
//!
//! - the path with every link already followed ([`final_path`]), so that no junction or
//!   symbolic link is left in it to point elsewhere later. While the file is held open, Windows
//!   refuses to rename or replace the folders on that path;
//! - which file it is ([`FileIdentity`]: the volume's serial number and the file's number on
//!   it), which the helper compares with the file it finds at the path before the model
//!   runtime reads it ([`open_same`]), and keeps open until it exits.
//!
//! What this closes and what it leaves. Closed: a junction or link on the path cannot send the
//! helper to another file (none is left in the path it gets), the folders above the file cannot
//! be renamed or replaced while either handle is held, and the file cannot be written, renamed
//! or deleted. Left: the model runtime still opens the file by that path itself, a moment after
//! the helper's check, and nothing here ties that open to the handle. With the folders held in
//! place no way to change what the path means in that moment is known, but it is the hold that
//! is relied on, not a proof. Closing it fully needs a runtime that loads from an open handle,
//! which it does not offer on Windows.
//!
//! Linux needs none of this: the helper gets a sealed memory file by descriptor, not a path.

#[cfg(windows)]
use std::fs::File;
#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::path::{Path, PathBuf};

/// Which file a handle holds: the serial number of its volume and its number on that volume.
/// Two handles with the same identity are the same file, whatever path opened them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileIdentity {
    pub(crate) volume: u32,
    pub(crate) index: u64,
}

impl FileIdentity {
    /// As the helper's argument: two hexadecimal numbers, `volume-index`.
    pub(crate) fn word(self) -> String {
        format!("{:08x}-{:016x}", self.volume, self.index)
    }

    /// From [`Self::word`], exactly: nothing shorter, longer or in another case is taken.
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        let (volume, index) = word.split_once('-')?;
        let plain = |part: &str, digits: usize| {
            part.len() == digits
                && part
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !plain(volume, 8) || !plain(index, 16) {
            return None;
        }
        Some(Self {
            volume: u32::from_str_radix(volume, 16).ok()?,
            index: u64::from_str_radix(index, 16).ok()?,
        })
    }
}

/// FILE_SHARE_READ: others may read the file while it is held, and nobody may write to it,
/// rename it or delete it.
#[cfg(windows)]
const SHARE_READ: u32 = 1;
/// FILE_FLAG_OPEN_REPARSE_POINT: a link at the end of the path is opened as itself.
#[cfg(windows)]
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// FILE_ATTRIBUTE_REPARSE_POINT.
#[cfg(windows)]
const REPARSE_POINT: u32 = 0x0400;

/// Opens the file at `path` for reading with writers denied, and refuses anything that is not a
/// plain file: the end of the path is opened as itself, and what was opened is checked from the
/// handle, not from the path.
#[cfg(windows)]
pub(crate) fn open_held(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.file_attributes() & REPARSE_POINT != 0 {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(file)
}

/// Which file `file` holds.
#[cfg(windows)]
pub(crate) fn of(file: &File) -> io::Result<FileIdentity> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `info` is the structure the call fills, and the handle is open.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(io::Error::other)?;
    Ok(FileIdentity {
        volume: info.dwVolumeSerialNumber,
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    })
}

/// The path of the file `file` holds with every link followed: no junction or symbolic link is
/// left in it. In the `\\?\` form Windows gives, which every file call takes.
#[cfg(windows)]
pub(crate) fn final_path(file: &File) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GetFinalPathNameByHandleW, FILE_NAME_NORMALIZED};
    let handle = HANDLE(file.as_raw_handle());
    // Long enough for any path (the limit is 32,767 characters).
    let mut buffer = vec![0u16; 32 * 1024];
    // SAFETY: the buffer is as long as said, and the handle is open.
    let length = unsafe { GetFinalPathNameByHandleW(handle, &mut buffer, FILE_NAME_NORMALIZED) };
    let length = length as usize;
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    if length >= buffer.len() {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(PathBuf::from(std::ffi::OsString::from_wide(
        &buffer[..length],
    )))
}

/// The helper's side: opens the file at `path` as [`open_held`] does and returns it only if it
/// is the file `expected` names. The helper keeps it open while the model runtime reads the
/// same path, so that nothing can take the file's place meanwhile.
#[cfg(windows)]
pub(crate) fn open_same(path: &Path, expected: FileIdentity) -> io::Result<File> {
    let file = open_held(path)?;
    if of(&file)? != expected {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_goes_to_a_word_and_back() {
        for identity in [
            FileIdentity {
                volume: 0,
                index: 0,
            },
            FileIdentity {
                volume: 0x7A11_0001,
                index: 0x0001_0000_0000_2A7B,
            },
            FileIdentity {
                volume: u32::MAX,
                index: u64::MAX,
            },
        ] {
            let word = identity.word();
            assert_eq!(word.len(), 25, "{word}");
            assert_eq!(FileIdentity::from_word(&word), Some(identity));
        }
    }

    #[test]
    fn only_the_exact_word_is_an_identity() {
        // The control: this one is taken.
        assert!(FileIdentity::from_word("7a110001-000100000000002a").is_some());
        for refused in [
            "",
            "-",
            "7a110001",
            "7a110001-",
            "7a110001-2a",
            "7a110001000100000000002a",
            "7A110001-000100000000002A",
            "+a110001-000100000000002a",
            "7a110001-000100000000002a ",
            "7a110001-000100000000002a-00",
            "7a1100010-00100000000002a",
        ] {
            assert_eq!(FileIdentity::from_word(refused), None, "{refused:?}");
        }
    }
}

/// With real files, folders and junctions (Windows only).
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::fs;

    /// Makes `link` a junction to `target` (no privilege needed, unlike a symbolic link).
    fn junction(link: &Path, target: &Path) {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .status()
            .expect("cmd runs");
        assert!(status.success(), "mklink /J");
    }

    /// Two folders, each with a `model.gguf` of its own made-up bytes, and a `models` junction
    /// that leads to the first.
    fn two_folders() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let checked = temp.path().join("checked");
        let other = temp.path().join("other");
        fs::create_dir(&checked).unwrap();
        fs::create_dir(&other).unwrap();
        fs::write(checked.join("model.gguf"), b"FAKE checked model").unwrap();
        fs::write(other.join("model.gguf"), b"FAKE other model!!").unwrap();
        let models = temp.path().join("models");
        junction(&models, &checked);
        (temp, checked, other, models)
    }

    #[test]
    fn a_junction_pointed_elsewhere_after_the_check_does_not_change_the_file_the_helper_takes() {
        let (_temp, checked, other, models) = two_folders();
        let through_junction = models.join("model.gguf");
        // myCarlos checks the model through the junction and keeps it open.
        let held = open_held(&through_junction).unwrap();
        let identity = of(&held).unwrap();
        let resolved = final_path(&held).unwrap();
        // The path the helper gets has no junction in it: it names the real folder.
        let resolved_text = resolved.to_string_lossy().to_lowercase();
        assert!(resolved_text.contains("checked"), "{resolved_text}");
        assert!(!resolved_text.contains("models"), "{resolved_text}");

        // Another program now points the junction at the other folder.
        fs::remove_dir(&models).unwrap();
        junction(&models, &other);

        // The control: by the path myCarlos started from, the helper would read the other file,
        // and the identity says so.
        assert_eq!(fs::read(&through_junction).unwrap(), b"FAKE other model!!");
        assert!(open_same(&through_junction, identity).is_err());
        // By the resolved path it is still the checked file, and the same one.
        assert_eq!(fs::read(&resolved).unwrap(), b"FAKE checked model");
        let same = open_same(&resolved, identity).unwrap();
        assert_eq!(of(&same).unwrap(), identity);
        drop(same);
        drop(held);
        // `checked` itself is untouched.
        assert_eq!(
            fs::read(checked.join("model.gguf")).unwrap(),
            b"FAKE checked model"
        );
    }

    #[test]
    fn while_the_model_is_held_its_folder_cannot_be_moved_and_the_file_cannot_be_replaced() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("models");
        fs::create_dir(&folder).unwrap();
        let model = folder.join("model.gguf");
        fs::write(&model, b"FAKE checked model").unwrap();
        let moved = temp.path().join("moved");

        let held = open_held(&model).unwrap();
        // What the resolved path relies on: with the file open, the folder stays where it is,
        // and the file cannot be written, renamed or deleted.
        assert!(fs::rename(&folder, &moved).is_err());
        assert!(fs::write(&model, b"FAKE swapped").is_err());
        assert!(fs::rename(&model, folder.join("aside.gguf")).is_err());
        assert!(fs::remove_file(&model).is_err());
        assert_eq!(fs::read(&model).unwrap(), b"FAKE checked model");
        drop(held);
        // The control: once it is let go, the folder moves.
        fs::rename(&folder, &moved).unwrap();
    }

    #[test]
    fn a_link_in_place_of_the_model_is_refused_from_the_handle() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("model.gguf"), b"FAKE checked model").unwrap();
        // The control: the plain file opens.
        assert!(open_held(&real.join("model.gguf")).is_ok());
        // A junction where the file should be: a folder link, opened as itself and refused.
        let link = temp.path().join("model.gguf");
        junction(&link, &real);
        assert!(open_held(&link).is_err());
        // A folder is refused too.
        assert!(open_held(&real).is_err());
    }

    #[test]
    fn another_file_at_the_path_is_not_the_same_file() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first.gguf");
        let second = temp.path().join("second.gguf");
        fs::write(&first, b"FAKE checked model").unwrap();
        fs::write(&second, b"FAKE checked model").unwrap();
        let identity = of(&open_held(&first).unwrap()).unwrap();
        // The control: the file itself is the same file.
        assert!(open_same(&first, identity).is_ok());
        // The same bytes in another file are not.
        assert!(open_same(&second, identity).is_err());
    }
}
