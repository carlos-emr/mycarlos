//! Files handed to the app by the operating system: the Share menu on Android, "Open with" on
//! the Mac and iPhone, and file paths on the command line on Windows and Linux.
//!
//! A received file is never written to the vault on arrival. It waits here, known to the page
//! only by an opaque id and a cleaned name, until the patient unlocks and confirms it (#49).
//! Paths and URIs never leave Rust.

use std::ffi::OsString;
use std::io::{self, Cursor, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tauri::Url;
use uuid::Uuid;

use crate::sealed_inbox::ItemId;
use crate::vault::{sanitize_basename, MANUAL_IMPORT_LABEL, MAX_IMPORT_FILES};

/// How far into a file "%PDF-" may start. PDF readers accept a short preamble before the header.
pub(crate) const PDF_HEADER_WINDOW: usize = 1024;

/// Where a received file can be read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReceivedSource {
    /// A local file, opened later with the no-follow and reparse-point checks.
    Path(PathBuf),
    /// An Android content URI, read through the file-system plugin.
    ContentUri(Url),
    /// A file sealed into the inbox while the vault was locked (#49), offered at unlock: opened
    /// later with the vault's inbox keys, so nothing readable is ever on disk.
    Inbox(ItemId),
}

/// Which platform's rules apply to an opened URL. Passed in, so both can be tested anywhere.
// Each platform builds one variant; the tests build both.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum OpenedPlatform<'a> {
    /// Only another app's content provider is accepted; `own_authority` is this app's own.
    Android { own_authority: &'a str },
    /// The Mac and iPhone hand over `file:` URLs.
    Apple,
}

/// The URL as a source, or `None` when it must be dropped: shared text arrives as a `data:` or
/// web URL, and on Android a `file:` URL or our own provider could point at this app's private
/// files.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "ios", target_os = "android")),
    allow(dead_code)
)]
pub(crate) fn accept_opened_url(url: &Url, platform: OpenedPlatform<'_>) -> Option<ReceivedSource> {
    match (platform, url.scheme()) {
        (OpenedPlatform::Android { own_authority }, "content") => {
            let authority = url.host_str().filter(|host| !host.is_empty())?;
            (!authority.eq_ignore_ascii_case(own_authority))
                .then(|| ReceivedSource::ContentUri(url.clone()))
        }
        (OpenedPlatform::Apple, "file") => url.to_file_path().ok().map(ReceivedSource::Path),
        _ => None,
    }
}

/// File paths given on the command line ("Open with" and "Send to" on Windows, a desktop
/// entry's file code on Linux): how many were offered, and those kept. The first argument is
/// the program, and options are not offers. Relative paths are dropped: the app's working
/// directory is not one the user chose.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub(crate) fn accept_command_line(
    args: impl IntoIterator<Item = OsString>,
) -> (usize, Vec<ReceivedSource>) {
    let offered: Vec<PathBuf> = args
        .into_iter()
        .skip(1)
        .filter(|arg| !arg.to_string_lossy().starts_with('-'))
        .map(PathBuf::from)
        .collect();
    let kept = offered
        .iter()
        .filter(|path| path.is_absolute() && !is_device_path(path))
        .cloned()
        .map(ReceivedSource::Path)
        .collect();
    (offered.len(), kept)
}

/// A Windows device or raw-volume path that a program named on its command line must never open:
/// `\\.\` (a device namespace: a pipe, a COM port, a disk) and `\\?\` anything but a drive
/// (`\\?\C:\`) or a UNC share (`\\?\UNC\`). Opening one can block, or read something that is
/// not a file the patient chose. A plain drive path and a plain UNC path stay (the handle is also
/// checked to be a regular file before anything is read: `vault::open_regular_read`).
fn is_device_path(path: &std::path::Path) -> bool {
    let text = path.to_string_lossy();
    if text.starts_with("\\\\.\\") {
        return true;
    }
    match text.strip_prefix("\\\\?\\") {
        None => false,
        Some(rest) => {
            let drive = rest.as_bytes();
            let is_drive = drive.len() >= 3
                && drive[0].is_ascii_alphabetic()
                && drive[1] == b':'
                && drive[2] == b'\\';
            let is_unc = rest.len() >= 4 && rest[..4].eq_ignore_ascii_case("UNC\\");
            !(is_drive || is_unc)
        }
    }
}

/// The name shown for a received file before it is cleaned by the vault's own naming rules.
pub(crate) fn received_name(source: &ReceivedSource) -> String {
    let raw = match source {
        ReceivedSource::Path(path) => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        ReceivedSource::ContentUri(url) => url
            .path_segments()
            .and_then(|mut segments| segments.next_back())
            .map(|segment| {
                percent_encoding::percent_decode_str(segment)
                    .decode_utf8_lossy()
                    .into_owned()
            }),
        // Named by the sealed meta when it is offered, never from here.
        ReceivedSource::Inbox(_) => None,
    };
    match raw {
        // A provider's last segment is often an opaque id ("msf:31"), not a file name. The
        // vault's own cleaning is applied now, so the list shows the name the record will get.
        Some(name) if has_pdf_extension(&name) => sanitize_basename(&name),
        _ => "Shared document.pdf".to_owned(),
    }
}

fn has_pdf_extension(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && extension.eq_ignore_ascii_case("pdf"))
}

/// Marks an `io::Error` as "this file is not a PDF", so the caller can say so plainly.
#[derive(Debug)]
pub(crate) struct NotPdf;

impl std::fmt::Display for NotPdf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the file is not a PDF")
    }
}

impl std::error::Error for NotPdf {}

pub(crate) fn is_not_pdf(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|source| source.is::<NotPdf>())
}

/// What a file that may be imported is, decided from its own first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileKind {
    Pdf,
    Jpeg,
    Png,
}

