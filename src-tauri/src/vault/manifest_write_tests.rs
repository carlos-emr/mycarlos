//! The small pieces under every manifest write: the padded size class, which of the two slots a
//! generation goes to, and the atomic replacement of a file. Synthetic bytes only.

use super::*;

#[test]
fn a_manifest_is_padded_to_the_next_power_of_two_and_never_below_the_smallest_class() {
    for (length, class) in [
        (0, MANIFEST_SIZE_CLASS_MIN),
        (1, MANIFEST_SIZE_CLASS_MIN),
        (MANIFEST_SIZE_CLASS_MIN - 1, MANIFEST_SIZE_CLASS_MIN),
        // Exactly a class is that class: nothing is padded to the next one.
        (MANIFEST_SIZE_CLASS_MIN, MANIFEST_SIZE_CLASS_MIN),
        (MANIFEST_SIZE_CLASS_MIN + 1, 2 * MANIFEST_SIZE_CLASS_MIN),
        (2 * MANIFEST_SIZE_CLASS_MIN, 2 * MANIFEST_SIZE_CLASS_MIN),
        (2 * MANIFEST_SIZE_CLASS_MIN + 1, 4 * MANIFEST_SIZE_CLASS_MIN),
    ] {
        assert_eq!(manifest_size_class(length), class, "length {length}");
    }
    // A length with no power of two above it does not wrap to a small class.
    assert_eq!(manifest_size_class(usize::MAX), usize::MAX);
    assert_eq!(manifest_size_class(usize::MAX / 2 + 2), usize::MAX);
}

#[test]
fn consecutive_generations_go_to_the_two_slots_in_turn() {
    let root = Path::new("FAKE-root");
    let slot = |generation: u64| manifest_path(root, generation);
    assert_eq!(slot(0), root.join("manifest-0.bin"));
    assert_eq!(slot(1), root.join("manifest-1.bin"));
    assert_eq!(slot(2), slot(0));
    // The last generation a vault can reach still has a slot, and it is not its predecessor's.
    assert_eq!(slot(u64::MAX), root.join("manifest-1.bin"));
    assert_ne!(slot(u64::MAX), slot(u64::MAX - 1));
}

/// The names in `directory`, sorted.
fn names_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn an_atomic_write_replaces_the_whole_file_and_leaves_nothing_beside_it() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("state.bin");
    atomic_bytes(&path, b"FAKE first contents, the longer of the two").unwrap();
    // A shorter replacement keeps no tail of what was there.
    atomic_bytes(&path, b"FAKE second").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"FAKE second");
    atomic_bytes(&path, b"").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"");
    assert_eq!(names_in(temp.path()), ["state.bin"]);
}

#[cfg(unix)]
#[test]
fn an_atomic_write_is_readable_by_its_owner_only_also_over_a_file_that_was_not() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("state.bin");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    atomic_bytes(&path, b"FAKE").unwrap();
    assert_eq!(mode(&path), 0o600);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    atomic_bytes(&path, b"FAKE again").unwrap();
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn an_atomic_write_that_cannot_be_made_fails_and_keeps_what_was_there() {
    let temp = tempfile::tempdir().unwrap();
    // No such folder: nothing is created on the way to failing.
    let missing = temp.path().join("absent").join("state.bin");
    assert!(atomic_bytes(&missing, b"FAKE").is_err());
    assert!(names_in(temp.path()).is_empty());

    // The target is a folder: it is refused, and the folder and what it holds stay.
    let folder = temp.path().join("taken");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("kept.bin"), b"FAKE kept").unwrap();
    assert!(atomic_bytes(&folder, b"FAKE").is_err());
    assert_eq!(fs::read(folder.join("kept.bin")).unwrap(), b"FAKE kept");
    assert_eq!(names_in(temp.path()), ["taken"]);
}
