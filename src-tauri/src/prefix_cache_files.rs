//! The folder of saved summary prefixes beside the models (`models/prefix-cache/`; design v2 §5,
//! addendum v3 C4, C5, C7). Each file is sealed by the vault (`vault::prefix_cache`); this module
//! only stores, finds and removes them, and treats every byte it reads as hostile until the vault
//! has opened it.
//!
//! - The folder is private to the user (0700; on Windows a protected DACL for the user alone, so
//!   no AppContainer entry is inherited from `models/` even when `model_acl::grant_read` runs
//!   again) and is never a link. Linux works relative to one checked directory handle
//!   (`openat`, `renameat`, `unlinkat` with `O_NOFOLLOW`); Windows refuses reparse points and
//!   checks each handle's final path.
//! - A file is read only if it is a regular file within [`MAX_FILE_BYTES`], without blocking.
//! - A file is written under a random temporary name (`create_new`), synced, renamed into place
//!   and the folder synced; every failure removes the temporary file.
//! - Only names that match the two patterns (`vault::prefix_cache::is_cache_file_name`) are
//!   ever deleted, and only regular files.
//! - At most [`MAX_FILES_PER_MODEL`] files per model are kept: the least recently used go first
//!   (a successful use touches the file).

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::vault::prefix_cache::is_cache_file_name;

/// The folder's name inside the models folder.
pub(crate) const DIR_NAME: &str = "prefix-cache";
/// At most this many saved prefixes per model.
pub(crate) const MAX_FILES_PER_MODEL: usize = 2;
/// A temporary file older than this is left over from a save that never finished.
const STALE_PART: std::time::Duration = std::time::Duration::from_secs(10 * 60);
/// The largest file read: the helper's largest message, sealed, with room for the header.
pub(crate) const MAX_FILE_BYTES: u64 =
    crate::model_helper::saved_prefix::MAX_MESSAGE_BYTES as u64 + 64 * 1024;

/// The checked folder. Every operation goes through it.
pub(crate) struct CacheDir {
    path: PathBuf,
    #[cfg(unix)]
    dir: std::os::fd::OwnedFd,
}

/// One cache file as listed: its name and when it was last used (its modification time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) name: String,
    pub(crate) used: SystemTime,
}

fn invalid(name: &str) -> io::Result<()> {
    if is_cache_file_name(name, false) || is_cache_file_name(name, true) {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::InvalidInput))
    }
}