/// Reads the start of `reader` and says what it is: a JPEG when it starts FF D8 FF, a PNG when it
/// starts with the PNG signature, a PDF when
/// "%PDF-" begins within the first `PDF_HEADER_WINDOW` bytes, and refused (`NotPdf`) otherwise.
/// A picture is decided first, so a picture that merely carries the text "%PDF-" in its metadata is
/// still cleaned as a picture and never kept as it came. The bytes read are put back in front.
pub(crate) fn classify(
    mut reader: Box<dyn Read + Send>,
) -> io::Result<(FileKind, Box<dyn Read + Send>)> {
    let mut head = Vec::with_capacity(PDF_HEADER_WINDOW);
    let mut chunk = [0_u8; PDF_HEADER_WINDOW];
    while head.len() < PDF_HEADER_WINDOW {
        let read = reader.read(&mut chunk[..PDF_HEADER_WINDOW - head.len()])?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..read]);
    }
    let kind = if crate::photo::looks_like_jpeg(&head) {
        FileKind::Jpeg
    } else if crate::photo_png::looks_like_png(&head) {
        FileKind::Png
    } else if head.windows(5).any(|window| window == b"%PDF-") {
        FileKind::Pdf
    } else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, NotPdf));
    };
    Ok((kind, Box::new(Cursor::new(head).chain(reader))))
}

/// Why a share was refused as a whole.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ShareRefused {
    /// More than `MAX_IMPORT_FILES` files, in this share or waiting in total.
    TooMany,
    /// Nothing in the share was a file the app accepts.
    NothingUsable,
}

/// One file waiting for the patient's decision.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone)]
pub(crate) struct ReceivedFile {
    pub(crate) source: ReceivedSource,
    pub(crate) name: String,
}
redact_debug!(ReceivedFile);

/// What the app could not take since the page last asked, so the patient is told. It holds
/// counts only, never a name or address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceiveNotice {
    /// Items that were not files the app accepts: shared text, web links, another app's
    /// private files.
    pub(crate) dropped: usize,
    /// Shares refused whole, because the files waiting would pass the import limit.
    pub(crate) refused_shares: usize,
    /// Files sealed into the inbox while the vault was locked (#49): kept for a few days, and
    /// offered for adding at the next unlock.
    pub(crate) sealed: usize,
    /// Files the inbox could not keep (it is full, the disk is, or the file could not be read):
    /// the patient shares them again.
    pub(crate) not_kept: usize,
    /// Sealed files this unlock removed because they were past their age or did not open (#49):
    /// a count only, never a name.
    pub(crate) inbox_removed: usize,
    /// The inbox key file was not the one this vault derives (something else changed it): said
    /// once, and the right file was written. Files shared since it changed were not kept.
    pub(crate) inbox_key_changed: bool,
}

/// What the page may see of a waiting file.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceivedSummary {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// The label the document will carry once added.
    pub(crate) source_label: &'static str,
    /// The file was named by a program started with its path (Open with, Send to, a second launch)
    /// rather than shared by another app: the renderer asks the patient before it is added.
    pub(crate) needs_confirm: bool,
    /// The file was sealed while the vault was locked (#49): the patient may Remove it, which
    /// deletes it, where Not now keeps it for the next unlock.
    pub(crate) sealed: bool,
}

/// What a page may be told of the waiting files while the vault is NOT known to be unlocked
/// (locked, or busy being unlocked or moved): that they wait, and how many, and nothing that
/// names one. A file's name can be a diagnosis or a person's name, and the in-memory fallback
/// (a share made while no inbox could take it) holds it with its name, so keeping names off the
/// lock screen is enforced here, in native code, and not left to the screen's own rule. Only
/// `Some(true)` leaves the names in.
pub(crate) fn without_names_unless_unlocked(
    mut files: Vec<ReceivedSummary>,
    unlocked: Option<bool>,
) -> Vec<ReceivedSummary> {
    if unlocked != Some(true) {
        for file in &mut files {
            file.name.clear();
        }
    }
    files
}
redact_debug!(ReceivedSummary);

/// OS receipts, including shares accepted before setup can determine which vault owns the inbox.
#[derive(Default)]
pub(crate) struct ReceivedFiles {
    waiting: Mutex<Waiting>,
    notice: Mutex<ReceiveNotice>,
    receipts: Mutex<Receipts>,
}

#[derive(Default)]
struct Receipts {
    sealer: Option<Arc<dyn Sealer>>,
    /// Keep each share together until setup can seal it or offer it from memory.
    before_setup: Vec<Vec<ReceivedSource>>,
}

/// What a sealer did with a share: how each file ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SealTally {
    /// Sealed into the inbox.
    pub(crate) kept: usize,
    /// Not a PDF: not kept, and counted with the items the app does not accept.
    pub(crate) not_pdf: usize,
    /// Could not be kept: a cap, a full disk, a file that could not be read.
    pub(crate) not_kept: usize,
}

/// Seals files received while the vault is locked (#49). The sealer, not this module, knows
/// whether the vault is locked and whether an inbox has a key; it reads each source itself.
pub(crate) trait Sealer: Send + Sync {
    /// Seals `sources` now, or returns `None` when receipts are not being sealed at this moment
    /// (the vault is open, or there is no inbox key yet), so that they are held in memory as before.
    /// A share is never half held and half sealed.
    fn seal(&self, sources: &[ReceivedSource]) -> Option<SealTally>;
}

#[derive(Default)]
struct Waiting {
    files: Vec<(Uuid, ReceivedFile)>,
    /// How many files an import has taken and not finished. They count against the limit:
    /// a failed import puts them back, and that must not take the total past it.
    taken: usize,
    /// How many times the list was cleared for a move to another vault (`clear`). Work that
    /// started before a clear (an unlock's inbox reconciliation) compares it, under this same
    /// lock, so it never adds one vault's files to the list after the screen moved on (#420
    /// review).
    clears: u64,
}

