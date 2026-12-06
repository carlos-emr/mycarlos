//! Where the app keeps its data: the one place that asks Tauri for the machine-local data folder
//! (`app_local_data_dir()`), so a test can move it.
//!
//! In a DEBUG build (`debug_assertions`, which is what the evaluation installers and `cargo test`
//! are) the environment variable `MYCARLOS_TEST_DATA_DIR` may name another folder, so the native
//! Windows playtests can run the installed app against a data home they made themselves instead of
//! the account's own. In a RELEASE build the variable is ignored, whatever it says.
//!
//! The override is refused (the app does not start, rather than silently using the real folder) unless
//! the folder is:
//!  - an absolute path (never relative to wherever the app started);
//!  - a real directory, not a link, that exists;
//!  - empty, or already marked as a test home by an earlier run (the `.mycarlos-test-home` file this
//!    module writes into an empty one), so it can never be a folder that holds anything else;
//!  - not the real data folder, not inside it and not a parent of it.
//!
//! Using it is logged once as "test data home in use" (no path, nothing about any record), and
//! `runtime_info` then says `testDataHome: true`, so a test can prove the override took effect
//! before it creates anything. The proof is the point: a build that ignores the variable would
//! otherwise leave a test acting on the real account.
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// The variable a debug build reads.
pub(crate) const OVERRIDE_VAR: &str = "MYCARLOS_TEST_DATA_DIR";
/// Written into an empty test home so a later run recognises it as ours and nothing else.
const MARKER: &str = ".mycarlos-test-home";

static OVERRIDE_IN_USE: AtomicBool = AtomicBool::new(false);

/// Whether this run is using a test data home (for `runtime_info`).
pub(crate) fn override_in_use() -> bool {
    OVERRIDE_IN_USE.load(Ordering::Relaxed)
}

/// Why a requested test data home was refused. The app does not start on any of these.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    NotAbsolute,
    NotADirectory,
    NotEmptyAndNotATestHome,
    InsideOrAroundTheRealFolder,
    Unreadable,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The reason, never the path.
        let reason = match self {
            Self::NotAbsolute => "it is not an absolute path",
            Self::NotADirectory => "it is not an existing directory (a link or a file is refused)",
            Self::NotEmptyAndNotATestHome => {
                "it is not empty and was not made by an earlier test run"
            }
            Self::InsideOrAroundTheRealFolder => {
                "it is the app's real data folder, or inside or around it"
            }
            Self::Unreadable => "it could not be read",
        };
        write!(f, "{OVERRIDE_VAR} refused: {reason}")
    }
}

impl std::error::Error for Refused {}

/// Decides the data folder. Pure over its inputs so it is unit-tested: `debug` is whether this is a
/// debug build, `requested` the variable's value, `real` the folder Tauri would use.
///
/// A release build, or no variable (or an empty one), gives `real`. Otherwise the request is
/// validated, and returned only if it passes.
pub(crate) fn resolve(
    debug: bool,
    requested: Option<OsString>,
    real: &Path,
) -> Result<PathBuf, Refused> {
    let Some(requested) = requested.filter(|value| debug && !value.is_empty()) else {
        return Ok(real.to_path_buf());
    };
    let requested = PathBuf::from(requested);
    if !requested.is_absolute() {
        return Err(Refused::NotAbsolute);
    }
    // A link is refused rather than followed.
    let metadata = fs::symlink_metadata(&requested).map_err(|_| Refused::NotADirectory)?;
    if !metadata.file_type().is_dir() {
        return Err(Refused::NotADirectory);
    }
    let canonical =
        without_verbatim(fs::canonicalize(&requested).map_err(|_| Refused::Unreadable)?);
    // The real folder may not exist yet on a fresh account: compare what can be compared.
    let real_canonical = fs::canonicalize(real).unwrap_or_else(|_| real.to_path_buf());
    if overlaps(&canonical, &real_canonical) {
        return Err(Refused::InsideOrAroundTheRealFolder);
    }
    claim(&canonical)?;
    Ok(canonical)
}

