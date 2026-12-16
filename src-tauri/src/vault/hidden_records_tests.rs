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