impl ReceivedFiles {
    /// Initial argv and Windows second launches use exactly the same filtering and quota.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    pub(crate) fn receive_command_line(&self, args: impl IntoIterator<Item = OsString>) {
        let (offered, sources) = accept_command_line(args);
        self.receive(offered, sources);
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn notice(&self) -> MutexGuard<'_, ReceiveNotice> {
        self.notice.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in what the operating system handed over: `offered` items, of which `sources`
    /// were accepted. What was dropped or refused is kept for the page's next notice.
    pub(crate) fn receive(&self, offered: usize, sources: Vec<ReceivedSource>) {
        let dropped = offered.saturating_sub(sources.len());
        if sources.is_empty() || sources.len() > MAX_IMPORT_FILES {
            let mut notice = self.notice();
            notice.dropped += dropped;
            notice.refused_shares += usize::from(!sources.is_empty());
            return;
        }
        let mut receipts = self.receipts.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(sealer) = receipts.sealer.clone() else {
            let pending: usize = receipts.before_setup.iter().map(Vec::len).sum();
            let mut notice = self.notice();
            notice.dropped += dropped;
            if pending + sources.len() <= MAX_IMPORT_FILES {
                receipts.before_setup.push(sources);
            } else {
                notice.refused_shares += 1;
            }
            return;
        };
        drop(receipts);
        self.deliver_share(sealer.as_ref(), dropped, sources);
    }

    fn deliver_share(&self, sealer: &dyn Sealer, dropped: usize, sources: Vec<ReceivedSource>) {
        if let Some(tally) = sealer.seal(&sources) {
            let mut notice = self.notice();
            notice.dropped += dropped + tally.not_pdf;
            notice.sealed += tally.kept;
            notice.not_kept += tally.not_kept;
            return;
        }
        let refused = self.add_share(sources).is_err();
        let mut notice = self.notice();
        notice.dropped += dropped;
        notice.refused_shares += usize::from(refused);
    }

    /// Installs the sealer for files received while the vault is locked. Called once at start-up,
    /// once the app can open a source.
    ///
    /// The shares that arrived before this are sealed here, on the setup thread and under the
    /// receipt gate: that ordering is deliberate (nothing may unlock, or change which vault owns a
    /// share, before the earlier shares are in the inbox), but a cold start from a share of several
    /// large PDFs waits for that I/O (up to `MAX_IMPORT_FILES` files of 100 MiB, each synced). Not
    /// measured on a phone yet (#420 review); a worker that holds the gate until it is done would
    /// need the store to be managed after it, which setup cannot defer.
    pub(crate) fn set_sealer(&self, sealer: Arc<dyn Sealer>) {
        // A concurrent callback must not deliver ahead of the initial argv or an earlier share.
        // Only startup holds this receipt gate during I/O; waiting files and notices have their
        // own locks, and the app publishes its StoreHandle after this handoff.
        let mut receipts = self.receipts.lock().unwrap_or_else(PoisonError::into_inner);
        for share in receipts.before_setup.drain(..) {
            self.deliver_share(sealer.as_ref(), 0, share);
        }
        receipts.sealer = Some(sealer);
    }

    /// Forgets the files waiting to be imported (not those an import has taken, which it finishes
    /// or puts back). Called when the screen moves to another vault (#357): what the operating
    /// system offered the app while one vault was open must not follow the owner into another.
    /// The counts an unlock's reconciliation of the sealed inbox left in the notice are that
    /// vault's too, so they go as well (taken under the list's lock, then the notice's: the order
    /// `add_sealed_unless_cleared` uses, and nothing takes them the other way round).
    pub(crate) fn clear(&self) {
        let mut waiting = self.waiting();
        waiting.files.clear();
        waiting.clears = waiting.clears.wrapping_add(1);
        let mut notice = self.notice();
        notice.inbox_removed = 0;
        notice.inbox_key_changed = false;
    }

    /// A mark of the list's current session, to give to `add_sealed_unless_cleared`: it changes
    /// whenever `clear` runs.
    pub(crate) fn clears(&self) -> u64 {
        self.waiting().clears
    }

    /// The notice since the last call, cleared.
    pub(crate) fn take_notice(&self) -> ReceiveNotice {
        std::mem::take(&mut *self.notice())
    }

    /// Adds one share. It is refused whole when it, or the total waiting (counting files an
    /// import has taken), would exceed the import limit, so a patient never sees part of what
    /// they shared silently left out.
    pub(crate) fn add_share(
        &self,
        sources: Vec<ReceivedSource>,
    ) -> Result<Vec<Uuid>, ShareRefused> {
        if sources.is_empty() {
            return Err(ShareRefused::NothingUsable);
        }
        let mut waiting = self.waiting();
        if waiting.files.len() + waiting.taken + sources.len() > MAX_IMPORT_FILES {
            return Err(ShareRefused::TooMany);
        }
        let mut ids = Vec::with_capacity(sources.len());
        for source in sources {
            let id = Uuid::new_v4();
            let name = received_name(&source);
            waiting.files.push((id, ReceivedFile { source, name }));
            ids.push(id);
        }
        Ok(ids)
    }

    pub(crate) fn list(&self) -> Vec<ReceivedSummary> {
        self.waiting()
            .files
            .iter()
            .map(|(id, file)| ReceivedSummary {
                id: *id,
                name: file.name.clone(),
                source_label: MANUAL_IMPORT_LABEL,
                needs_confirm: matches!(
                    file.source,
                    ReceivedSource::Path(_) | ReceivedSource::Inbox(_)
                ),
                sealed: matches!(file.source, ReceivedSource::Inbox(_)),
            })
            .collect()
    }

    /// Offers the items an unlock found in the sealed inbox (#49), each with the name its sealed
    /// meta holds, for the patient to confirm. An item already waiting is not added twice, and
    /// nothing beyond the import limit is (what does not fit stays in the inbox for a later
    /// unlock). Returns how many were added. The app offers them through
    /// `add_sealed_unless_cleared`; this form, with no session mark, is for tests.
    #[cfg(test)]
    pub(crate) fn add_sealed(&self, items: Vec<(ItemId, String)>) -> usize {
        Self::add_sealed_to(&mut self.waiting(), items)
    }

