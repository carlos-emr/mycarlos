//! The handover package manifest's limits, each at its edge: the most that is accepted and one
//! past it. FAKE data only.

use super::*;

/// The one-record fixture with `count` folders at the top level and the record in all of them.
fn in_folders(count: usize) -> PackageManifest {
    let mut manifest = fixture(&[1]).manifest;
    manifest.folders = (0..count)
        .map(|n| PackageFolder {
            id: Uuid::new_v4(),
            parent_id: None,
            name: format!("FAKE {n}"),
            created_at_ms: 0,
            hidden_at_ms: None,
        })
        .collect();
    manifest.records[0].folder_ids = manifest.folders.iter().map(|folder| folder.id).collect();
    manifest
}

#[test]
fn a_document_in_the_most_folders_allowed_is_accepted_and_in_one_more_is_refused() {
    assert!(in_folders(MAX_FOLDERS_PER_RECORD).validate().is_ok());
    assert_eq!(
        in_folders(MAX_FOLDERS_PER_RECORD + 1).validate(),
        Err(PackageError::Invalid)
    );
}

/// The one-record fixture with `count` AI answers on the record.
fn with_answers(count: usize) -> PackageManifest {
    let mut manifest = fixture(&[1]).manifest;
    manifest.records[0].ai_answers = (0..count)
        .map(|n| PackageAiAnswer {
            object: object(0),
            tool: "summary".to_owned(),
            lang: "en".to_owned(),
            term: None,
            model_name: "FAKE model".to_owned(),
            model_sha256: "00".repeat(32),
            created_at_ms: n as u64,
            superseded: false,
        })
        .collect();
    manifest
}

#[test]
fn a_document_with_the_most_ai_answers_allowed_is_accepted_and_with_one_more_is_refused() {
    assert!(with_answers(MAX_AI_ANSWERS_PER_RECORD).validate().is_ok());
    assert_eq!(
        with_answers(MAX_AI_ANSWERS_PER_RECORD + 1).validate(),
        Err(PackageError::Invalid)
    );
}

/// Puts one value in one field of the fixture's manifest.
type SetField = fn(&mut PackageManifest, String);

#[test]
fn every_label_and_code_is_bounded_in_characters_and_refuses_a_control_character() {
    let fields: [(&str, SetField); 7] = [
        ("source label", |m, v| m.records[0].source_label = v),
        ("media type", |m, v| m.records[0].media_type = v),
        ("answer tool", |m, v| m.records[0].ai_answers[0].tool = v),
        ("answer language", |m, v| {
            m.records[0].ai_answers[0].lang = v
        }),
        ("answer term", |m, v| {
            m.records[0].ai_answers[0].term = Some(v);
        }),
        ("answer model name", |m, v| {
            m.records[0].ai_answers[0].model_name = v;
        }),
        ("answer model hash", |m, v| {
            m.records[0].ai_answers[0].model_sha256 = v;
        }),
    ];
    let with = |set: SetField, value: String| {
        let mut manifest = fixture(&[1]).manifest;
        set(&mut manifest, value);
        manifest.validate()
    };
    for (what, set) in fields {
        assert_eq!(with(set, "x".repeat(MAX_FIELD_CHARS)), Ok(()), "{what}");
        // The bound counts characters, so the longest text is as long in any script.
        assert_eq!(
            with(set, "\u{e9}".repeat(MAX_FIELD_CHARS)),
            Ok(()),
            "{what}"
        );
        assert_eq!(
            with(set, "x".repeat(MAX_FIELD_CHARS + 1)),
            Err(PackageError::Invalid),
            "{what}"
        );
        assert_eq!(
            with(set, "a\u{7}b".to_owned()),
            Err(PackageError::Invalid),
            "{what}"
        );
        // A label may be empty: unlike a name, it need not say anything.
        assert_eq!(with(set, String::new()), Ok(()), "{what}");
    }
}

