// Every storage domain, excluded from both cloud backup and device-to-device
// transfer. Keep in step with DOMAINS in scripts/configure-android-security.mjs.
const EXCLUDED_DOMAINS: &[&str] = &[
    "root",
    "file",
    "database",
    "sharedpref",
    "external",
    "device_root",
    "device_file",
    "device_database",
    "device_sharedpref",
];

/// Whether the data extraction rules exclude every domain from both sections
/// and include nothing back.
fn extraction_rules_exclude_everything(rules: &str) -> bool {
    !rules.contains("<include")
        && ["cloud-backup", "device-transfer"].iter().all(|section| {
            let open = format!("<{section}>");
            let close = format!("</{section}>");
            rules.matches(&open).count() == 1
                && rules
                    .split_once(&open)
                    .and_then(|(_, rest)| rest.split_once(&close))
                    .is_some_and(|(body, _)| {
                        EXCLUDED_DOMAINS.iter().all(|domain| {
                            body.contains(&format!("<exclude domain=\"{domain}\" path=\".\" />"))
                        })
                    })
        })
}

/// The camera dialog (D97) needs Android's camera permission declared, or
/// Android refuses it without asking. The camera is not required, nor the
/// autofocus the permission implies, so devices without them can install the
/// app, and nothing asks for the microphone.
fn declares_camera_only(manifest: &str) -> bool {
    manifest.contains("<uses-permission android:name=\"android.permission.CAMERA\" />")
        && manifest.contains(
            "<uses-feature android:name=\"android.hardware.camera\" android:required=\"false\" />",
        )
        && manifest.contains(
            "<uses-feature android:name=\"android.hardware.camera.autofocus\" android:required=\"false\" />",
        )
        && !manifest.contains("android.permission.RECORD_AUDIO")
}