    /// `add_sealed`, but nothing is added when the list was cleared since `clears` was read: the
    /// items were found in the inbox of a vault the screen has since moved away from, and their
    /// names must not be offered in another vault's session. The same reconciliation's counts for
    /// the page's notice (`removed` items past their age or that did not open, and whether the key
    /// changed) are that vault's too, and are noted under the same lock and the same check. So a
    /// `clear` comes wholly before (nothing added or noted) or wholly after (it removes the items
    /// and the counts). `None` when the list was cleared, else how many items were added.
    pub(crate) fn add_sealed_unless_cleared(
        &self,
        clears: u64,
        items: Vec<(ItemId, String)>,
        removed: usize,
        key_changed: bool,
    ) -> Option<usize> {
        let mut waiting = self.waiting();
        if waiting.clears != clears {
            return None;
        }
        let added = Self::add_sealed_to(&mut waiting, items);
        // Lock order: the list, then the notice (as in `clear`).
        let mut notice = self.notice();
        notice.inbox_removed += removed;
        notice.inbox_key_changed |= key_changed;
        Some(added)
    }

    fn add_sealed_to(waiting: &mut Waiting, items: Vec<(ItemId, String)>) -> usize {
        let mut added = 0;
        for (item, name) in items {
            if waiting
                .files
                .iter()
                .any(|(_, file)| file.source == ReceivedSource::Inbox(item))
            {
                continue;
            }
            if waiting.files.len() + waiting.taken + 1 > MAX_IMPORT_FILES {
                break;
            }
            waiting.files.push((
                Uuid::new_v4(),
                ReceivedFile {
                    source: ReceivedSource::Inbox(item),
                    name,
                },
            ));
            added += 1;
        }
        added
    }

    /// The SEALED files among those named, as (waiting id, item), WITHOUT forgetting any: the
    /// caller deletes each item (the patient chose Remove, not Not now) and then forgets only the
    /// ones it really deleted (`forget`), so a file that could not be deleted keeps waiting. A file
    /// that is not sealed (an "Open with" file waiting in the same question) is not named: it
    /// stays waiting.
    pub(crate) fn sealed_named(&self, ids: &[Uuid]) -> Vec<(Uuid, ItemId)> {
        self.waiting()
            .files
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .filter_map(|(id, file)| match file.source {
                ReceivedSource::Inbox(item) => Some((*id, item)),
                _ => None,
            })
            .collect()
    }

    /// Forgets exactly the waiting files named (the patient said Cancel): nothing was stored, and
    /// a file that arrived since, or one an import has taken, is not touched. Unknown ids are
    /// ignored. Returns how many were forgotten.
    pub(crate) fn forget(&self, ids: &[Uuid]) -> usize {
        let mut waiting = self.waiting();
        let before = waiting.files.len();
        waiting.files.retain(|(id, _)| !ids.contains(id));
        before - waiting.files.len()
    }

    /// Removes and returns exactly the files named, in arrival order, or nothing at all when
    /// any id is unknown or repeated: an import must not quietly take fewer files than confirmed.
    /// The import then calls `finish` or `restore` with them.
    pub(crate) fn take(&self, ids: &[Uuid]) -> Option<Vec<(Uuid, ReceivedFile)>> {
        let mut waiting = self.waiting();
        let wanted: std::collections::HashSet<Uuid> = ids.iter().copied().collect();
        if wanted.len() != ids.len()
            || !wanted
                .iter()
                .all(|id| waiting.files.iter().any(|(known, _)| known == id))
        {
            return None;
        }
        let (taken, kept): (Vec<_>, Vec<_>) = waiting
            .files
            .drain(..)
            .partition(|(id, _)| wanted.contains(id));
        waiting.files = kept;
        waiting.taken += taken.len();
        Some(taken)
    }

    /// Ends an import that added the files it took.
    pub(crate) fn finish(&self, taken: &[(Uuid, ReceivedFile)]) {
        let mut waiting = self.waiting();
        waiting.taken = waiting.taken.saturating_sub(taken.len());
    }

    /// Puts back files an import took and could not finish, ahead of any received since.
    pub(crate) fn restore(&self, taken: Vec<(Uuid, ReceivedFile)>) {
        let mut waiting = self.waiting();
        waiting.taken = waiting.taken.saturating_sub(taken.len());
        let later = std::mem::replace(&mut waiting.files, taken);
        waiting.files.extend(later);
    }

