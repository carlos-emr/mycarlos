//! A generation shared by native PDF opens, cancellation and vault locks.
//! It is sent to Swift too, so a cancelled open cannot reappear from its UI queue.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The largest PDF the iPhone reader shows: **10 MiB, deliberately conservative.** The PDF is held
/// decrypted, then as base64 (about 4/3 the size), then again in the plugin's JSON and in Swift,
/// where the app cannot wipe it (THREAT_MODEL, "Draft iPhone PDF preview boundary"). Android
/// reads up to 20 MiB through a sealed memory file instead. Until a real iPhone has read a large PDF
/// repeatedly and the peak is measured (TESTING.md, iPhone checks), the cap stays at half of
/// Android's; raise it only with that measurement. `PdfPlugin.swift` checks the same number.
pub(crate) const MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Gate(AtomicU64);

impl Gate {
    pub(crate) fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn current(&self, generation: u64) -> bool {
        self.0.load(Ordering::SeqCst) == generation
    }
}

/// A dismissed or replaced reader cannot postpone either inactivity deadline.
pub(crate) struct ActivityGate {
    generation: u64,
    open: AtomicBool,
}

impl ActivityGate {
    pub(crate) fn new(generation: u64) -> Self {
        Self {
            generation,
            open: AtomicBool::new(true),
        }
    }

    pub(crate) fn accepts(&self, gate: &Gate, event: &str) -> bool {
        if event == "closed" {
            self.open.store(false, Ordering::SeqCst);
        }
        event == "activity" && self.open.load(Ordering::SeqCst) && gate.current(self.generation)
    }
}

#[cfg(target_os = "ios")]
pub(crate) static GATE: Gate = Gate(AtomicU64::new(0));

