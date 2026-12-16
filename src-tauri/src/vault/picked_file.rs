//! Opening a file the patient picked, to import or to restore from (#7).
//!
//! Everywhere else a file is opened without following a link and refused if it is a Windows
//! reparse point of any kind. A picked file is the one exception: OneDrive, with Files On-Demand,
//! and other cloud drives keep every file in a synced folder as a *cloud file* reparse point, also
//! once it is fully downloaded, and Documents and Desktop are often such folders. A cloud file is
//! still the file it says it is, on this volume, so it is let through. What a reparse point can do
//! that a file cannot is send the open somewhere else: those are the *name surrogates* (symbolic
//! links, junctions and mount points), and they stay refused, as does every tag that is neither.

use std::fs::File;
use std::io;
use std::path::Path;

/// `IO_REPARSE_TAG_CLOUD`, and with `CLOUD_TAG_MASK` its numbered forms `IO_REPARSE_TAG_CLOUD_1`
/// to `_F` (0x9000_101A to 0x9000_F01A), which carry a sync provider's number in bits 12 to 15.
#[cfg(any(windows, test))]
const IO_REPARSE_TAG_CLOUD: u32 = 0x9000_001A;
#[cfg(any(windows, test))]
const CLOUD_TAG_MASK: u32 = 0xFFFF_0FFF;
/// The bit `IsReparseTagNameSurrogate` tests: the reparse point stands for another named place.
#[cfg(any(windows, test))]
const NAME_SURROGATE_BIT: u32 = 0x2000_0000;

/// What a reparse tag means for a picked file.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReparseKind {
    /// A symbolic link, junction or mount point: opening it opens something else.
    NameSurrogate,
    /// A cloud drive's file, which may still have to be downloaded.
    CloudFile,
    /// Anything else, such as an app execution alias: not known to be a plain file.
    Other,
}

/// Sorts a reparse tag. The name-surrogate test comes first, so no tag is ever taken for a cloud
/// file while it can redirect the open.
#[cfg(any(windows, test))]
pub(crate) fn classify_reparse_tag(tag: u32) -> ReparseKind {
    if tag & NAME_SURROGATE_BIT != 0 {
        ReparseKind::NameSurrogate
    } else if tag & CLOUD_TAG_MASK == IO_REPARSE_TAG_CLOUD {
        ReparseKind::CloudFile
    } else {
        ReparseKind::Other
    }
}

/// Opens a picked file for reading: a regular file, never through a link, never a pipe or device.
/// The caller still bounds its size and checks what it holds.
#[cfg(not(windows))]
pub(crate) fn open_picked_read(path: &Path) -> io::Result<File> {
    super::open_regular_read(path)
}

/// Opens a picked file for reading: a regular file, never through a link, never a pipe or device.
/// The caller still bounds its size and checks what it holds.
///
/// A cloud file is opened twice. The first handle is opened without following anything, and its
/// own attributes and tag decide. Only for a cloud file is the path then opened again in the
/// ordinary way, which is the open a cloud drive downloads the file for; that second handle is
/// returned only if it is the very file the first one holds (same volume and file number), so a
/// path swapped for a link between the two opens is refused.
#[cfg(windows)]
pub(crate) fn open_picked_read(path: &Path) -> io::Result<File> {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;

    let not_regular = || io::Error::new(io::ErrorKind::InvalidData, "path is not a regular file");
    // Said of the path first, so that a folder or a link is "not a regular file" and not
    // whatever error opening it happens to give.
    if !std::fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(not_regular());
    }
    let mut options = OpenOptions::new();
    options
        .read(true)
        .custom_flags(super::FILE_FLAG_OPEN_REPARSE_POINT);
    let unfollowed = options.open(path)?;
    if !unfollowed.metadata()?.file_type().is_file() {
        return Err(not_regular());
    }
    let (attributes, tag) = windows_handle::attributes_and_tag(&unfollowed)?;
    if attributes & super::FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return Ok(unfollowed);
    }
    if classify_reparse_tag(tag) != ReparseKind::CloudFile {
        return Err(not_regular());
    }
    let downloading = OpenOptions::new().read(true).open(path)?;
    if !downloading.metadata()?.file_type().is_file()
        || windows_handle::identity(&downloading)? != windows_handle::identity(&unfollowed)?
    {
        return Err(not_regular());
    }
    Ok(downloading)
}