    /// The ids of the waiting files that need no question: those shared from another app (a
    /// content URI), which are added as they arrive. A file named by a path never is.
    pub(crate) fn ids_needing_no_question(&self) -> Vec<Uuid> {
        self.list()
            .into_iter()
            .filter(|file| !file.needs_confirm)
            .map(|file| file.id)
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.waiting().files.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn sealed_items_found_before_a_move_to_another_vault_are_not_offered_after_it() {
        let waiting = ReceivedFiles::default();
        let found = || vec![(ItemId([1; 16]), "FAKE letter.pdf".to_owned())];
        // A reconciliation that began before the move: its mark is stale, nothing is added.
        let before = waiting.clears();
        waiting.clear();
        assert_ne!(waiting.clears(), before);
        assert_eq!(
            waiting.add_sealed_unless_cleared(before, found(), 0, false),
            None
        );
        assert!(waiting.list().is_empty());
        // One that began in this session offers its items as `add_sealed` does.
        let now = waiting.clears();
        assert_eq!(
            waiting.add_sealed_unless_cleared(now, found(), 0, false),
            Some(1)
        );
        assert_eq!(waiting.list().len(), 1);
        assert!(waiting.list()[0].sealed);
        assert_eq!(
            waiting.add_sealed_unless_cleared(now, found(), 0, false),
            Some(0),
            "already waiting"
        );
    }

    #[test]
    fn an_unlocks_inbox_counts_reach_only_that_vaults_session() {
        let waiting = ReceivedFiles::default();
        let found = || vec![(ItemId([1; 16]), "FAKE letter.pdf".to_owned())];
        // A stale mark: neither the items nor the counts are given.
        let before = waiting.clears();
        waiting.clear();
        assert_eq!(
            waiting.add_sealed_unless_cleared(before, found(), 2, true),
            None
        );
        assert_eq!(waiting.take_notice(), ReceiveNotice::default());
        // This session's mark: the counts are noted with the items.
        assert_eq!(
            waiting.add_sealed_unless_cleared(waiting.clears(), found(), 2, true),
            Some(1)
        );
        let notice = waiting.take_notice();
        assert_eq!(notice.inbox_removed, 2);
        assert!(notice.inbox_key_changed);
        // Noted, then the screen moves to another vault before the page reads them: the move
        // takes the counts with the items, so the other vault's page is told nothing of them.
        let another = vec![(ItemId([2; 16]), "FAKE second letter.pdf".to_owned())];
        assert_eq!(
            waiting.add_sealed_unless_cleared(waiting.clears(), another, 3, true),
            Some(1)
        );
        waiting.clear();
        assert!(waiting.list().is_empty());
        assert_eq!(waiting.take_notice(), ReceiveNotice::default());
    }

    #[test]
    fn a_move_to_another_vault_keeps_the_notice_of_what_the_operating_system_handed_over() {
        // Only the inbox counts are a vault's: shared items dropped or refused while the app was
        // open are about what was shared, and stay for the page to report.
        let waiting = ReceivedFiles::default();
        waiting.receive(1, Vec::new());
        waiting.clear();
        assert_eq!(waiting.take_notice().dropped, 1);
    }

    #[test]
    fn a_page_is_told_only_how_many_files_wait_unless_the_vault_is_known_to_be_unlocked() {
        // The in-memory fallback holds a share with its name (no inbox could take it).
        let waiting = ReceivedFiles::default();
        waiting
            .add_share(vec![
                ReceivedSource::Path("/FAKE/Diagnosis of FAKE Person.pdf".into()),
                ReceivedSource::Path("/FAKE/second.pdf".into()),
            ])
            .unwrap();
        let listed = waiting.list();
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|file| !file.name.is_empty()));
        // Unlocked: the names are the patient's to see.
        let unlocked = without_names_unless_unlocked(listed.clone(), Some(true));
        assert_eq!(unlocked, listed);
        // Locked, or busy (not known): the same files, so the count is right, with no name.
        for state in [Some(false), None] {
            let hidden = without_names_unless_unlocked(listed.clone(), state);
            assert_eq!(hidden.len(), 2, "{state:?}");
            assert!(hidden.iter().all(|file| file.name.is_empty()), "{state:?}");
            let serialized = serde_json::to_string(&hidden).unwrap();
            assert!(
                !serialized.contains("FAKE") && !serialized.contains(".pdf"),
                "no part of a name is sent: {serialized}"
            );
            // Everything else a count needs is kept.
            assert_eq!(
                hidden.iter().map(|file| file.id).collect::<Vec<_>>(),
                listed.iter().map(|file| file.id).collect::<Vec<_>>()
            );
        }
    }

    const ANDROID: OpenedPlatform<'static> = OpenedPlatform::Android {
        own_authority: "ca.carlos.mycarlos.fileprovider",
    };

    #[test]
    fn accepts_another_apps_content_uri_on_android() {
        let shared = url("content://com.google.android.gm.sapi/attachment/lab%20results.pdf");
        assert_eq!(
            accept_opened_url(&shared, ANDROID),
            Some(ReceivedSource::ContentUri(shared))
        );
    }

    #[test]
    fn drops_our_own_provider_file_urls_and_text_on_android() {
        for text in [
            "content://ca.carlos.mycarlos.fileprovider/vault/secret.pdf",
            "content://CA.CARLOS.MYCARLOS.FILEPROVIDER/x.pdf",
            "file:///data/data/ca.carlos.mycarlos/files/vault-home/vault-v1/header.json",
            "data:text/plain,hello",
            "https://example.org/report.pdf",
        ] {
            assert_eq!(accept_opened_url(&url(text), ANDROID), None, "{text}");
        }
    }

    #[test]
    fn accepts_file_urls_only_on_apple() {
        // Built from a real path, so the test also runs on the Windows CI runner.
        let path = std::env::temp_dir().join("FAKE lab.pdf");
        assert_eq!(
            accept_opened_url(&Url::from_file_path(&path).unwrap(), OpenedPlatform::Apple),
            Some(ReceivedSource::Path(path))
        );
        for text in [
            "content://com.example/x.pdf",
            "data:text/plain,hello",
            "https://example.org/x.pdf",
        ] {
            assert_eq!(
                accept_opened_url(&url(text), OpenedPlatform::Apple),
                None,
                "{text}"
            );
        }
    }

    #[test]
    fn refuses_windows_device_paths_and_keeps_drive_and_unc_paths() {
        for refused in [
            "\\\\.\\pipe\\FAKE.pdf",
            "\\\\.\\COM1",
            "\\\\.\\PhysicalDrive0",
            "\\\\?\\GLOBALROOT\\Device\\FAKE\\a.pdf",
            "\\\\?\\Volume{FAKE}\\a.pdf",
            "\\\\?\\C:",
        ] {
            assert!(is_device_path(std::path::Path::new(refused)), "{refused}");
        }
        for kept in [
            "C:\\Users\\FAKE\\a.pdf",
            "\\\\server\\share\\a.pdf",
            "\\\\?\\C:\\Users\\FAKE\\a.pdf",
            "\\\\?\\UNC\\server\\share\\a.pdf",
            "/tmp/FAKE.pdf",
        ] {
            assert!(!is_device_path(std::path::Path::new(kept)), "{kept}");
        }
    }

    #[test]
    fn files_shared_from_another_app_need_no_question_and_paths_always_do() {
        let files = ReceivedFiles::default();
        let uri = url("content://com.example.provider/doc/FAKE.pdf");
        files
            .add_share(vec![
                ReceivedSource::Path(PathBuf::from("/tmp/FAKE a.pdf")),
                ReceivedSource::ContentUri(uri),
            ])
            .unwrap();
        let listed = files.list();
        let free = files.ids_needing_no_question();
        assert_eq!(free.len(), 1);
        assert!(listed
            .iter()
            .any(|file| file.id == free[0] && !file.needs_confirm));
    }

    #[test]
    fn keeps_absolute_command_line_paths_after_the_program() {
        let absolute = std::env::temp_dir().join("FAKE lab.pdf");
        let args = vec![
            OsString::from("/opt/mycarlos/mycarlos"),
            OsString::from("--some-option"),
            OsString::from("relative.pdf"),
            absolute.clone().into_os_string(),
        ];
        assert_eq!(
            accept_command_line(args),
            (2, vec![ReceivedSource::Path(absolute)])
        );
        assert_eq!(
            accept_command_line(vec![OsString::from("/opt/mycarlos/mycarlos")]),
            (0, Vec::new())
        );
    }

    /// What Explorer starts myCarlos with (#23): "Open with" runs the ProgID's command
    /// `"<exe>" "%1"`, one file per start; "Send to" starts the shortcut's program with every
    /// selected file. Each path is one argument, spaces and non-ASCII included. Windows's own idea
    /// of an absolute path decides: a drive-relative `C:FAKE.pdf` and a rooted `\FAKE.pdf` depend
    /// on the app's working directory and current drive, which the patient did not choose.
    #[cfg(windows)]
    #[test]
    fn keeps_the_paths_explorer_passes_and_drops_the_rest_on_windows() {
        let exe = OsString::from(
            r"C:\Users\FAKE\AppData\Local\myCarlos Evaluation\mycarlos-tauri-poc.exe",
        );
        let open_with = r"C:\Users\FAKE\Downloads\FAKE José 结果 (1).pdf";
        assert_eq!(
            accept_command_line([exe.clone(), OsString::from(open_with)]),
            (1, vec![ReceivedSource::Path(PathBuf::from(open_with))])
        );
        let send_to = [
            r"C:\Users\FAKE\Documents\FAKE first.pdf",
            r"\\fake-server\share\FAKE second.pdf",
            r"\\?\C:\Users\FAKE\Documents\FAKE third.pdf",
            r"\\?\UNC\fake-server\share\FAKE fourth.pdf",
        ];
        let (offered, kept) =
            accept_command_line(std::iter::once(exe.clone()).chain(send_to.map(OsString::from)));
        assert_eq!(offered, 4);
        assert_eq!(
            kept,
            send_to.map(|path| ReceivedSource::Path(PathBuf::from(path)))
        );
        for dropped in [
            r"C:FAKE.pdf",
            r"\FAKE.pdf",
            r"FAKE.pdf",
            r"..\FAKE.pdf",
            r"\\.\pipe\FAKE.pdf",
            r"\\?\GLOBALROOT\Device\FAKE\a.pdf",
        ] {
            assert_eq!(
                accept_command_line([exe.clone(), OsString::from(dropped)]),
                (1, Vec::new()),
                "{dropped}"
            );
        }
    }

    #[test]
    fn startup_and_early_forwarded_argv_share_filtering_and_arrival_order() {
        let first = std::env::temp_dir().join("FAKE José 结果.pdf");
        let later = std::env::temp_dir().join("FAKE later file.pdf");
        let files = std::sync::Arc::new(ReceivedFiles::default());
        files.receive_command_line([OsString::from("myCarlos"), first.into_os_string()]);
        let callback_queue = std::sync::Arc::clone(&files);
        callback_queue.receive_command_line([
            OsString::from("myCarlos"),
            OsString::from(format!("--hint=|{}", later.display())),
            OsString::from("relative.pdf"),
            later.into_os_string(),
        ]);
        files.set_sealer(scripted(None));
        assert_eq!(
            files
                .list()
                .iter()
                .map(|file| file.name.as_str())
                .collect::<Vec<_>>(),
            ["FAKE José 结果.pdf", "FAKE later file.pdf"]
        );
        assert_eq!(
            files.take_notice(),
            ReceiveNotice {
                dropped: 1,
                refused_shares: 0,
                ..Default::default()
            }
        );
    }

    #[test]
    fn forwarded_argv_respects_inflight_quota_and_restores_failed_startup_files_first() {
        let files = ReceivedFiles::default();
        let paths = (0..MAX_IMPORT_FILES - 1).map(|i| {
            std::env::temp_dir()
                .join(format!("FAKE initial {i}.pdf"))
                .into_os_string()
        });
        files.receive_command_line(std::iter::once(OsString::from("myCarlos")).chain(paths));
        files.set_sealer(scripted(None));
        let initial = files.list();
        let taken = files
            .take(&initial.iter().map(|file| file.id).collect::<Vec<_>>())
            .unwrap();
        let later = std::env::temp_dir().join("FAKE later.pdf").into_os_string();
        files.receive_command_line([OsString::from("myCarlos"), later.clone(), later.clone()]);
        assert!(
            files.list().is_empty(),
            "over-limit handoff is refused whole"
        );
        assert_eq!(
            files.take_notice(),
            ReceiveNotice {
                dropped: 0,
                refused_shares: 1,
                ..Default::default()
            }
        );
        files.receive_command_line([OsString::from("myCarlos"), later]);
        files.restore(taken);
        assert_eq!(&files.list()[..initial.len()], initial);
        assert_eq!(files.list().last().unwrap().name, "FAKE later.pdf");
        assert_eq!(files.list().len(), MAX_IMPORT_FILES);
    }

    #[test]
    fn names_a_received_file_from_its_path_or_uri() {
        assert_eq!(
            received_name(&ReceivedSource::Path(PathBuf::from("/tmp/FAKE lab.PDF"))),
            "FAKE lab.PDF"
        );
        assert_eq!(
            received_name(&ReceivedSource::ContentUri(url(
                "content://com.example/docs/FAKE%20blood%20tests.pdf"
            ))),
            "FAKE blood tests.pdf"
        );
        // An opaque provider id, or no PDF extension, falls back to a generic name.
        assert_eq!(
            received_name(&ReceivedSource::ContentUri(url(
                "content://com.example/document/msf%3A31"
            ))),
            "Shared document.pdf"
        );
        assert_eq!(
            received_name(&ReceivedSource::Path(PathBuf::from("/tmp/notes.txt"))),
            "Shared document.pdf"
        );
        // Cleaned as the vault cleans a record's name: no bidi override, no reserved character.
        assert_eq!(
            received_name(&ReceivedSource::ContentUri(url(
                "content://com.example/docs/FAKE%E2%80%AEfdp.txt%3F.pdf"
            ))),
            "FAKEfdp.txt_.pdf"
        );
    }

    fn sniff(bytes: Vec<u8>) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        classify(Box::new(Cursor::new(bytes)))?
            .1
            .read_to_end(&mut out)?;
        Ok(out)
    }

    #[test]
    fn passes_a_pdf_through_unchanged() {
        let mut pdf = b"%PDF-1.7\n".to_vec();
        pdf.extend(std::iter::repeat_n(b'x', 5000));
        assert_eq!(sniff(pdf.clone()).unwrap(), pdf);
    }

    #[test]
    fn accepts_a_header_that_starts_late_in_the_window() {
        let mut pdf = vec![b' '; PDF_HEADER_WINDOW - 5];
        pdf.extend_from_slice(b"%PDF-1.4 rest");
        assert_eq!(sniff(pdf.clone()).unwrap(), pdf);
    }

    #[test]
    fn refuses_a_file_without_a_pdf_header_in_the_window() {
        let mut late = vec![b' '; PDF_HEADER_WINDOW - 4];
        late.extend_from_slice(b"%PDF-1.4");
        for bytes in [b"plain text, not a PDF".to_vec(), Vec::new(), late] {
            let error = sniff(bytes).unwrap_err();
            assert!(is_not_pdf(&error));
        }
    }

    fn sources(count: usize) -> Vec<ReceivedSource> {
        (0..count)
            .map(|i| ReceivedSource::Path(PathBuf::from(format!("/tmp/FAKE {i}.pdf"))))
            .collect()
    }

    #[test]
    fn refuses_a_share_over_the_limit_as_a_whole() {
        let files = ReceivedFiles::default();
        assert_eq!(
            files.add_share(sources(MAX_IMPORT_FILES + 1)),
            Err(ShareRefused::TooMany)
        );
        assert_eq!(files.len(), 0);
        files.add_share(sources(MAX_IMPORT_FILES - 1)).unwrap();
        assert_eq!(files.add_share(sources(2)), Err(ShareRefused::TooMany));
        assert_eq!(files.len(), MAX_IMPORT_FILES - 1);
        assert_eq!(
            files.add_share(Vec::new()),
            Err(ShareRefused::NothingUsable)
        );
    }

    #[test]
    fn takes_exactly_the_confirmed_files_or_none() {
        let files = ReceivedFiles::default();
        let ids = files.add_share(sources(3)).unwrap();
        assert_eq!(
            files
                .list()
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["FAKE 0.pdf", "FAKE 1.pdf", "FAKE 2.pdf"]
        );
        assert!(files.take(&[ids[0], Uuid::new_v4()]).is_none());
        assert!(files.take(&[ids[0], ids[0]]).is_none());
        assert_eq!(files.len(), 3);
        let taken = files.take(&[ids[2], ids[0]]).unwrap();
        assert_eq!(
            taken
                .iter()
                .map(|(_, f)| f.name.as_str())
                .collect::<Vec<_>>(),
            ["FAKE 0.pdf", "FAKE 2.pdf"]
        );
        assert!(files.take(&[ids[0]]).is_none(), "an id is used once");
        files.forget(&[ids[1], Uuid::new_v4()]);
        assert_eq!(files.len(), 0);
    }

    #[test]
    fn a_failed_import_puts_its_files_back_first() {
        let files = ReceivedFiles::default();
        let first = files.add_share(sources(2)).unwrap();
        let taken = files.take(&first).unwrap();
        let later = files
            .add_share(vec![ReceivedSource::Path(PathBuf::from(
                "/tmp/FAKE later.pdf",
            ))])
            .unwrap();
        files.restore(taken);
        assert_eq!(
            files.list().iter().map(|s| s.id).collect::<Vec<_>>(),
            [first[0], first[1], later[0]]
        );
    }

    #[test]
    fn files_an_import_has_taken_still_count_against_the_limit() {
        let files = ReceivedFiles::default();
        let first = files.add_share(sources(60)).unwrap();
        let taken = files.take(&first[..50]).unwrap();
        // 10 waiting and 50 taken: a share of 41 would make 101 once they come back.
        assert_eq!(files.add_share(sources(41)), Err(ShareRefused::TooMany));
        files.add_share(sources(40)).unwrap();
        files.restore(taken);
        assert_eq!(files.len(), MAX_IMPORT_FILES);
        // Taken and added: they no longer count.
        let all: Vec<Uuid> = files.list().iter().map(|s| s.id).collect();
        let taken = files.take(&all[..30]).unwrap();
        files.finish(&taken);
        files.add_share(sources(30)).unwrap();
        assert_eq!(files.len(), MAX_IMPORT_FILES);
    }

    #[test]
    fn counts_what_was_dropped_or_refused_until_the_page_asks() {
        let files = ReceivedFiles::default();
        files.receive(0, Vec::new());
        assert_eq!(files.take_notice(), ReceiveNotice::default());
        // A share of text alone, then one of two items with one file in it.
        files.receive(1, Vec::new());
        files.receive(2, sources(1));
        files.receive(MAX_IMPORT_FILES, sources(MAX_IMPORT_FILES));
        let sealer = scripted(None);
        files.set_sealer(sealer.clone());
        assert_eq!(*sealer.seen.lock().unwrap(), vec![1]);
        assert_eq!(
            files.take_notice(),
            ReceiveNotice {
                dropped: 2,
                refused_shares: 1,
                ..Default::default()
            }
        );
        assert_eq!(files.take_notice(), ReceiveNotice::default());
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn a_file_named_by_a_path_needs_a_confirmation_and_a_shared_one_does_not() {
        let files = ReceivedFiles::default();
        let path = std::env::temp_dir().join("FAKE opened.pdf");
        let shared = Url::parse("content://provider/FAKE%20shared.pdf").unwrap();
        files.add_share(vec![ReceivedSource::Path(path)]).unwrap();
        files
            .add_share(vec![ReceivedSource::ContentUri(shared)])
            .unwrap();
        let listed = files.list();
        assert_eq!(
            listed
                .iter()
                .map(|file| file.needs_confirm)
                .collect::<Vec<_>>(),
            [true, false]
        );
    }

    #[test]
    fn cancel_forgets_exactly_the_files_shown_and_stores_nothing() {
        let files = ReceivedFiles::default();
        let first = std::env::temp_dir().join("FAKE first.pdf");
        let second = std::env::temp_dir().join("FAKE second.pdf");
        let shown = files.add_share(vec![ReceivedSource::Path(first)]).unwrap();
        // One that arrived while the question was open is not part of it.
        let later = files.add_share(vec![ReceivedSource::Path(second)]).unwrap();
        assert_eq!(files.forget(&shown), 1);
        assert_eq!(
            files.list().iter().map(|file| file.id).collect::<Vec<_>>(),
            later
        );
        // A repeat, or ids that are unknown, forget nothing more.
        assert_eq!(files.forget(&shown), 0);
        assert_eq!(files.forget(&[Uuid::new_v4()]), 0);
        // Files an import has taken are not waiting, so cancelling cannot reach them.
        let taken = files.take(&later).unwrap();
        assert_eq!(files.forget(&later), 0);
        files.finish(&taken);
    }

    #[test]
    fn only_the_confirmed_files_can_be_taken_for_an_import() {
        let files = ReceivedFiles::default();
        let shown = files
            .add_share(vec![ReceivedSource::Path(
                std::env::temp_dir().join("FAKE a.pdf"),
            )])
            .unwrap();
        let unshown = files
            .add_share(vec![ReceivedSource::Path(
                std::env::temp_dir().join("FAKE b.pdf"),
            )])
            .unwrap();
        let taken = files.take(&shown).unwrap();
        assert_eq!(taken.len(), 1);
        // The one that arrived after the question stays waiting for its own.
        assert_eq!(
            files.list().iter().map(|file| file.id).collect::<Vec<_>>(),
            unshown
        );
        // An id that is not waiting takes nothing at all.
        assert!(files.take(&[Uuid::new_v4()]).is_none());
    }

    /// A sealer that answers by script and records what it was given.
    struct Scripted {
        answer: Mutex<Option<SealTally>>,
        seen: Mutex<Vec<usize>>,
    }
    impl Sealer for Scripted {
        fn seal(&self, sources: &[ReceivedSource]) -> Option<SealTally> {
            self.seen.lock().unwrap().push(sources.len());
            *self.answer.lock().unwrap()
        }
    }
    fn scripted(answer: Option<SealTally>) -> Arc<Scripted> {
        Arc::new(Scripted {
            answer: Mutex::new(answer),
            seen: Mutex::new(Vec::new()),
        })
    }

    #[test]
    fn a_share_the_sealer_keeps_is_not_held_in_memory_and_is_counted_for_the_notice() {
        let files = ReceivedFiles::default();
        let sealer = scripted(Some(SealTally {
            kept: 2,
            not_pdf: 1,
            not_kept: 3,
        }));
        files.set_sealer(sealer.clone());
        files.receive(7, sources(6));
        assert_eq!(*sealer.seen.lock().unwrap(), vec![6]);
        assert_eq!(files.len(), 0, "nothing is waiting in memory");
        assert_eq!(
            files.take_notice(),
            ReceiveNotice {
                // One item was not a file (7 offered, 6 accepted), and one accepted file was not a PDF.
                dropped: 2,
                refused_shares: 0,
                sealed: 2,
                not_kept: 3,
                ..ReceiveNotice::default()
            }
        );
    }

    #[test]
    fn a_sealer_that_does_not_seal_leaves_the_share_to_be_held_as_before() {
        let files = ReceivedFiles::default();
        let sealer = scripted(None);
        files.set_sealer(sealer.clone());
        files.receive(2, sources(2));
        assert_eq!(*sealer.seen.lock().unwrap(), vec![2], "it was asked");
        assert_eq!(files.len(), 2, "and the files are waiting in memory");
        assert_eq!(files.take_notice(), ReceiveNotice::default());
    }

    #[test]
    fn a_share_over_the_limit_is_refused_whole_and_never_offered_to_the_sealer() {
        let files = ReceivedFiles::default();
        let sealer = scripted(Some(SealTally::default()));
        files.set_sealer(sealer.clone());
        files.receive(MAX_IMPORT_FILES + 1, sources(MAX_IMPORT_FILES + 1));
        assert!(sealer.seen.lock().unwrap().is_empty());
        assert_eq!(files.len(), 0);
        assert_eq!(files.take_notice().refused_shares, 1);
    }

    #[test]
    fn nothing_is_asked_of_the_sealer_when_nothing_usable_was_shared() {
        let files = ReceivedFiles::default();
        let sealer = scripted(Some(SealTally::default()));
        files.set_sealer(sealer.clone());
        files.receive(3, Vec::new());
        assert!(sealer.seen.lock().unwrap().is_empty());
        assert_eq!(files.take_notice().dropped, 3);
    }
}

#[cfg(test)]
mod not_pdf_tests {
    use super::*;

    #[test]
    fn a_file_that_is_not_a_pdf_says_so_and_is_told_apart_from_any_other_failure() {
        assert_eq!(NotPdf.to_string(), "the file is not a PDF");
        let marked = io::Error::new(io::ErrorKind::InvalidData, NotPdf);
        assert!(is_not_pdf(&marked));
        assert!(marked.to_string().contains("not a PDF"));
        // Any other failure, with or without a source, is not that answer.
        assert!(!is_not_pdf(&io::Error::other("FAKE read failed")));
        assert!(!is_not_pdf(&io::Error::from(io::ErrorKind::UnexpectedEof)));
    }
}