/// The build's inputs as one line (`MYCARLOS_BUILD_INPUTS`): the AI helper puts its SHA-256 in
/// the key of a saved summary prefix, so a prefix saved by another build is never used (design
/// v2 §3 B `fingerprint`; the app's own file key is the running executable's hash, addendum N3).
/// Version, profile, target, optimisation, the compiler's own report, every `GGML_*`, `LLAMA_*`
/// and `CMAKE_*` setting llama-cpp-sys-2 passes to CMake, and a digest of `Cargo.lock`. Std only:
/// a hashing build-dependency would change the lock file.
fn build_inputs() -> String {
    use std::hash::{Hash, Hasher};
    let mut parts = Vec::new();
    for name in [
        "CARGO_PKG_VERSION",
        "PROFILE",
        "TARGET",
        "OPT_LEVEL",
        "DEBUG",
        "CARGO_CFG_TARGET_FEATURE",
    ] {
        parts.push(format!(
            "{name}={}",
            std::env::var(name).unwrap_or_default()
        ));
    }
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let report = std::process::Command::new(rustc)
        .arg("-vV")
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).replace('\n', ";"))
        .unwrap_or_default();
    parts.push(format!("rustc={report}"));
    // The C and C++ compilers llama.cpp is built with (review S1): their own version lines.
    for (variable, fallback) in [("CC", "cc"), ("CXX", "c++")] {
        println!("cargo:rerun-if-env-changed={variable}");
        let compiler = std::env::var(variable).unwrap_or_else(|_| fallback.to_owned());
        let version = std::process::Command::new(&compiler)
            .arg("--version")
            .output()
            .map(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
            .unwrap_or_default();
        parts.push(format!("{variable}={version}"));
    }
    let mut settings: Vec<(String, String)> = std::env::vars()
        .filter(|(name, _)| {
            ["GGML_", "LLAMA_", "CMAKE_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
        .collect();
    settings.sort();
    for (name, value) in settings {
        println!("cargo:rerun-if-env-changed={name}");
        parts.push(format!("{name}={value}"));
    }
    for name in [
        "GGML_AVX",
        "GGML_AVX2",
        "GGML_FMA",
        "GGML_F16C",
        "GGML_BMI2",
        "GGML_SSE42",
        "GGML_AVX_VNNI",
        "GGML_NATIVE",
        "GGML_BACKEND_DL",
        "GGML_CPU_ALL_VARIANTS",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let lock = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(&lock).unwrap_or_default().hash(&mut hasher);
    parts.push(format!("lock={:016x}", hasher.finish()));
    parts.join("|")
}

fn main() {
    println!("cargo:rustc-env=MYCARLOS_BUILD_INPUTS={}", build_inputs());
    if std::env::var("TARGET").is_ok_and(|target| target.contains("android")) {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("gen/android/app/src/main/AndroidManifest.xml");
        let rules = manifest
            .with_file_name("res")
            .join("xml/mycarlos_data_extraction_rules.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rerun-if-changed={}", rules.display());
        let contents = std::fs::read_to_string(&manifest)
            .unwrap_or_else(|_| panic!("Android manifest missing at {}", manifest.display()));
        // Android 12 and later ignore the first two for device-to-device
        // transfer, which only the data extraction rules exclude.
        assert!(
            contents.contains("android:allowBackup=\"false\"")
                && contents.contains("android:fullBackupContent=\"false\"")
                && contents.contains(
                    "android:dataExtractionRules=\"@xml/mycarlos_data_extraction_rules\""
                )
                && std::fs::read_to_string(&rules)
                    .is_ok_and(|rules| extraction_rules_exclude_everything(&rules)),
            "Android backup exclusions must be applied with `npm run android:secure` before every Android build"
        );
        assert!(
            declares_camera_only(&contents),
            "The camera must be declared (not required, and no microphone) with `npm run android:secure` before every Android build"
        );
    }
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let mut attributes = tauri_build::Attributes::new();
    if windows_msvc {
        // The linker supplies the manifest for both the app and lib-unit tests.
        // Keep Tauri's icon/version resource without a second RT_MANIFEST.
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    }
    // Without an app manifest Tauri allows every app command from any window and
    // origin, and capabilities/default.json would only gate plugin commands.
    // Declaring the commands makes that capability file authoritative for them.
    // Keep this list in step with `generate_handler!` in src/lib.rs.
    tauri_build::try_build(
        attributes.app_manifest(tauri_build::AppManifest::new().commands(&[
            "runtime_info",
            "ai_model_catalog",
            "ai_model_status",
            "ai_models",
            "ai_model_use",
            "ai_model_add_picked",
            "ai_model_add_cancel",
            "ai_model_add_active",
            "ai_model_download",
            "ai_model_remove",
            "ai_summarize",
            "ai_explain",
            "ai_cancel",
            "kdf_benchmark",
            "vault_status",
            "vault_passphrase_rules",
            "vault_create",
            "vault_unlock",
            "vault_lock",
            "vault_touch",
            "vault_set_auto_lock",
            "vault_snapshot",
            "vault_history",
            "vault_portal_link",
            "vault_portal_connect",
            "vault_check_documents",
            "vault_notification_status",
            "vault_set_notifications",
            "vault_set_automatic_document_checks",
            "vault_request_device_approval",
            "vault_restart_device_approval",
            "vault_refresh_device_approval",
            "vault_submit_approval_code",
            "vault_change_passphrase",
            "vault_recovery_key_begin",
            "vault_recovery_key_confirm",
            "vault_recovery_kit_save",
            "vault_recovery_key_label",
            "vault_recovery_key_cancel",
            "vault_recover",
            "vault_backup_pick",
            "vault_backup_picked",
            "vault_restore_pick",
            "vault_restore_inspect",
            "vault_restore",
            "vault_create_profile",
            "vault_update_profile_details",
            "vault_shared_identity",
            "vault_rename_profile",
            "vault_create_folder",
            "vault_update_folder",
            "vault_rename_record",
            "vault_assign_folders",
            "vault_assign_folders_batch",
            "vault_import_pick",
            "vault_import_picked",
            "received_list",
            "received_accept",
            "vault_move_to_person",
            "vault_is_locked_pdf",
            "vault_unlock_pdf",
            "vault_view_page",
            "vault_view_cancel",
            "vault_document_text",
            "vault_document_text_cancel",
            "vault_record_known_details",
            "vault_export_text_pick",
            "vault_export_text_picked",
            "vault_export_pick",
            "vault_export_picked",
            "vault_save_photo",
            "vault_is_photo",
            "vault_view_photo",
            "vault_hide_record",
            "vault_unhide_record",
            "vault_ai_result_save",
            "vault_ai_results",
            "vault_ai_result_read",
            "vault_hide_unavailable_records",
            "vault_reset",
        ])),
    )
    .expect("failed to run tauri-build");

    if windows_msvc {
        // A lib-unit test that retains GUI code needs Common Controls v6
        // before main, just as the app does. Use a single linker-generated
        // manifest alongside Tauri's icon/version resource for both targets.
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!(concat!(
            "cargo:rustc-link-arg=/MANIFESTDEPENDENCY:",
            "type='win32' name='Microsoft.Windows.Common-Controls' ",
            "version='6.0.0.0' processorArchitecture='*' ",
            "publicKeyToken='6595b64144ccf1df' language='*'"
        ));
    }
}