/// An empty folder becomes a test home (the marker is written); a marked one is ours already;
/// anything else is refused.
fn claim(directory: &Path) -> Result<(), Refused> {
    let marker = directory.join(MARKER);
    // Look at the marker without following a link: a link or a folder standing there is not ours.
    match fs::symlink_metadata(&marker) {
        Ok(metadata) if metadata.file_type().is_file() => return Ok(()),
        Ok(_) => return Err(Refused::NotEmptyAndNotATestHome),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(Refused::Unreadable),
    }
    let empty = fs::read_dir(directory)
        .map_err(|_| Refused::Unreadable)?
        .next()
        .is_none();
    if !empty {
        return Err(Refused::NotEmptyAndNotATestHome);
    }
    // `create_new`: fails if anything (a link made in the meantime) is already there.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&marker)
        .map_err(|_| Refused::Unreadable)?;
    io::Write::write_all(&mut file, b"made for a myCarlos test run\n")
        .map_err(|_| Refused::Unreadable)
}

/// A canonical path without Windows' `\\?\` verbatim prefix (`canonicalize` adds it): the app joins
/// names onto this folder and hands it to code that does not all accept the prefix. A `\\?\UNC\`
/// path is left alone.
fn without_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest.to_string()),
        _ => path,
    }
}

/// A path as comparable text: without Windows' `\\?\` verbatim prefix (`canonicalize` adds it, and
/// the real folder may not exist yet to be canonicalized the same way) and, on Windows, lower case.
fn comparable(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if cfg!(windows) {
        PathBuf::from(plain.to_lowercase())
    } else {
        PathBuf::from(plain.to_string())
    }
}

/// Whether `a` is `b`, inside `b`, or a parent of `b`.
fn overlaps(a: &Path, b: &Path) -> bool {
    let (a, b) = (comparable(a), comparable(b));
    a.starts_with(&b) || b.starts_with(&a)
}

/// Whether the variable may be read: a debug build, and not Cargo's release profile either, so a
/// release build with `debug_assertions` forced on (a RUSTFLAGS flip) still ignores it. The cfg is
/// set by build.rs from Cargo's `PROFILE`.
const fn debug_build() -> bool {
    cfg!(debug_assertions) && !cfg!(mycarlos_release_profile)
}

/// Where the reason for a refused test data home is written, in the temporary folder.
pub(crate) const REFUSAL_FILE: &str = "mycarlos-test-data-home-refused.txt";

/// Writes the fixed reason (see [`Refused`]: never a path) to `directory`/[`REFUSAL_FILE`], best
/// effort: a failure to write it must not hide the refusal itself.
pub(crate) fn write_refusal_note(directory: &Path, refused: &Refused) {
    let _ = fs::write(directory.join(REFUSAL_FILE), format!("{refused}\n"));
}

