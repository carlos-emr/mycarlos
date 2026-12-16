//! A hidden document's bytes are read by no per-document command (#763). FAKE data only.
//!
//! Every command that reads one document (a view, a photo, a lock check, an unlock, page boxes,
//! its text, an identity hint, a saved copy) reads it through `read_record_in_session` or asks
//! `export_name` first. Both take the document from `Manifest::readable_record`, so a document
//! hidden on its own answers "not found" there, as an unknown one does, and answers again once it
//! is unhidden.

use super::*;
use std::io::Cursor;

const PASSWORD: &str = "river-azimuth-cobalt-sparrow-934";

/// An unlocked vault with one person and one FAKE document: its temporary folder (kept alive by
/// the caller), the store and the document.
fn vault_with_a_document() -> (tempfile::TempDir, VaultStore, Uuid) {
    let temp = tempfile::tempdir().unwrap();
    let store = VaultStore::new(temp.path().join("vault"));
    store.create(PASSWORD, "FAKE Jamie", 1).unwrap();
    let jamie = store.snapshot().unwrap().profiles[0].id;
    let record = store
        .import(
            jamie,
            vec![],
            vec![ImportSource {
                display_name: "FAKE Letter.pdf".to_owned(),
                reader: Box::new(Cursor::new(b"%PDF-1.7 FAKE-LETTER-BYTES".to_vec())),
            }],
            2,
        )
        .unwrap()
        .imported[0];
    (temp, store, record)
}

/// Every way a per-document command reads a document: its answer for each, in a fixed order.
fn reads(store: &VaultStore, record: Uuid) -> Vec<Result<Vec<u8>, VaultError>> {
    fn read(
        how: impl FnOnce(&mut Vec<u8>) -> Result<(), VaultError>,
    ) -> Result<Vec<u8>, VaultError> {
        let mut bytes = Vec::new();
        how(&mut bytes).map(|()| bytes)
    }
    vec![
        read(|bytes| store.read_for_view(record, bytes)),
        read(|bytes| store.export(record, bytes)),
        read(|bytes| store.read_for_suggestion(record, bytes)),
        store.export_name(record).map(String::into_bytes),
    ]
}

#[test]
fn a_hidden_document_is_not_found_by_any_read_and_is_read_again_once_unhidden() {
    let (_temp, store, record) = vault_with_a_document();
    let visible = reads(&store, record);
    assert!(visible.iter().all(Result::is_ok), "{visible:?}");

    store.hide_record(record, 3).unwrap();
    for answer in reads(&store, record) {
        assert!(matches!(answer, Err(VaultError::NotFound)), "{answer:?}");
    }

    store.unhide_record(record).unwrap();
    let again: Vec<_> = reads(&store, record)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    let visible: Vec<_> = visible.into_iter().map(Result::unwrap).collect();
    assert_eq!(again, visible);
}

/// `ask` while `record` is hidden must be "not found", as for an unknown document; then the
/// document is unhidden and `ask`'s answer is returned for the caller's own check.
fn answers_only_when_visible<T>(
    store: &VaultStore,
    record: Uuid,
    ask: impl Fn() -> Result<T, VaultError>,
) -> Result<T, VaultError> {
    store.hide_record(record, 10).unwrap();
    match ask() {
        Err(VaultError::NotFound) => {}
        Err(other) => panic!("a hidden document gave {other:?}, not NotFound"),
        Ok(_) => panic!("a hidden document answered"),
    }
    store.unhide_record(record).unwrap();
    ask()
}

#[test]
fn a_hidden_document_is_not_opened_for_playback() {
    let (_temp, store, record) = vault_with_a_document();
    // Unhidden, the document is found and opened; it is no video, so that is the answer.
    let unhidden = answers_only_when_visible(&store, record, || store.playback_open(record));
    assert!(
        !matches!(unhidden, Err(VaultError::NotFound)),
        "an unhidden document is found"
    );
}

#[test]
fn a_hidden_documents_kept_ai_answers_are_neither_listed_nor_read() {
    let (_temp, store, record) = vault_with_a_document();
    let content = b"{\"v\":1}";
    let saved = store
        .save_ai_result(
            record,
            ai_results::AiResultInput {
                tool: ai_results::AiTool::Summary,
                lang: "en".into(),
                term: None,
                model_name: "FAKE model".into(),
                model_sha256: "00".repeat(32),
            },
            content,
            3,
        )
        .unwrap();

    let listed = answers_only_when_visible(&store, record, || store.ai_results(record)).unwrap();
    assert_eq!(
        listed.iter().map(|answer| answer.id).collect::<Vec<_>>(),
        vec![saved.id]
    );
    let read = answers_only_when_visible(&store, record, || store.read_ai_result(record, saved.id))
        .unwrap();
    assert_eq!(read, content);
}

#[test]
fn a_hidden_document_gives_no_identifiers_to_check_against() {
    let (_temp, store, record) = vault_with_a_document();
    answers_only_when_visible(&store, record, || store.known_identifiers(record)).unwrap();
}

#[test]
fn whether_the_camera_made_a_hidden_document_is_not_said() {
    let (_temp, store, record) = vault_with_a_document();
    let made =
        answers_only_when_visible(&store, record, || store.added_with_camera(record)).unwrap();
    assert!(!made, "an imported document was not made with the camera");
}

#[test]
fn a_hidden_documents_checked_text_is_not_saved() {
    let (_temp, store, record) = vault_with_a_document();
    let elsewhere = tempfile::tempdir().unwrap();
    let destination = elsewhere.path().join("FAKE text.txt");
    answers_only_when_visible(&store, record, || {
        let saved = store.export_text_atomic(record, &destination, b"FAKE checked text");
        if saved.is_err() {
            assert!(!destination.exists(), "a refused save writes no file");
        }
        saved
    })
    .unwrap();
    assert_eq!(std::fs::read(&destination).unwrap(), b"FAKE checked text");
}

#[test]
fn a_saved_copy_of_a_hidden_document_is_refused_and_writes_nothing() {
    let (_temp, store, record) = vault_with_a_document();
    store.hide_record(record, 3).unwrap();
    // Outside the vault's home, where no export may land whatever the document.
    let elsewhere = tempfile::tempdir().unwrap();
    let destination = elsewhere.path().join("FAKE saved copy.pdf");

    assert!(matches!(
        store.export_atomic(record, &destination),
        Err(VaultError::NotFound)
    ));
    assert!(!destination.exists());
}