/// Marks a read error as the picked file's own, so that it is reported as that file not being
/// read and never as the vault's storage failing (`VaultError::from`).
#[derive(Debug)]
struct PickedFileNotRead;

impl std::fmt::Display for PickedFileNotRead {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a picked file could not be read")
    }
}

impl std::error::Error for PickedFileNotRead {}

/// Whether `error` came from reading a picked file through [`PickedReader`].
pub(crate) fn is_picked_file_not_read(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|source| source.is::<PickedFileNotRead>())
}

/// Reads a picked file. A cloud drive's file opens before it is downloaded, so being offline shows
/// only at the first read; that error is the file's, whatever kind the system gives it. Its kind
/// is kept, and an interrupted read is passed on as it is for the caller to retry.
///
/// Every picked file that is read goes through it: a document to import (`open_source_reader`), a
/// handover file (`open_profile_import_source`) and a backup to restore (`open_restore_source`).
pub(crate) struct PickedReader<R>(pub(crate) R);

/// A handover file is read out of order. A seek that fails is the picked file's too.
impl<R: io::Seek> io::Seek for PickedReader<R> {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.0
            .seek(to)
            .map_err(|error| io::Error::new(error.kind(), PickedFileNotRead))
    }
}

impl<R: io::Read> io::Read for PickedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer).map_err(|error| {
            if error.kind() == io::ErrorKind::Interrupted {
                error
            } else {
                io::Error::new(error.kind(), PickedFileNotRead)
            }
        })
    }
}