/// The PDF is decrypted only into a bounded buffer; the renderer receives no bytes.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn prepare(
    store: &crate::vault::VaultStore,
    record_id: uuid::Uuid,
) -> Result<(zeroize::Zeroizing<Vec<u8>>, String), crate::vault::VaultError> {
    use crate::vault::VaultError;
    let snapshot = store.snapshot()?;
    let record = snapshot
        .records
        .iter()
        .find(|record| record.id == record_id && record.hidden.is_none())
        .ok_or(VaultError::NotFound)?;
    if record.plaintext_size > MAX_BYTES as u64 {
        return Err(VaultError::PdfMobileTooLarge);
    }
    let mut buffer = crate::LimitedBuffer::new(MAX_BYTES);
    // One allocation of the right size: a growing buffer would leave unwiped copies behind (the
    // same hardening as Android's `prepare`, #361).
    buffer.bytes.reserve_exact(record.plaintext_size as usize);
    // The display copy, the same bytes every other viewer in the app reads (`read_for_view`), not
    // the signed original (`export`, which Android's reader and Save a copy use): reading is for
    // looking, the WebKit view checks no signature, and the original stays byte for byte in the
    // vault for saving and for the signature check.
    let displayed = store.read_for_view(record_id, &mut buffer);
    if buffer.over {
        return Err(VaultError::PdfMobileTooLarge);
    }
    displayed?;
    // Merely a type guard: the isolated WebKit view must validate the PDF itself.
    if !buffer.bytes.starts_with(b"%PDF-") {
        return Err(VaultError::NotPdf);
    }
    Ok((buffer.bytes, record.display_name.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{ImportSource, VaultError, VaultStore};
    use std::io::Cursor;

    fn stored(bytes: Vec<u8>) -> (tempfile::TempDir, VaultStore, uuid::Uuid) {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Patient", 1)
            .unwrap();
        let person = store.snapshot().unwrap().profiles[0].id;
        let imported = store
            .import(
                person,
                vec![],
                vec![ImportSource {
                    display_name: "FAKE Letter.pdf".to_owned(),
                    reader: Box::new(Cursor::new(bytes)),
                }],
                2,
            )
            .unwrap();
        (temp, store, imported.imported[0])
    }

    #[test]
    fn cancellation_and_a_new_document_invalidate_queued_opens() {
        let gate = Gate::default();
        let old = gate.next();
        assert!(gate.current(old));
        let cancel = gate.next();
        assert!(!gate.current(old));
        let new = gate.next();
        assert!(new > cancel && cancel > old);
        assert!(gate.current(new));
        assert!(!gate.current(cancel));
    }

    #[test]
    fn genuine_activity_stops_on_close_or_request_replacement() {
        let gate = Gate::default();
        let activity = ActivityGate::new(gate.next());
        assert!(activity.accepts(&gate, "activity"));
        assert!(!activity.accepts(&gate, "unknown"));
        assert!(!activity.accepts(&gate, "closed"));
        assert!(!activity.accepts(&gate, "activity"));
        let next = ActivityGate::new(gate.next());
        assert!(next.accepts(&gate, "activity"));
        gate.next();
        assert!(!next.accepts(&gate, "activity"));
    }

    #[test]
    fn prepares_exact_bytes_and_refuses_hidden_and_locked_documents() {
        let bytes = include_bytes!("../../dev-data/FAKE_Avery_Patient_Bloodwork.pdf");
        let (_temp, store, id) = stored(bytes.to_vec());
        let (shown, title) = prepare(&store, id).unwrap();
        assert_eq!(&*shown, bytes);
        assert_eq!(title, "FAKE Letter.pdf");
        store.hide_record(id, 3).unwrap();
        assert!(matches!(prepare(&store, id), Err(VaultError::NotFound)));
        store.lock();
        assert!(matches!(prepare(&store, id), Err(VaultError::Locked)));
    }

    #[test]
    fn refuses_a_pdf_over_the_mobile_memory_budget_before_export() {
        let mut bytes = vec![b' '; MAX_BYTES + 1];
        bytes[..5].copy_from_slice(b"%PDF-");
        let (_temp, store, id) = stored(bytes);
        assert!(matches!(
            prepare(&store, id),
            Err(VaultError::PdfMobileTooLarge)
        ));
    }

    #[test]
    fn the_cap_is_conservative_until_the_memory_is_measured_on_a_device() {
        // Half of Android's 20 MiB, and the same number the Swift plugin checks.
        assert_eq!(MAX_BYTES, 10 * 1024 * 1024);
        // Android's cap is 20 MiB; `android_pdf` is not compiled on every platform, so compare to the number.
        const { assert!(MAX_BYTES < 20 * 1024 * 1024) };
        let swift = include_str!("../ios-pdf/ios/Sources/PdfPlugin.swift");
        assert!(
            swift.contains("private let maxPdfBytes = 10 * 1024 * 1024"),
            "PdfPlugin.swift must check the same cap as ios_pdf::MAX_BYTES"
        );
    }

    #[test]
    fn a_pdf_just_under_the_cap_is_prepared_whole() {
        let mut bytes = vec![b' '; MAX_BYTES];
        bytes[..5].copy_from_slice(b"%PDF-");
        let (_temp, store, id) = stored(bytes.clone());
        let (shown, _title) = prepare(&store, id).unwrap();
        assert_eq!(shown.len(), MAX_BYTES);
        assert_eq!(&shown[..], &bytes[..]);
    }

    /// A vault of two FAKE people; the first holds one FAKE PDF filed in `folders` (named, created
    /// under that person, the second one inside the first). Returns the people, the folders and
    /// the document, so a test can hide whichever it needs.
    struct Reach {
        _temp: tempfile::TempDir,
        store: VaultStore,
        first: uuid::Uuid,
        folders: Vec<uuid::Uuid>,
        document: uuid::Uuid,
    }

    fn reach(folder_count: usize, filed_in: &[usize]) -> Reach {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Patient", 1)
            .unwrap();
        let first = store.snapshot().unwrap().profiles[0].id;
        // A second visible person, so that hiding the first is allowed.
        store.create_profile("FAKE Other", 2).unwrap();
        let mut folders = Vec::new();
        for index in 0..folder_count {
            let parent = folders.last().copied();
            folders.push(
                store
                    .create_folder(
                        first,
                        parent,
                        &format!("FAKE Folder {index}"),
                        3 + index as u64,
                    )
                    .unwrap(),
            );
        }
        let bytes = include_bytes!("../../dev-data/FAKE_Avery_Patient_Bloodwork.pdf");
        let imported = store
            .import(
                first,
                filed_in.iter().map(|index| folders[*index]).collect(),
                vec![ImportSource {
                    display_name: "FAKE Letter.pdf".to_owned(),
                    reader: Box::new(Cursor::new(bytes.to_vec())),
                }],
                20,
            )
            .unwrap();
        Reach {
            _temp: temp,
            store,
            first,
            folders,
            document: imported.imported[0],
        }
    }

    #[test]
    fn refuses_the_pdf_of_a_hidden_person_and_shows_it_again_once_restored() {
        let vault = reach(0, &[]);
        assert!(prepare(&vault.store, vault.document).is_ok());
        vault.store.hide_profile(vault.first, 30).unwrap();
        assert!(matches!(
            prepare(&vault.store, vault.document),
            Err(VaultError::NotFound)
        ));
        vault.store.restore_profile(vault.first).unwrap();
        assert!(prepare(&vault.store, vault.document).is_ok());
    }

    #[test]
    fn refuses_the_pdf_filed_only_in_a_hidden_folder_and_shows_it_again_once_restored() {
        let vault = reach(1, &[0]);
        assert!(prepare(&vault.store, vault.document).is_ok());
        vault.store.hide_folder(vault.folders[0], 30).unwrap();
        assert!(matches!(
            prepare(&vault.store, vault.document),
            Err(VaultError::NotFound)
        ));
        vault.store.restore_folder(vault.folders[0]).unwrap();
        assert!(prepare(&vault.store, vault.document).is_ok());
    }

    #[test]
    fn refuses_the_pdf_in_a_folder_below_a_hidden_folder() {
        // Folder 1 is inside folder 0; hiding the parent hides every folder below it.
        let vault = reach(2, &[1]);
        vault.store.hide_folder(vault.folders[0], 30).unwrap();
        assert!(matches!(
            prepare(&vault.store, vault.document),
            Err(VaultError::NotFound)
        ));
    }

    #[test]
    fn a_pdf_filed_in_two_folders_stays_readable_while_one_of_them_is_visible() {
        // Ben's #574 rule: out of reach only when ALL its folders are hidden.
        let vault = reach(2, &[0, 1]);
        vault.store.hide_folder(vault.folders[1], 30).unwrap();
        assert!(prepare(&vault.store, vault.document).is_ok());
        vault.store.hide_folder(vault.folders[0], 31).unwrap();
        assert!(matches!(
            prepare(&vault.store, vault.document),
            Err(VaultError::NotFound)
        ));
    }

    #[test]
    fn the_prepared_buffer_is_one_allocation_of_the_documents_exact_size() {
        // Read the function's own source, as the vault's source-scan tests do: a buffer that grows
        // by doubling would leave unwiped copies of the PDF behind (Android's `prepare`, #361).
        let source = include_str!("ios_pdf.rs");
        let function = &source[source.find("pub(crate) fn prepare").unwrap()
            ..source.find("#[cfg(test)]\nmod tests").unwrap()];
        let reserve = function
            .find("buffer.bytes.reserve_exact(record.plaintext_size as usize)")
            .expect("prepare reserves the document's exact size");
        let read = function
            .find("store.read_for_view(")
            .expect("it reads the view copy");
        assert!(reserve < read, "the reservation comes before the read");
    }

    #[test]
    fn the_reader_shows_the_display_copy_never_the_signed_original() {
        // iPhone reads what every other viewer reads (`read_for_view`); `export` is the signed
        // original, kept byte for byte for Save a copy and for the signature check.
        let source = include_str!("ios_pdf.rs");
        let function = &source[source.find("pub(crate) fn prepare").unwrap()
            ..source.find("#[cfg(test)]\nmod tests").unwrap()];
        assert!(function.contains("store.read_for_view("));
        assert!(!function.contains("store.export("));
        assert!(!function.contains("read_for_suggestion("));
    }
}
