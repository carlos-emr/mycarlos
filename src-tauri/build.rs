#[path = "android_push_profile.rs"]
mod android_push_profile;
#[path = "build_type.rs"]
mod build_type;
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
/// Android refuses it without asking, and video recording (#359) needs the
/// microphone's too. Neither the camera, the autofocus the permission implies
/// nor the microphone is required, so devices without them can install the
/// app. Nothing else about sound or the camera is declared.
fn declares_camera_and_microphone(manifest: &str) -> bool {
    manifest.contains("<uses-permission android:name=\"android.permission.CAMERA\" />")
        && manifest.contains(
            "<uses-feature android:name=\"android.hardware.camera\" android:required=\"false\" />",
        )
        && manifest.contains(
            "<uses-feature android:name=\"android.hardware.camera.autofocus\" android:required=\"false\" />",
        )
        && manifest.contains("<uses-permission android:name=\"android.permission.RECORD_AUDIO\" />")
        && manifest.contains(
            "<uses-permission android:name=\"android.permission.MODIFY_AUDIO_SETTINGS\" />",
        )
        && manifest.contains(
            "<uses-feature android:name=\"android.hardware.microphone\" android:required=\"false\" />",
        )
}

fn main() {
    // The build profile, for the cloud AI gate (`src/cloud_ai/gate.rs`): the release profile sets
    // `mycarlos_release_profile`, and a build with the `cloud-ai` feature does not compile with it,
    // whatever `debug_assertions` says (a RUSTFLAGS flip cannot sneak a release build through).
    println!("cargo:rustc-check-cfg=cfg(mycarlos_release_profile)");
    if std::env::var("PROFILE").is_ok_and(|profile| profile == "release") {
        println!("cargo:rustc-cfg=mycarlos_release_profile");
    }
    // The build type (#728, build_type.rs): evaluation unless MYCARLOS_BUILD_TYPE says release.
    // The web UI reads the same variable (vite.config.ts); a value that is neither stops the build.
    println!("cargo:rerun-if-env-changed={}", build_type::VARIABLE);
    let requested = match std::env::var(build_type::VARIABLE) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            panic!("{} is not valid text", build_type::VARIABLE)
        }
    };
    let build_type =
        build_type::resolve(requested.as_deref()).unwrap_or_else(|why| panic!("{why}"));
    println!("cargo:rustc-env=MYCARLOS_BUILD_TYPE_RESOLVED={build_type}");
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
        let main = manifest.parent().unwrap();
        let app_gradle = main.join("../../build.gradle.kts");
        let generated_sources = main.join("java/ca/carlos/mycarlos/push");
        let canonical = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("android-push/kotlin");
        let names = [
            "PushPlugin.kt",
            "PushState.kt",
            "ReadyMessagingService.kt",
            "ScopedCredentialStore.kt",
        ];
        let config = main.join("res/values/mycarlos_firebase.xml");
        let icon = main.join("res/drawable/mycarlos_push.xml");
        for path in [&app_gradle, &generated_sources, &canonical, &config, &icon] {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        let any_source = names.iter().any(|n| generated_sources.join(n).exists());
        let sources_match = names.iter().all(|n| {
            std::fs::read(generated_sources.join(n))
                .ok()
                .zip(std::fs::read(canonical.join(n)).ok())
                .is_some_and(|(generated, source)| generated == source)
        });
        assert!(android_push_profile::consistent(
            std::env::var_os("CARGO_FEATURE_ANDROID_PUSH").is_some(), &contents,
            &std::fs::read_to_string(&app_gradle).unwrap_or_default(),
            android_push_profile::Files { any_source, sources_match, client_config:config.is_file(), icon:icon.is_file() }),
            "Android push profile mismatch: feature OFF requires a clean generated project; feature ON requires the reviewed android:push hook and matching sources/config/dependency. Regenerate Android packaging when switching profiles");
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
            declares_camera_and_microphone(&contents),
            "The camera and the microphone must be declared (neither required) with `npm run android:secure` before every Android build"
        );
    }
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    // Explicit manifest makes every native push command deny by default for renderer IPC.
    // No capability grants android-push permissions; Rust PluginHandle calls remain native.
    let mut attributes = tauri_build::Attributes::new().plugin(
        "android-push",
        tauri_build::InlinedPlugin::new().commands(&[
            "listen",
            "receiveAllowed",
            "snapshot",
            "requestPermission",
            "enableTransport",
            "disableTransport",
            "storeCredential",
            "loadCredential",
            "removeCredential",
            "showGeneric",
        ]),
    );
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
            "audio_outputs",
            "audio_play_clip",
            "audio_stop_clip",
            "backup_time_machine_status",
            "backup_set_time_machine",
            "background_status",
            "background_set_keep_running",
            "background_set_start_at_login",
            "background_report_locale",
            "tray_waiting_status",
            "ai_model_catalog",
            "ai_model_status",
            "ai_models",
            "ai_model_limits",
            "ai_model_check",
            "ai_model_use",
            "ai_model_add_picked",
            "ai_model_add_cancel",
            "ai_model_add_active",
            "ai_model_download",
            "ai_model_remove",
            "ai_summarize",
            "ai_speed_check",
            "ai_model_speed",
            "ai_explain",
            "ai_cancel",
            // Declared in every build and granted in every build by capabilities/cloud-ai.json, but
            // registered only with the `cloud-ai` feature (src/cloud_ai/commands.rs): a build without
            // it has these grants and no handlers (inert; a call is refused as an unknown command).
            "cloud_ai_enabled",
            "cloud_ai_set_enabled",
            "cloud_key_list",
            "cloud_key_add",
            "cloud_key_remove",
            "cloud_key_test",
            "cloud_send_prepare",
            "cloud_send",
            "cloud_send_cancel",
            "kdf_benchmark",
            "vault_status",
            "vault_passphrase_rules",
            "vault_create",
            "vault_unlock",
            "vault_unlock_named",
            "vault_add_vault",
            "vault_find_other_vaults",
            "vault_name_found_vaults",
            "vault_lock",
            "vault_minimize_lock_state",
            "vault_minimize_lock_ack",
            "vault_touch",
            "vault_set_auto_lock",
            "vault_snapshot",
            "vault_history",
            "vault_portal_link",
            "vault_portal_parse_link_qr",
            "vault_scan_link_qr",
            "vault_portal_connect",
            "vault_check_documents",
            "vault_portal_remove_link",
            "vault_portal_stop_checking_link",
            "vault_portal_remove_incomplete_links",
            "vault_forget_refused_deliveries",
            "vault_notification_status",
            "vault_set_notifications",
            "vault_send_test_notice",
            "vault_set_automatic_document_checks",
            "vault_iphone_push_status",
            "vault_iphone_push_set",
            "android_notices_status",
            "android_notices_set",
            "android_notices_check_now",
            "iphone_route_picker_probe",
            "iphone_route_picker_show",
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
            "vault_backup_size",
            "vault_backup_reminder_snooze",
            "vault_left_out_records",
            "vault_backup_picked",
            "vault_profile_export_prepare",
            "vault_profile_export_pick",
            "vault_profile_export_picked",
            "vault_profile_import_pick",
            "vault_profile_import_key_kind",
            "vault_profile_import_inspect",
            "vault_profile_import",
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
            "vault_import_any_pick",
            "vault_import_video_pick",
            "vault_import_video_picked",
            "vault_video_import_progress",
            "vault_video_import_cancel",
            "received_list",
            "received_accept",
            "received_discard",
            "received_remove",
            "vault_move_to_person",
            "vault_is_locked_pdf",
            "vault_unlock_pdf",
            "vault_view_page",
            "vault_view_cancel",
            "vault_read_android_pdf",
            "vault_read_native_pdf",
            "vault_page_boxes",
            "vault_document_text",
            "vault_document_text_cancel",
            "vault_record_known_details",
            "vault_export_text_pick",
            "vault_export_text_picked",
            "vault_export_text_copy",
            "vault_export_pick",
            "vault_export_picked",
            "vault_save_photo",
            "vault_is_photo",
            "vault_view_photo",
            "vault_video_start",
            "vault_video_append",
            "vault_video_pause",
            "vault_video_resume",
            "vault_video_stop",
            "vault_video_space",
            "vault_video_pending",
            "vault_video_recover",
            "vault_is_video",
            "vault_video_open",
            "vault_video_close",
            "vault_mark_seen",
            "vault_mark_all_seen",
            "vault_hide_record",
            "vault_unhide_record",
            "vault_hide_profile",
            "vault_restore_profile",
            "vault_hide_folder",
            "vault_restore_folder",
            "vault_ai_result_save",
            "vault_ai_results",
            "vault_ai_result_read",
            "vault_hide_unavailable_records",
            // Sending a PDF to a linked clinic (#282).
            "vault_send_clinics",
            "vault_sendable_pdfs",
            "vault_send_to_clinic",
            "vault_resume_send",
            "vault_sent_messages",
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