#[test]
fn every_name_is_accepted_at_its_longest_and_refused_longer_blank_or_with_a_control() {
    let names: [(&str, SetField); 5] = [
        ("document", |m, v| m.records[0].name = v),
        ("person", |m, v| m.profile.display_name = v),
        ("full name", |m, v| m.profile.full_name = Some(v)),
        ("previous name", |m, v| {
            m.profile.previous_full_names = vec![v]
        }),
        ("folder", |m, v| m.folders[0].name = v),
    ];
    let with = |set: SetField, value: String| {
        let mut manifest = fixture(&[1]).manifest;
        set(&mut manifest, value);
        manifest.validate()
    };
    for (what, set) in names {
        assert_eq!(
            with(set, "\u{e9}".repeat(MAX_RECORD_NAME_LEN)),
            Ok(()),
            "{what}"
        );
        for refused in [
            "x".repeat(MAX_RECORD_NAME_LEN + 1),
            String::new(),
            " \t ".to_owned(),
            "FAKE\u{0}name".to_owned(),
        ] {
            assert_eq!(with(set, refused), Err(PackageError::Invalid), "{what}");
        }
    }
}

#[test]
fn the_counts_and_sizes_at_their_limits_are_accepted() {
    let valid = |change: fn(&mut PackageManifest)| {
        let mut manifest = fixture(&[1]).manifest;
        change(&mut manifest);
        manifest.validate()
    };
    assert_eq!(
        valid(|m| m.profile.previous_full_names = vec!["FAKE n".into(); MAX_PREVIOUS_NAMES]),
        Ok(())
    );
    assert_eq!(
        valid(|m| m.history = Some(vec![serde_json::Value::Null; MAX_HISTORY_ENTRIES])),
        Ok(())
    );
    assert_eq!(
        valid(|m| m.records[0].display.size = MAX_OBJECT_BYTES),
        Ok(())
    );
    // A JSON string takes its characters and two quotes: this one is exactly the limit, and the
    // next is one byte past it.
    assert_eq!(
        valid(|m| {
            m.records[0].carried = Some(serde_json::json!("x".repeat(MAX_CARRIED_BYTES - 2)));
        }),
        Ok(())
    );
    assert_eq!(
        valid(|m| {
            m.records[0].carried = Some(serde_json::json!("x".repeat(MAX_CARRIED_BYTES - 1)));
        }),
        Err(PackageError::TooLarge)
    );
}

/// `count` documents, each with a second copy: two objects a document, in no folder.
fn two_objects_each(count: usize) -> PackageManifest {
    let mut manifest = fixture(&[1]).manifest;
    let template = record("FAKE Letter.pdf", None, object(0));
    manifest.records = (0..count)
        .map(|_| PackageRecord {
            id: Uuid::new_v4(),
            display: object(0),
            original_pdf: Some(object(0)),
            ..template.clone()
        })
        .collect();
    manifest
}

#[test]
fn the_objects_are_counted_across_documents_not_the_documents() {
    // Half as many documents as the limit on objects, so the documents alone are well inside
    // their own limit: only the count of objects can refuse.
    const _: () = assert!(MAX_PACKAGE_OBJECTS / 2 < MAX_PACKAGE_RECORDS);
    assert_eq!(two_objects_each(MAX_PACKAGE_OBJECTS / 2).validate(), Ok(()));
    assert_eq!(
        two_objects_each(MAX_PACKAGE_OBJECTS / 2 + 1).validate(),
        Err(PackageError::TooLarge)
    );
}

/// The tests above take each limit from the code, so they hold the shape of every edge (the limit
/// is accepted, one more is refused) whatever the number is. The numbers themselves are pinned
/// here, once: a package made on one device is checked on another, so a device with a lower limit
/// refuses what one with a higher limit wrote. Changing one is a change to the handover format,
/// and this test is where that has to be said.
#[test]
fn the_limits_are_the_numbers_the_handover_format_was_written_with() {
    assert_eq!(MAX_FOLDERS_PER_RECORD, 1_000);
    assert_eq!(MAX_AI_ANSWERS_PER_RECORD, 256);
    assert_eq!(MAX_FIELD_CHARS, 240);
    assert_eq!(MAX_RECORD_NAME_LEN, 240);
    assert_eq!(MAX_PREVIOUS_NAMES, 64);
    assert_eq!(MAX_HISTORY_ENTRIES, 2_000);
    assert_eq!(MAX_OBJECT_BYTES, 1 << 40);
    assert_eq!(MAX_CARRIED_BYTES, 256 * 1024);
    assert_eq!(MAX_PACKAGE_OBJECTS, 100_000);
    assert_eq!(MAX_PACKAGE_RECORDS, 100_000);
}