#[cfg(windows)]
pub(crate) mod windows_handle {
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        FileAttributeTagInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_TAG_INFO,
    };

    /// The handle's own attributes and reparse tag (the tag is 0 without a reparse point).
    pub(crate) fn attributes_and_tag(file: &File) -> io::Result<(u32, u32)> {
        let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
        // SAFETY: `info` is a FILE_ATTRIBUTE_TAG_INFO of the size given, and the handle is open.
        unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileAttributeTagInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
            )
        }
        .map_err(io::Error::other)?;
        Ok((info.FileAttributes, info.ReparseTag))
    }

    /// Which file the handle holds: its volume's serial number and its file number there.
    pub(crate) fn identity(file: &File) -> io::Result<(u32, u32, u32)> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `info` is the structure the call fills, and the handle is open.
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
            .map_err(io::Error::other)?;
        Ok((
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cloud_tag_is_a_cloud_file() {
        assert_eq!(classify_reparse_tag(0x9000_001A), ReparseKind::CloudFile);
        for provider in 1..=0xF_u32 {
            let tag = 0x9000_001A | (provider << 12);
            assert_eq!(
                classify_reparse_tag(tag),
                ReparseKind::CloudFile,
                "{tag:#x}"
            );
        }
    }

    #[test]
    fn links_junctions_and_mount_points_are_name_surrogates() {
        // IO_REPARSE_TAG_SYMLINK, IO_REPARSE_TAG_MOUNT_POINT (junctions and mount points), and
        // another vendor's tag that says it is a name surrogate.
        for tag in [0xA000_000C_u32, 0xA000_0003, 0x2000_7A11] {
            assert_eq!(
                classify_reparse_tag(tag),
                ReparseKind::NameSurrogate,
                "{tag:#x}"
            );
        }
        // A cloud tag with the name-surrogate bit added is a name surrogate, not a cloud file.
        assert_eq!(
            classify_reparse_tag(0x9000_001A | 0x2000_0000),
            ReparseKind::NameSurrogate
        );
    }

    #[test]
    fn other_tags_are_neither() {
        // IO_REPARSE_TAG_APPEXECLINK, IO_REPARSE_TAG_WCI, IO_REPARSE_TAG_DEDUP,
        // IO_REPARSE_TAG_WOF, IO_REPARSE_TAG_HSM, a vendor's own tag, a tag one bit away from the
        // cloud tag in its low bits and in its high bits, and no tag at all.
        for tag in [
            0x8000_001B_u32,
            0x8000_0018,
            0x8000_0013,
            0x8000_0017,
            0xC000_0004,
            0x0000_7A11,
            0x9000_001B,
            0x8000_001A,
            0,
        ] {
            assert_eq!(classify_reparse_tag(tag), ReparseKind::Other, "{tag:#x}");
        }
    }

    #[test]
    fn a_plain_file_opens_and_a_folder_or_a_missing_file_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("FAKE letter.pdf");
        std::fs::write(&file, b"%PDF-1.7 FAKE").unwrap();
        let mut read = Vec::new();
        io::Read::read_to_end(&mut open_picked_read(&file).unwrap(), &mut read).unwrap();
        assert_eq!(read, b"%PDF-1.7 FAKE");
        assert_eq!(
            open_picked_read(dir.path()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            open_picked_read(&dir.path().join("gone.pdf"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("FAKE letter.pdf");
        let link = dir.path().join("picked.pdf");
        std::fs::write(&target, b"%PDF-1.7 FAKE").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(open_picked_read(&target).is_ok());
        assert_eq!(
            open_picked_read(&link).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

/// On Windows itself: real reparse points, and a real cloud file from a small sync provider.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::io::Read;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
    use windows::core::{w, GUID, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{HANDLE, NTSTATUS};
    use windows::Win32::Storage::CloudFilters::{
        CfConnectSyncRoot, CfCreatePlaceholders, CfDisconnectSyncRoot, CfExecute,
        CfRegisterSyncRoot, CfUnregisterSyncRoot, CF_CALLBACK_INFO, CF_CALLBACK_PARAMETERS,
        CF_CALLBACK_REGISTRATION, CF_CALLBACK_TYPE_FETCH_DATA, CF_CALLBACK_TYPE_NONE,
        CF_CONNECTION_KEY, CF_CONNECT_FLAG_NONE, CF_CREATE_FLAG_NONE, CF_FS_METADATA,
        CF_HARDLINK_POLICY_NONE, CF_HYDRATION_POLICY, CF_HYDRATION_POLICY_FULL,
        CF_HYDRATION_POLICY_MODIFIER_NONE, CF_INSYNC_POLICY_NONE, CF_OPERATION_INFO,
        CF_OPERATION_PARAMETERS, CF_OPERATION_PARAMETERS_0, CF_OPERATION_PARAMETERS_0_0,
        CF_OPERATION_TYPE_TRANSFER_DATA, CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
        CF_PLACEHOLDER_CREATE_INFO, CF_PLACEHOLDER_MANAGEMENT_POLICY_DEFAULT, CF_POPULATION_POLICY,
        CF_POPULATION_POLICY_ALWAYS_FULL, CF_POPULATION_POLICY_MODIFIER_NONE,
        CF_REGISTER_FLAG_DISABLE_ON_DEMAND_POPULATION_ON_ROOT, CF_SYNC_POLICIES,
        CF_SYNC_REGISTRATION,
    };
    use windows::Win32::Storage::FileSystem::FILE_BASIC_INFO;
    use windows::Win32::System::IO::DeviceIoControl;

    const FAKE_PDF: &[u8] = b"%PDF-1.7\n% FAKE letter, served by the test's own sync provider\n";
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    /// A folder of the test's own, by a plain drive path (the Cloud Files calls take no `\\?\`).
    fn plain_temp_dir() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let full = dir.path().canonicalize().unwrap();
        let text = full.to_str().unwrap();
        let plain = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text));
        (dir, plain)
    }

    fn read_all(mut file: File) -> Vec<u8> {
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        data
    }

    fn tag_of(path: &Path) -> (u32, u32) {
        let mut options = std::fs::OpenOptions::new();
        options
            .read(true)
            .custom_flags(super::super::FILE_FLAG_OPEN_REPARSE_POINT);
        windows_handle::attributes_and_tag(&options.open(path).unwrap()).unwrap()
    }

    #[test]
    fn a_symbolic_link_to_a_pdf_is_refused() {
        let (_dir, root) = plain_temp_dir();
        let target = root.join("FAKE letter.pdf");
        let link = root.join("picked.pdf");
        std::fs::write(&target, FAKE_PDF).unwrap();
        std::os::windows::fs::symlink_file(&target, &link)
            .expect("making a symbolic link (needs Developer Mode or an administrator)");
        // The control: the file itself opens, and the link does lead to it.
        assert_eq!(read_all(open_picked_read(&target).unwrap()), FAKE_PDF);
        assert_eq!(std::fs::read(&link).unwrap(), FAKE_PDF);
        assert_eq!(
            classify_reparse_tag(tag_of(&link).1),
            ReparseKind::NameSurrogate
        );
        assert_eq!(
            open_picked_read(&link).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn a_junction_is_refused() {
        let (_dir, root) = plain_temp_dir();
        let folder = root.join("real");
        let junction = root.join("picked");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("FAKE letter.pdf"), FAKE_PDF).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&folder)
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J: {made:?}");
        // The control: the junction is a real one (a file is found through it), and its tag is a
        // name surrogate's.
        assert_eq!(
            std::fs::read(junction.join("FAKE letter.pdf")).unwrap(),
            FAKE_PDF
        );
        let mut options = std::fs::OpenOptions::new();
        // FILE_FLAG_BACKUP_SEMANTICS, to open a folder.
        options
            .read(true)
            .custom_flags(super::super::FILE_FLAG_OPEN_REPARSE_POINT | 0x0200_0000);
        let (_, tag) =
            windows_handle::attributes_and_tag(&options.open(&junction).unwrap()).unwrap();
        assert_eq!(tag, 0xA000_0003);
        assert_eq!(
            open_picked_read(&junction).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    /// A reparse point that is neither a link nor a cloud file: a vendor's own tag, set on a
    /// regular file as an app execution alias or a hierarchical store would set theirs.
    #[test]
    fn a_file_with_an_unknown_reparse_tag_is_refused() {
        const VENDOR_TAG: u32 = 0x0000_7A11;
        let (_dir, root) = plain_temp_dir();
        let file = root.join("FAKE letter.pdf");
        std::fs::write(&file, FAKE_PDF).unwrap();
        // The control: before the tag is set, the same file opens.
        assert_eq!(read_all(open_picked_read(&file).unwrap()), FAKE_PDF);

        // REPARSE_GUID_DATA_BUFFER: tag, data length, reserved, the vendor's GUID, the data.
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&VENDOR_TAG.to_le_bytes());
        buffer.extend_from_slice(&4_u16.to_le_bytes());
        buffer.extend_from_slice(&0_u16.to_le_bytes());
        buffer.extend_from_slice(&0x7A11_7A11_7A11_4A11_8A11_7A11_7A11_7A11_u128.to_le_bytes());
        buffer.extend_from_slice(b"FAKE");
        let mut options = std::fs::OpenOptions::new();
        options
            .write(true)
            .custom_flags(super::super::FILE_FLAG_OPEN_REPARSE_POINT);
        let handle = options.open(&file).unwrap();
        let mut returned = 0_u32;
        // SAFETY: the buffer is the REPARSE_GUID_DATA_BUFFER the control code takes, of the
        // length given; nothing is written back.
        unsafe {
            DeviceIoControl(
                HANDLE(handle.as_raw_handle()),
                FSCTL_SET_REPARSE_POINT,
                Some(buffer.as_ptr().cast()),
                buffer.len() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            )
        }
        .expect("setting a vendor reparse tag on a regular file");
        drop(handle);

        let (attributes, tag) = tag_of(&file);
        assert_ne!(attributes & super::super::FILE_ATTRIBUTE_REPARSE_POINT, 0);
        assert_eq!(tag, VENDOR_TAG);
        assert_eq!(classify_reparse_tag(tag), ReparseKind::Other);
        assert_eq!(
            open_picked_read(&file).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    static DOWNLOADS: AtomicUsize = AtomicUsize::new(0);
    static TRANSFER_RESULT: AtomicI32 = AtomicI32::new(0);

    /// The provider's answer when Windows asks for a file's bytes: the whole FAKE document.
    unsafe extern "system" fn fetch_data(
        info: *const CF_CALLBACK_INFO,
        _parameters: *const CF_CALLBACK_PARAMETERS,
    ) {
        // SAFETY: Windows passes a valid CF_CALLBACK_INFO for the length of the call.
        let info = unsafe { &*info };
        DOWNLOADS.fetch_add(1, Ordering::SeqCst);
        let operation = CF_OPERATION_INFO {
            StructSize: size_of::<CF_OPERATION_INFO>() as u32,
            Type: CF_OPERATION_TYPE_TRANSFER_DATA,
            ConnectionKey: info.ConnectionKey,
            TransferKey: info.TransferKey,
            CorrelationVector: std::ptr::null(),
            SyncStatus: std::ptr::null(),
            RequestKey: info.RequestKey,
        };
        let mut parameters = CF_OPERATION_PARAMETERS {
            // CF_SIZE_OF_OP_PARAM(TransferData)
            ParamSize: (std::mem::offset_of!(CF_OPERATION_PARAMETERS, Anonymous)
                + size_of::<CF_OPERATION_PARAMETERS_0_0>()) as u32,
            Anonymous: CF_OPERATION_PARAMETERS_0 {
                TransferData: CF_OPERATION_PARAMETERS_0_0 {
                    Flags: Default::default(),
                    CompletionStatus: NTSTATUS(0),
                    Buffer: FAKE_PDF.as_ptr().cast(),
                    Offset: 0,
                    Length: FAKE_PDF.len() as i64,
                },
            },
        };
        // SAFETY: both structures are filled as CfExecute's transfer operation takes them, and
        // the buffer outlives the call.
        let result = unsafe { CfExecute(&operation, &mut parameters) };
        TRANSFER_RESULT.store(
            result.err().map_or(0, |error| error.code().0),
            Ordering::SeqCst,
        );
    }

    /// A registered and connected sync root, taken down again when dropped.
    struct SyncRoot {
        path: Vec<u16>,
        connection: Option<CF_CONNECTION_KEY>,
    }
    impl Drop for SyncRoot {
        fn drop(&mut self) {
            // SAFETY: the key came from CfConnectSyncRoot, and the path is NUL-terminated.
            unsafe {
                if let Some(connection) = self.connection.take() {
                    let _ = CfDisconnectSyncRoot(connection);
                }
                let _ = CfUnregisterSyncRoot(PCWSTR(self.path.as_ptr()));
            }
        }
    }

    /// Makes `root` a cloud drive's folder served by this test, with one file that is not
    /// downloaded yet.
    fn cloud_folder_with_one_file(root: &Path, name: &str) -> windows::core::Result<SyncRoot> {
        let path = wide(root.as_os_str());
        let registration = CF_SYNC_REGISTRATION {
            StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32,
            ProviderName: w!("myCarlos test provider"),
            ProviderVersion: w!("1.0"),
            SyncRootIdentity: std::ptr::null(),
            SyncRootIdentityLength: 0,
            FileIdentity: std::ptr::null(),
            FileIdentityLength: 0,
            ProviderId: GUID::from_u128(0x6d79_4361_726c_4f73_8a11_7465_7374_0007),
        };
        let policies = CF_SYNC_POLICIES {
            StructSize: size_of::<CF_SYNC_POLICIES>() as u32,
            Hydration: CF_HYDRATION_POLICY {
                Primary: CF_HYDRATION_POLICY_FULL,
                Modifier: CF_HYDRATION_POLICY_MODIFIER_NONE,
            },
            Population: CF_POPULATION_POLICY {
                Primary: CF_POPULATION_POLICY_ALWAYS_FULL,
                Modifier: CF_POPULATION_POLICY_MODIFIER_NONE,
            },
            InSync: CF_INSYNC_POLICY_NONE,
            HardLink: CF_HARDLINK_POLICY_NONE,
            PlaceholderManagement: CF_PLACEHOLDER_MANAGEMENT_POLICY_DEFAULT,
        };
        // SAFETY: the structures carry their own sizes and the strings are NUL-terminated.
        unsafe {
            CfRegisterSyncRoot(
                PCWSTR(path.as_ptr()),
                &registration,
                &policies,
                CF_REGISTER_FLAG_DISABLE_ON_DEMAND_POPULATION_ON_ROOT,
            )?;
        }
        let mut sync_root = SyncRoot {
            path,
            connection: None,
        };
        let callbacks = [
            CF_CALLBACK_REGISTRATION {
                Type: CF_CALLBACK_TYPE_FETCH_DATA,
                Callback: Some(fetch_data),
            },
            CF_CALLBACK_REGISTRATION {
                Type: CF_CALLBACK_TYPE_NONE,
                Callback: None,
            },
        ];
        // SAFETY: the table ends with CF_CALLBACK_TYPE_NONE, and its callback lives for the test.
        sync_root.connection = Some(unsafe {
            CfConnectSyncRoot(
                PCWSTR(sync_root.path.as_ptr()),
                callbacks.as_ptr(),
                None,
                CF_CONNECT_FLAG_NONE,
            )?
        });

        let file_name = wide(std::ffi::OsStr::new(name));
        let identity = b"FAKE-1";
        // 2026-01-01, as a FILETIME.
        let when = 134_116_992_000_000_000_i64;
        let mut placeholders = [CF_PLACEHOLDER_CREATE_INFO {
            RelativeFileName: PCWSTR(file_name.as_ptr()),
            FsMetadata: CF_FS_METADATA {
                BasicInfo: FILE_BASIC_INFO {
                    CreationTime: when,
                    LastAccessTime: when,
                    LastWriteTime: when,
                    ChangeTime: when,
                    FileAttributes: FILE_ATTRIBUTE_NORMAL,
                },
                FileSize: FAKE_PDF.len() as i64,
            },
            FileIdentity: identity.as_ptr().cast(),
            FileIdentityLength: identity.len() as u32,
            Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
            Result: HRESULT(0),
            CreateUsn: 0,
        }];
        let mut made = 0_u32;
        // SAFETY: one filled entry, whose strings and identity outlive the call.
        unsafe {
            CfCreatePlaceholders(
                PCWSTR(sync_root.path.as_ptr()),
                &mut placeholders,
                CF_CREATE_FLAG_NONE,
                Some(&mut made),
            )?;
        }
        placeholders[0].Result.ok()?;
        assert_eq!(made, 1);
        Ok(sync_root)
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        /// 1: cloud files are shown to this process as plain files; 2: as what they are.
        fn RtlQueryProcessPlaceholderCompatibilityMode() -> i8;
    }

    /// The whole of #7 on a real cloud file: Windows' own Cloud Files API makes a folder a cloud
    /// drive's, this test is its sync provider, and the document in it is not on the disk until
    /// something reads it.
    #[test]
    fn a_cloud_file_that_is_not_downloaded_yet_is_downloaded_and_imported() {
        let (_dir, root) = plain_temp_dir();
        let name = "FAKE cloud letter.pdf";
        let _sync_root = cloud_folder_with_one_file(&root, name)
            .expect("registering a sync root and making a placeholder (Cloud Files API)");
        let picked = root.join(name);

        // What this process is shown, for whoever reads the log.
        // SAFETY: the call takes nothing and returns the process's mode.
        let mode = unsafe { RtlQueryProcessPlaceholderCompatibilityMode() };
        let (attributes, tag) = tag_of(&picked);
        eprintln!(
            "placeholder compatibility mode {mode}, attributes {attributes:#x}, tag {tag:#x}"
        );
        assert_ne!(
            attributes & super::super::FILE_ATTRIBUTE_REPARSE_POINT,
            0,
            "the cloud file is shown to this process as a reparse point (mode {mode})"
        );
        assert_eq!(
            classify_reparse_tag(tag),
            ReparseKind::CloudFile,
            "{tag:#x}"
        );
        assert_ne!(
            attributes & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            0,
            "the file's bytes are not on the disk yet"
        );
        assert_eq!(DOWNLOADS.load(Ordering::SeqCst), 0);

        // The control: the opener every other file goes through refuses it, as imports did
        // before #7, and asks for no download.
        assert_eq!(
            super::super::open_regular_read(&picked).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(DOWNLOADS.load(Ordering::SeqCst), 0);

        // Picked, it is downloaded by the provider and read whole.
        let opened = open_picked_read(&picked).expect("opening the cloud file");
        assert_eq!(read_all(opened), FAKE_PDF);
        assert!(
            DOWNLOADS.load(Ordering::SeqCst) >= 1,
            "the provider was asked"
        );
        assert_eq!(TRANSFER_RESULT.load(Ordering::SeqCst), 0, "CfExecute");

        // Downloaded, it is still a cloud file (as every file in a OneDrive folder is), still
        // refused by the strict opener, and it imports into a vault.
        let (attributes, tag) = tag_of(&picked);
        eprintln!("after the download: attributes {attributes:#x}, tag {tag:#x}");
        assert_eq!(
            classify_reparse_tag(tag),
            ReparseKind::CloudFile,
            "{tag:#x}"
        );
        assert!(super::super::open_regular_read(&picked).is_err());

        let vault_home = tempfile::tempdir().unwrap();
        let store = super::super::VaultStore::new(vault_home.path().join("vault"));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Patient", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let outcome = store
            .import(
                profile,
                vec![],
                vec![super::super::ImportSource {
                    display_name: name.to_owned(),
                    reader: Box::new(open_picked_read(&picked).unwrap()),
                }],
                2,
            )
            .unwrap();
        assert_eq!(outcome.imported.len(), 1);
        let names: Vec<_> = store
            .snapshot()
            .unwrap()
            .records
            .iter()
            .map(|record| record.display_name.clone())
            .collect();
        assert_eq!(names, [name]);
    }
}