fn random_suffix() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 8];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl CacheDir {
    /// Opens (making it if needed) `models/prefix-cache`, private to the user, refusing a link or
    /// anything that is not a real folder.
    pub(crate) fn open(models: &Path) -> io::Result<Self> {
        let path = models.join(DIR_NAME);
        match std::fs::create_dir(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        Self::open_existing(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The file's bytes, or `None` when there is no such file. A link, a folder, a pipe, a file
    /// over the bound or a name that is not a cache file's is an error (the caller deletes it).
    pub(crate) fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        invalid(name)?;
        self.read_checked(name)
    }

    /// Writes `bytes` as `name`, atomically, if at least `bytes` plus `margin` are free.
    pub(crate) fn write(
        &self,
        name: &str,
        bytes: &[u8],
        free: Option<u64>,
        margin: u64,
    ) -> io::Result<()> {
        invalid(name)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let needed = (bytes.len() as u64).saturating_add(margin);
        if free.is_none_or(|free| free < needed) {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        let part = format!("{name}.{}.part", random_suffix());
        let written = self
            .write_new(&part, bytes)
            .and_then(|()| self.rename(&part, name));
        if written.is_err() {
            let _ = self.remove(&part);
        }
        written?;
        self.sync();
        Ok(())
    }

    /// Marks `name` as just used (eviction keeps the most recently used).
    pub(crate) fn touch(&self, name: &str) -> io::Result<()> {
        invalid(name)?;
        self.touch_checked(name)
    }

    /// Deletes `name` if it is a regular cache file; a missing one is not an error.
    pub(crate) fn remove(&self, name: &str) -> io::Result<()> {
        invalid(name)?;
        match self.remove_checked(name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    /// The cache files, without the temporary ones, newest use first.
    pub(crate) fn list(&self) -> io::Result<Vec<Listed>> {
        let mut listed: Vec<Listed> = self
            .entries()?
            .into_iter()
            .filter(|(name, _)| is_cache_file_name(name, false))
            .map(|(name, used)| Listed { name, used })
            .collect();
        listed.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.name.cmp(&b.name)));
        Ok(listed)
    }

    /// Tidies the folder. Only files whose names are a cache file's or its temporary's are ever
    /// touched (review S6), and only regular ones: temporaries older than [`STALE_PART`] (a save in
    /// progress is left alone, C1), files of models no longer on this computer (`present`: the
    /// first 16 hex digits of each, review S2), and the least recently used past
    /// [`MAX_FILES_PER_MODEL`] per model.
    pub(crate) fn clean(&self, present: &[String]) -> io::Result<()> {
        let mut per_model: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        let mut entries = self.entries()?;
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let now = SystemTime::now();
        for (name, written) in entries {
            if is_cache_file_name(&name, true) {
                if now
                    .duration_since(written)
                    .is_ok_and(|age| age > STALE_PART)
                {
                    let _ = self.remove_any_regular(&name);
                }
                continue;
            }
            if !is_cache_file_name(&name, false) {
                continue;
            }
            let model = &name[..16];
            let count = per_model.entry(model.to_owned()).or_default();
            *count += 1;
            if !present.iter().any(|kept| kept == model) || *count > MAX_FILES_PER_MODEL {
                let _ = self.remove_any_regular(&name);
            }
        }
        Ok(())
    }

    /// Deletes every cache file of the model whose hash starts `model16` (its removal or
    /// replacement), temporary ones too.
    pub(crate) fn remove_model(&self, model16: &str) -> io::Result<()> {
        for (name, _) in self.entries()? {
            if (is_cache_file_name(&name, false) || is_cache_file_name(&name, true))
                && name.starts_with(model16)
                && name.as_bytes().get(16) == Some(&b'-')
            {
                let _ = self.remove(&name);
            }
        }
        Ok(())
    }

    /// Makes room for one more file of `model16`: the least recently used of it go until
    /// [`MAX_FILES_PER_MODEL`] − 1 are left.
    pub(crate) fn make_room(&self, model16: &str) -> io::Result<()> {
        let mut kept = 0;
        for listed in self.list()? {
            if listed.name.starts_with(model16) && listed.name.as_bytes().get(16) == Some(&b'-') {
                kept += 1;
                if kept >= MAX_FILES_PER_MODEL {
                    let _ = self.remove(&listed.name);
                }
            }
        }
        Ok(())
    }
}

// --- Linux and other unix: relative to one checked directory handle --------------------------

#[cfg(unix)]
mod unix_impl {
    use super::*;
    use std::ffi::CString;
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;

    fn c(name: &str) -> io::Result<CString> {
        CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
    }

    fn check(result: libc::c_int) -> io::Result<libc::c_int> {
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(result)
        }
    }

    impl CacheDir {
        pub(super) fn open_existing(path: PathBuf) -> io::Result<Self> {
            let wide = CString::new(path.as_os_str().as_bytes())
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
            // SAFETY: a NUL-terminated path; the descriptor is owned below.
            let fd = check(unsafe {
                libc::open(
                    wide.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            })?;
            // SAFETY: `fd` was just opened and nothing else owns it.
            let dir = unsafe { OwnedFd::from_raw_fd(fd) };
            // SAFETY: a valid descriptor; fchmod only changes its mode.
            check(unsafe { libc::fchmod(dir.as_raw_fd(), 0o700) })?;
            Ok(Self { path, dir })
        }

        fn open_at(
            &self,
            name: &str,
            flags: libc::c_int,
            mode: libc::mode_t,
        ) -> io::Result<std::fs::File> {
            let name = c(name)?;
            // SAFETY: a valid directory descriptor and a NUL-terminated single-component name
            // (checked by `invalid`); the descriptor is owned by the File.
            let fd = check(unsafe {
                libc::openat(
                    self.dir.as_raw_fd(),
                    name.as_ptr(),
                    flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    libc::c_uint::from(mode),
                )
            })?;
            // SAFETY: just opened, owned by nobody else.
            Ok(unsafe { std::fs::File::from_raw_fd(fd) })
        }

        fn regular(file: &std::fs::File) -> io::Result<u64> {
            let meta = file.metadata()?;
            if !meta.file_type().is_file() {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            Ok(meta.len())
        }

        pub(super) fn read_checked(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
            let file = match self.open_at(name, libc::O_RDONLY | libc::O_NONBLOCK, 0) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            };
            let len = Self::regular(&file)?;
            if len > MAX_FILE_BYTES {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            let mut bytes = Vec::with_capacity(len as usize);
            file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MAX_FILE_BYTES {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            Ok(Some(bytes))
        }

        pub(super) fn write_new(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
            let mut file =
                self.open_at(name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, 0o600)?;
            file.write_all(bytes)?;
            file.sync_all()
        }

        pub(super) fn rename(&self, from: &str, to: &str) -> io::Result<()> {
            let (from, to) = (c(from)?, c(to)?);
            let dir = self.dir.as_raw_fd();
            // SAFETY: both names are single components in the same checked directory.
            check(unsafe { libc::renameat(dir, from.as_ptr(), dir, to.as_ptr()) }).map(|_| ())
        }

        pub(super) fn sync(&self) {
            // SAFETY: a valid directory descriptor.
            unsafe { libc::fsync(self.dir.as_raw_fd()) };
        }

        pub(super) fn touch_checked(&self, name: &str) -> io::Result<()> {
            let file = self.open_at(name, libc::O_RDONLY | libc::O_NONBLOCK, 0)?;
            Self::regular(&file)?;
            // SAFETY: a valid descriptor; null times mean "now".
            check(unsafe { libc::futimens(file.as_raw_fd(), std::ptr::null()) }).map(|_| ())
        }

        /// Unlinks `name` only if it is a regular file (checked without following a link).
        pub(super) fn remove_any_regular(&self, name: &str) -> io::Result<()> {
            let cname = c(name)?;
            let mut stat: libc::stat = unsafe { std::mem::zeroed() };
            // SAFETY: valid directory descriptor, NUL-terminated name, valid out-pointer.
            check(unsafe {
                libc::fstatat(
                    self.dir.as_raw_fd(),
                    cname.as_ptr(),
                    &mut stat,
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            })?;
            if stat.st_mode & libc::S_IFMT != libc::S_IFREG {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            // SAFETY: as above; removes the directory entry only.
            check(unsafe { libc::unlinkat(self.dir.as_raw_fd(), cname.as_ptr(), 0) }).map(|_| ())
        }

        pub(super) fn remove_checked(&self, name: &str) -> io::Result<()> {
            self.remove_any_regular(name)
        }

        /// Every regular file in the folder, by name, with its modification time.
        pub(super) fn entries(&self) -> io::Result<Vec<(String, SystemTime)>> {
            let mut out = Vec::new();
            // Listed through the path, then each entry checked through the handle: a name that
            // is not valid UTF-8 or not a regular file is skipped.
            for entry in std::fs::read_dir(&self.path)?.flatten() {
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let Ok(cname) = c(&name) else {
                    continue;
                };
                let mut stat: libc::stat = unsafe { std::mem::zeroed() };
                // SAFETY: valid directory descriptor, NUL-terminated name, valid out-pointer.
                let found = unsafe {
                    libc::fstatat(
                        self.dir.as_raw_fd(),
                        cname.as_ptr(),
                        &mut stat,
                        libc::AT_SYMLINK_NOFOLLOW,
                    )
                };
                if found != 0 || stat.st_mode & libc::S_IFMT != libc::S_IFREG {
                    continue;
                }
                let used = SystemTime::UNIX_EPOCH
                    + std::time::Duration::new(
                        stat.st_mtime.max(0) as u64,
                        stat.st_mtime_nsec.clamp(0, 999_999_999) as u32,
                    );
                out.push((name, used));
            }
            Ok(out)
        }
    }
}

// --- Windows: by path, refusing reparse points, each handle's final path checked --------------

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::io::{Read, Write};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };

    fn final_path(file: &std::fs::File) -> io::Result<PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            GetFinalPathNameByHandleW, FILE_NAME_NORMALIZED,
        };
        let mut buffer = vec![0u16; 1024];
        // SAFETY: a valid open handle and a buffer of the given length.
        let len = unsafe {
            GetFinalPathNameByHandleW(
                HANDLE(file.as_raw_handle()),
                &mut buffer,
                FILE_NAME_NORMALIZED,
            )
        } as usize;
        if len == 0 || len >= buffer.len() {
            return Err(io::Error::last_os_error());
        }
        Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len])))
    }

    fn not_reparse(meta: &std::fs::Metadata) -> io::Result<()> {
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            Err(io::Error::from(io::ErrorKind::InvalidData))
        } else {
            Ok(())
        }
    }

    impl CacheDir {
        pub(super) fn open_existing(path: PathBuf) -> io::Result<Self> {
            let handle = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
                .open(&path)?;
            let meta = handle.metadata()?;
            not_reparse(&meta)?;
            if !meta.is_dir() {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            // Private to the user, and no inherited AppContainer entry (C5).
            if !crate::model_acl::protect_private(&path) {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            let expected = final_path(&handle)?;
            Ok(Self { path: expected })
        }

        /// Opens `name` in the folder without following a reparse point, and checks the handle
        /// is a regular file whose final path is in the folder.
        fn open_in(
            &self,
            name: &str,
            options: &mut std::fs::OpenOptions,
        ) -> io::Result<std::fs::File> {
            let file = options
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(self.path.join(name))?;
            let meta = file.metadata()?;
            not_reparse(&meta)?;
            if !meta.is_file() || final_path(&file)?.parent() != Some(self.path.as_path()) {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            Ok(file)
        }

        pub(super) fn read_checked(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
            let file = match self.open_in(name, std::fs::OpenOptions::new().read(true)) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            };
            let len = file.metadata()?.len();
            if len > MAX_FILE_BYTES {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            let mut bytes = Vec::with_capacity(len as usize);
            file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MAX_FILE_BYTES {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            Ok(Some(bytes))
        }

        pub(super) fn write_new(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
            let mut file = self.open_in(
                name,
                std::fs::OpenOptions::new().write(true).create_new(true),
            )?;
            file.write_all(bytes)?;
            file.sync_all()
        }

        pub(super) fn rename(&self, from: &str, to: &str) -> io::Result<()> {
            // Both in the checked folder; MoveFileEx replaces atomically on NTFS.
            std::fs::rename(self.path.join(from), self.path.join(to))
        }

        pub(super) fn sync(&self) {}

        pub(super) fn touch_checked(&self, name: &str) -> io::Result<()> {
            let file = self.open_in(name, std::fs::OpenOptions::new().write(true))?;
            file.set_modified(SystemTime::now())
        }

        pub(super) fn remove_any_regular(&self, name: &str) -> io::Result<()> {
            // Checked through a handle first: a reparse point or folder is never removed.
            drop(self.open_in(name, std::fs::OpenOptions::new().read(true))?);
            #[allow(clippy::disallowed_methods)]
            std::fs::remove_file(self.path.join(name))
        }

        pub(super) fn remove_checked(&self, name: &str) -> io::Result<()> {
            self.remove_any_regular(name)
        }

        pub(super) fn entries(&self) -> io::Result<Vec<(String, SystemTime)>> {
            let mut out = Vec::new();
            for entry in std::fs::read_dir(&self.path)?.flatten() {
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || !meta.is_file() {
                    continue;
                }
                out.push((name, meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(model: &str, tag: char) -> String {
        format!("{model}-{}.mpc", tag.to_string().repeat(64))
    }

    const MODEL: &str = "13c16f426047e2de";
    const OTHER: &str = "aaaaaaaaaaaaaaaa";

    fn fresh() -> (tempfile::TempDir, CacheDir) {
        let temp = tempfile::tempdir().unwrap();
        let dir = CacheDir::open(temp.path()).unwrap();
        (temp, dir)
    }

    #[test]
    fn a_file_is_written_whole_read_back_and_removed() {
        let (_temp, dir) = fresh();
        let file = name(MODEL, 'a');
        dir.write(&file, b"FAKE sealed", Some(u64::MAX), 0).unwrap();
        assert_eq!(
            dir.read(&file).unwrap().as_deref(),
            Some(&b"FAKE sealed"[..])
        );
        // Nothing temporary is left behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        dir.remove(&file).unwrap();
        assert_eq!(dir.read(&file).unwrap(), None);
        dir.remove(&file).unwrap();
    }

    #[test]
    fn writing_refuses_too_little_room_and_names_that_are_not_cache_files() {
        let (_temp, dir) = fresh();
        let file = name(MODEL, 'a');
        assert_eq!(
            dir.write(&file, b"FAKE", Some(10), 64).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(
            dir.write(&file, b"FAKE", None, 0).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        for bad in ["../x.mpc", "x.mpc", "models.json"] {
            assert!(dir.write(bad, b"FAKE", Some(u64::MAX), 0).is_err());
            assert!(dir.read(bad).is_err());
            assert!(dir.remove(bad).is_err());
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn links_fifos_and_folders_are_refused_without_blocking() {
        let (temp, dir) = fresh();
        let target = temp.path().join("elsewhere");
        std::fs::write(&target, b"FAKE not a cache").unwrap();
        let linked = name(MODEL, 'b');
        std::os::unix::fs::symlink(&target, dir.path().join(&linked)).unwrap();
        assert!(dir.read(&linked).is_err());
        assert!(dir.touch(&linked).is_err());
        let fifo = name(MODEL, 'c');
        let path = std::ffi::CString::new(dir.path().join(&fifo).to_str().unwrap()).unwrap();
        // SAFETY: a NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        assert!(dir.read(&fifo).is_err());
        let folder = name(MODEL, 'd');
        std::fs::create_dir(dir.path().join(&folder)).unwrap();
        assert!(dir.read(&folder).is_err());
        // Cleaning removes none of them (only regular files), and the link's target stays.
        dir.clean(&[MODEL.to_owned()]).unwrap();
        assert!(target.exists());
        assert!(dir.path().join(&folder).is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_cache_folder_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, temp.path().join(DIR_NAME)).unwrap();
        assert!(CacheDir::open(temp.path()).is_err());
    }

    #[test]
    fn cleaning_keeps_the_two_most_recently_used_per_model_of_present_models_only() {
        let (_temp, dir) = fresh();
        let files: Vec<String> = ['a', 'b', 'c']
            .iter()
            .map(|tag| name(MODEL, *tag))
            .collect();
        for file in &files {
            dir.write(file, b"FAKE", Some(u64::MAX), 0).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // 'a' used last: it and 'c' stay, 'b' goes.
        dir.touch(&files[0]).unwrap();
        let other = name(OTHER, 'a');
        dir.write(&other, b"FAKE", Some(u64::MAX), 0).unwrap();
        let orphan = name("bbbbbbbbbbbbbbbb", 'a');
        dir.write(&orphan, b"FAKE", Some(u64::MAX), 0).unwrap();
        // A save in progress (a young temporary) and a stranger's file are left alone.
        let part = format!("{}.0123456789abcdef.part", files[1]);
        std::fs::write(dir.path().join(&part), b"x").unwrap();
        std::fs::write(dir.path().join("stray.txt"), b"x").unwrap();
        dir.clean(&[MODEL.to_owned(), OTHER.to_owned()]).unwrap();
        let mut left: Vec<String> = dir.list().unwrap().into_iter().map(|l| l.name).collect();
        left.sort();
        let mut want = vec![files[0].clone(), files[2].clone(), other];
        want.sort();
        assert_eq!(left, want);
        assert!(dir.path().join(&part).exists() && dir.path().join("stray.txt").exists());
    }

    #[test]
    fn removing_a_model_deletes_its_files_only_and_making_room_leaves_one() {
        let (_temp, dir) = fresh();
        for tag in ['a', 'b'] {
            dir.write(&name(MODEL, tag), b"FAKE", Some(u64::MAX), 0)
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        dir.write(&name(OTHER, 'a'), b"FAKE", Some(u64::MAX), 0)
            .unwrap();
        dir.make_room(MODEL).unwrap();
        let left: Vec<String> = dir.list().unwrap().into_iter().map(|l| l.name).collect();
        assert!(left.contains(&name(MODEL, 'b')) && !left.contains(&name(MODEL, 'a')));
        dir.remove_model(MODEL).unwrap();
        let left: Vec<String> = dir.list().unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(left, vec![name(OTHER, 'a')]);
    }
}