/// The machine-local data folder every part of the app uses: Tauri's, or in a debug build the
/// validated `MYCARLOS_TEST_DATA_DIR`. A refused override is an error, so the app does not start
/// against the wrong folder.
pub(crate) fn local_data_dir<R: tauri::Runtime>(
    app: &impl tauri::Manager<R>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let real = app.path().app_local_data_dir()?;
    let chosen = match resolve(debug_build(), std::env::var_os(OVERRIDE_VAR), &real) {
        Ok(chosen) => chosen,
        Err(refused) => {
            // A GUI build that fails in setup shows nothing, so the fixed reason (never a path) is
            // also written where a test can read it.
            write_refusal_note(&std::env::temp_dir(), &refused);
            return Err(Box::new(refused));
        }
    };
    if chosen != real && !OVERRIDE_IN_USE.swap(true, Ordering::Relaxed) {
        // Once, with no path.
        eprintln!("test data home in use");
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(path: &Path) -> Option<OsString> {
        Some(path.as_os_str().to_owned())
    }

    #[test]
    fn a_debug_build_uses_an_empty_absolute_folder_and_marks_it() {
        let real = tempfile::tempdir().unwrap();
        let test_home = tempfile::tempdir().unwrap();
        let chosen = resolve(true, os(test_home.path()), real.path()).unwrap();
        assert_eq!(
            fs::canonicalize(&chosen).unwrap(),
            fs::canonicalize(test_home.path()).unwrap()
        );
        assert!(test_home.path().join(MARKER).is_file());
        // A second run recognises its own home even though it is no longer empty.
        fs::create_dir(test_home.path().join("vault-home")).unwrap();
        assert_eq!(
            resolve(true, os(test_home.path()), real.path()).unwrap(),
            chosen
        );
    }

    #[test]
    fn a_release_build_ignores_the_variable() {
        let real = tempfile::tempdir().unwrap();
        let test_home = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve(false, os(test_home.path()), real.path()).unwrap(),
            real.path().to_path_buf()
        );
        // And touches nothing there.
        assert!(!test_home.path().join(MARKER).exists());
        // Even a relative or empty value is simply ignored in release.
        assert_eq!(
            resolve(false, Some("relative/dir".into()), real.path()).unwrap(),
            real.path().to_path_buf()
        );
    }

    #[test]
    fn no_variable_or_an_empty_one_is_the_real_folder() {
        let real = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve(true, None, real.path()).unwrap(),
            real.path().to_path_buf()
        );
        assert_eq!(
            resolve(true, Some(OsString::new()), real.path()).unwrap(),
            real.path().to_path_buf()
        );
    }

    #[test]
    fn a_relative_path_is_refused_in_a_debug_build() {
        let real = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve(true, Some("relative/dir".into()), real.path()),
            Err(Refused::NotAbsolute)
        );
    }

    #[test]
    fn a_missing_folder_a_file_and_a_link_are_refused() {
        let real = tempfile::tempdir().unwrap();
        let scratch = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve(true, os(&scratch.path().join("missing")), real.path()),
            Err(Refused::NotADirectory)
        );
        let file = scratch.path().join("a-file");
        fs::write(&file, b"x").unwrap();
        assert_eq!(
            resolve(true, os(&file), real.path()),
            Err(Refused::NotADirectory)
        );
        #[cfg(unix)]
        {
            let target = scratch.path().join("target");
            fs::create_dir(&target).unwrap();
            let link = scratch.path().join("link");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert_eq!(
                resolve(true, os(&link), real.path()),
                Err(Refused::NotADirectory)
            );
        }
    }

    #[test]
    fn a_folder_that_holds_something_else_is_refused() {
        let real = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("Quarterly.pdf"), b"x").unwrap();
        assert_eq!(
            resolve(true, os(other.path()), real.path()),
            Err(Refused::NotEmptyAndNotATestHome)
        );
        assert!(!other.path().join(MARKER).exists());
    }

    #[test]
    fn the_real_folder_and_anything_inside_or_around_it_is_refused() {
        let outer = tempfile::tempdir().unwrap();
        let real = outer.path().join("real-data");
        fs::create_dir(&real).unwrap();
        let inside = real.join("vault-home");
        fs::create_dir(&inside).unwrap();
        for candidate in [&real, &inside, outer.path()] {
            assert_eq!(
                resolve(true, os(candidate), &real),
                Err(Refused::InsideOrAroundTheRealFolder),
                "{candidate:?}"
            );
        }
        assert!(!real.join(MARKER).exists());
        assert!(!inside.join(MARKER).exists());
    }

    #[test]
    fn a_refusal_names_no_path() {
        for refused in [
            Refused::NotAbsolute,
            Refused::NotADirectory,
            Refused::NotEmptyAndNotATestHome,
            Refused::InsideOrAroundTheRealFolder,
            Refused::Unreadable,
        ] {
            let text = refused.to_string();
            assert!(text.contains(OVERRIDE_VAR), "{text}");
            assert!(!text.contains('/') && !text.contains('\\'), "{text}");
        }
    }

    /// The app as it starts with no test home asked for: `local_data_dir` is Tauri's own
    /// app-local data folder, and the run is not reported as using a test home.
    #[test]
    fn the_app_uses_tauris_own_folder_when_no_test_home_is_asked_for() {
        use tauri::Manager;
        assert!(
            std::env::var_os(OVERRIDE_VAR).is_none(),
            "run the tests without {OVERRIDE_VAR}: it is for starting the app, not for cargo test"
        );
        let app = tauri::test::mock_builder()
            .build(crate::production_context())
            .unwrap();
        let real = app.path().app_local_data_dir().unwrap();
        assert_eq!(local_data_dir(&app).unwrap(), real);
        // Only a chosen folder other than the real one turns the report on.
        assert!(!override_in_use());
    }

    #[test]
    fn the_cargo_release_profile_ignores_the_variable_even_with_debug_assertions_on() {
        // build.rs sets `mycarlos_release_profile` from Cargo's PROFILE: when it is set, the
        // variable is never read, whatever `debug_assertions` says.
        if cfg!(mycarlos_release_profile) {
            assert!(!debug_build());
        } else {
            assert_eq!(debug_build(), cfg!(debug_assertions));
        }
        // And what a "not debug" answer does with a perfectly good folder:
        let real = tempfile::tempdir().unwrap();
        let test_home = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve(false, os(test_home.path()), real.path()).unwrap(),
            real.path().to_path_buf()
        );
    }

    #[test]
    fn a_marker_that_is_a_folder_or_a_link_is_not_ours() {
        let real = tempfile::tempdir().unwrap();
        let folder_marker = tempfile::tempdir().unwrap();
        fs::create_dir(folder_marker.path().join(MARKER)).unwrap();
        assert_eq!(
            resolve(true, os(folder_marker.path()), real.path()),
            Err(Refused::NotEmptyAndNotATestHome)
        );
        #[cfg(unix)]
        {
            let link_marker = tempfile::tempdir().unwrap();
            let elsewhere = tempfile::tempdir().unwrap();
            let target = elsewhere.path().join("a-file");
            fs::write(&target, b"x").unwrap();
            std::os::unix::fs::symlink(&target, link_marker.path().join(MARKER)).unwrap();
            // A link to a real file is not the marker this module wrote.
            assert_eq!(
                resolve(true, os(link_marker.path()), real.path()),
                Err(Refused::NotEmptyAndNotATestHome)
            );
        }
    }

    #[test]
    fn the_marker_is_written_once_with_create_new() {
        let real = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        resolve(true, os(home.path()), real.path()).unwrap();
        let marker = home.path().join(MARKER);
        assert!(fs::symlink_metadata(&marker).unwrap().file_type().is_file());
        // A second resolve keeps it (and does not need to write it again).
        resolve(true, os(home.path()), real.path()).unwrap();
        // create_new refuses an existing marker, as a link planted in between would be.
        assert!(fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
            .is_err());
    }

    #[test]
    fn the_windows_verbatim_prefix_is_stripped_but_a_unc_path_is_not() {
        assert_eq!(
            without_verbatim(PathBuf::from(r"\\?\C:\Users\x\home")),
            PathBuf::from(r"C:\Users\x\home")
        );
        assert_eq!(
            without_verbatim(PathBuf::from(r"\\?\UNC\server\share")),
            PathBuf::from(r"\\?\UNC\server\share")
        );
        assert_eq!(
            without_verbatim(PathBuf::from("/tmp/plain")),
            PathBuf::from("/tmp/plain")
        );
    }

    #[test]
    fn a_refusal_note_holds_only_the_fixed_reason() {
        let dir = tempfile::tempdir().unwrap();
        write_refusal_note(dir.path(), &Refused::NotAbsolute);
        let text = fs::read_to_string(dir.path().join(REFUSAL_FILE)).unwrap();
        assert!(
            text.contains(OVERRIDE_VAR) && text.contains("absolute"),
            "{text}"
        );
        assert!(!text.contains('/') && !text.contains('\\'), "{text}");
        // An unwritable place does not turn into a panic: the refusal itself must still be raised.
        write_refusal_note(
            &dir.path().join("missing").join("deeper"),
            &Refused::NotAbsolute,
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_is_refused_like_a_link() {
        let real = tempfile::tempdir().unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let target = scratch.path().join("target");
        fs::create_dir(&target).unwrap();
        let junction = scratch.path().join("junction");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&target)
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J failed");
        assert_eq!(
            resolve(true, os(&junction), real.path()),
            Err(Refused::NotADirectory)
        );
    }
}
