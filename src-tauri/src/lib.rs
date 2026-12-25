/// A `Debug` that prints only a type's name, for a type that holds names, document text, an answer,
/// a token or a code, so that a panic, a `{:?}` or an error chain can never carry them out. Use
/// `redact_debug!` (below), not this, in the code.
macro_rules! redact_debug_impl {
    ($($type:ident),+ $(,)?) => {$(
        impl ::std::fmt::Debug for $type {
            fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                formatter.write_str(concat!(stringify!($type), " { .. }"))
            }
        }
    )+};
}

/// The redaction for a release build: a test build derives `Debug` instead (an assertion failure
/// then shows the values), so write `#[cfg_attr(test, derive(Debug))]` in place of `Debug` in the
/// type's derive list and `redact_debug!(Type);` after the type. `redact_debug_impl!` is the same
/// impl with no `cfg`, which a unit test applies to a probe type to show what it prints.
macro_rules! redact_debug {
    ($($type:ident),+ $(,)?) => {
        #[cfg(not(test))]
        redact_debug_impl!($($type),+);
    };
}

#[cfg(all(target_os = "android", feature = "android-push"))]
pub mod android_push;
#[cfg(feature = "android-push")]
pub mod android_push_owner;
#[cfg(test)]
#[path = "../android_push_profile.rs"]
mod android_push_profile;
#[cfg(all(feature = "android-push", any(target_os = "android", test)))]
mod android_push_queue;
// The build switch's rule (#728): build.rs applies it; the library has it for its tests.
#[cfg(test)]
#[path = "../build_type.rs"]
mod build_type;
#[cfg(target_os = "macos")]
mod native_confirmation_macos;
// The native side of the cloud send (#72): compiled for tests and the `cloud-ai` feature only.
#[cfg(any(feature = "cloud-ai", test))]
#[allow(dead_code)]
mod cloud_ai;
#[cfg(test)]
mod redact_debug_tests;
mod ui_text;
mod ui_text_ids;
use ui_text::UiLocale;
use ui_text_ids::MessageId;
mod android_notices;
mod audio_output;
mod backup_exclusion;
#[cfg(any(target_os = "linux", windows))]
mod camera_permission;
mod data_home;
mod desktop_background;
#[cfg_attr(not(windows), allow(dead_code))]
mod document_collection;
#[cfg_attr(not(windows), allow(dead_code))]
mod document_collection_pickup;
mod document_identity;
#[cfg(target_os = "macos")]
mod document_notification_macos;
pub mod document_notification_runtime;
// Compiled on Linux, and in tests on every platform (its bus is a trait, tested with a fake).
#[cfg(any(test, target_os = "linux"))]
mod document_notification_linux;
#[cfg(windows)]
mod document_notification_windows;
pub mod document_notifications;
// The platform push hooks (one per platform, each with its own device test) and the Preferences
// choice will call this; until then only the reconcile after opening the vault uses it.
// Its tests need the Linux memfd and /proc, so they run on the Linux host only.
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
mod android_pdf;
#[cfg(target_os = "android")]
mod android_trust;
#[cfg_attr(not(test), allow(dead_code))]
mod document_push;
mod history;
mod idle;
#[cfg(any(test, target_os = "ios"))]
mod ios_pdf;
// Some items (the catalog accessor, the Windows-only folder helper) are used only on
// some platforms.
#[allow(dead_code)]
mod local_model;
// K17 (evaluation only): the post-step on summary sentences (pure std; tested on its own).
mod addressee;
// K19 (evaluation only): the glossary post-step (pure std; tested on its own).
mod glossary;
mod local_runner;
#[cfg(windows)]
mod model_acl;
mod obligation;
// Where a model's quote is in the pages: the one rule the runner, addressee and safety share
// with the reader's `src/ai/locateQuote.ts`.
mod quote_locate;
mod quote_provenance;
// K20 (evaluation only): the safety checks with a quote fallback (pure std, with addressee).
mod disk_space;
mod safety;
mod summary_contract;
mod summary_progress;
// The model download runs on computers only (no AI helper on a phone).
#[cfg_attr(mobile, allow(dead_code))]
mod model_download;
mod model_helper;
mod model_identity;
mod model_limits;
mod model_runtime;
mod video_scheme;

// The clinic key inventory check (the clinic-key refresh design, M1): nothing calls it yet.
mod clinic_key_proofs;

// The recording core (#359) and, in the next step, the playback address use it.
mod inbox_folder;
mod inbox_receipt;
mod ios_push;
mod ios_push_handles;
#[cfg(target_os = "ios")]
mod ios_push_native;
#[allow(dead_code)]
mod mp4_stream;
mod new_marker;
mod notice_key;
mod notice_store_android;
#[cfg(windows)]
mod notice_store_windows;
mod page_boxes;
mod pdf_unlock;
mod pdf_view;
mod photo;
mod photo_png;
mod portal_approval;
mod portal_client;
mod portal_delivery;
mod portal_link;
mod portal_pickup;
mod portal_send;
mod process_flags;
mod reading_aid;
mod received;
mod route_picker;
mod sealed_inbox;
mod send_contract;
#[allow(dead_code)] // Production authenticated clinic linking remains a later step (#55).
mod signed_pdf;
mod signed_pdf_helper;
mod speed_check;
mod text_recheck;
mod throttle;
mod tray_notices;
mod tray_poller;
mod unicode_cleaning_table;
#[cfg(test)]
mod unicode_cleaning_table_tests;
mod unlock_plan;
mod vault;
mod vault_registry;
mod vault_slots;
mod vault_source;
mod video_import;
mod waiting_check;
#[cfg(windows)]
mod windows_navigation;
mod worker_check;

/// For `main`: the first argument that starts this executable as the AI helper's model
/// process, and that process itself (see `model_helper`).
pub use model_helper::{helper_main as model_helper_main, HELPER_ARG as MODEL_HELPER_ARG};

/// For tests/model_helper.rs only (see `model_runtime::testing`).
#[doc(hidden)]
#[cfg(all(feature = "ai-helper-stub", any(target_os = "linux", windows)))]
pub use model_runtime::testing as model_helper_testing;

/// For tests/model_engine.rs only: makes a model folder as the install step does (Windows: the
/// model helper's AppContainer may read it and what is put in it).
#[doc(hidden)]
#[cfg(windows)]
pub fn model_folder_for_tests(dir: &std::path::Path) -> bool {
    model_acl::grant_read(dir, model_acl::APP_CONTAINER)
}

/// For tests/model_engine.rs only (see `model_runtime::engine_testing`).
#[doc(hidden)]
#[cfg(any(target_os = "linux", windows))]
pub use model_runtime::engine_testing as model_engine_testing;

/// For `main`: the first argument that starts this executable as the PDF unlock helper, and
/// the helper itself (see `pdf_unlock`).
pub use pdf_unlock::{
    helper_main as pdf_helper_main, protect_process_memory, HELPER_ARG as PDF_HELPER_ARG,
};

/// For tests/pdf_helper.rs only (see `pdf_unlock::unlock_with_helper_at` and `ask_helper_at`).
#[doc(hidden)]
#[cfg(desktop)]
pub use pdf_unlock::{
    ask_helper_at as pdf_ask_helper_at, unlock_with_helper_at as pdf_unlock_with_helper_at,
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use idle::{IdleDeadline, Opening};
use received::{ReceivedFiles, ReceivedSource};
use serde::{Deserialize, Serialize};
use std::io;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State, Url};
use tauri_plugin_dialog::DialogExt;
use vault_source::StoreHandle;
// The plugin's message dialog is the confirmation off macOS (macOS has its own AppKit sheet).
#[cfg(any(test, not(target_os = "macos")))]
use tauri_plugin_dialog::MessageDialogResult;
#[cfg(not(target_os = "macos"))]
use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogKind};
use tauri_plugin_fs::{FsExt, OpenOptions};
use throttle::{Attempt, AttemptThrottle, Outcome};
use uuid::Uuid;
use vault::{
    ImportSource, PassphraseRules, RestoreCredential, RestorePreview, RestoreReplaces, VaultError,
    VaultSnapshot, VaultStatus, VaultStore,
};
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeInfo {
    platform: String,
    architecture: String,
    app_version: String,
    message: String,
    /// Whether this build has the passphrase speed test (`kdf_benchmark`): only a build with debug
    /// assertions (development and the evaluation builds, made with `--debug`) has the command, so
    /// the renderer shows the Security row only when this is true (#579). A release build says false.
    speed_test: bool,
    /// True only when a DEBUG build is using `MYCARLOS_TEST_DATA_DIR` (data_home.rs); absent
    /// otherwise, so a release build never carries the field. A test reads it to prove the override
    /// took effect before it creates a vault.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    test_data_home: bool,
    /// "evaluation" or "release" (#728): what this binary was built as. The renderer shows the
    /// synthetic-data banner when either it or this says evaluation.
    build_type: &'static str,
}

/// What this binary was built as (#728): "evaluation" unless `MYCARLOS_BUILD_TYPE=release` was set
/// for the build. build.rs resolves it with `build_type.rs`, the rule the web build also follows.
const BUILD_TYPE: &str = env!("MYCARLOS_BUILD_TYPE_RESOLVED");

struct PublicError {
    code: &'static str,
    message_key: &'static str,
    /// The document a failure is about, for the renderer to name: a name is
    /// never put in an error.
    record_id: Option<Uuid>,
    /// A sentence the renderer adds after the message, where it depends on
    /// how the failure came about rather than on what it was.
    note_key: Option<&'static str>,
    /// How long to wait before the next try, after wrong ones.
    retry_after_ms: Option<u64>,
    /// For an AI refusal for lack of memory: what the start needs and what is free (#305).
    memory: Option<model_runtime::MemoryShortfall>,
}

// Keep the established IPC fields and omission rules; only user-facing text is formatted.
impl Serialize for PublicError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire<'a> {
            code: &'a str,
            message: String,
            message_key: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            record_id: Option<Uuid>,
            #[serde(skip_serializing_if = "Option::is_none")]
            note: Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            note_key: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            retry_after_ms: Option<u64>,
            #[serde(skip_serializing_if = "Option::is_none")]
            memory: Option<model_runtime::MemoryShortfall>,
        }
        let text = |key| {
            UiLocale::En
                .text_key(key)
                .unwrap_or_else(|_| ui_text_ids::FORMATTING_FAILURE_EN.to_owned())
        };
        Wire {
            code: self.code,
            message: text(self.message_key),
            message_key: self.message_key,
            record_id: self.record_id,
            note: self.note_key.map(text),
            note_key: self.note_key,
            retry_after_ms: self.retry_after_ms,
            memory: self.memory,
        }
        .serialize(serializer)
    }
}

impl From<ui_text::UiTextError> for PublicError {
    fn from(_: ui_text::UiTextError) -> Self {
        Self {
            code: "invalid",
            message_key: "language.error.formatting",
            record_id: None,
            note_key: None,
            retry_after_ms: None,
            memory: None,
        }
    }
}

/// What an error says, whatever it is about.
struct PublicText {
    code: &'static str,
    message_key: &'static str,
}

type CommandResult<T> = Result<T, PublicError>;

/// Where a backup that failed was being saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackupDestination {
    /// A file path: written beside it and renamed over it only once
    /// complete, so a failure leaves nothing there.
    Path,
    /// An Android document provider's document, not yet opened.
    ProviderUntouched,
    /// The same, opened, which empties it.
    ProviderEmptied,
}

impl PublicError {
    /// A failure to save a backup, said of the backup: nothing was typed
    /// for it to check, and the older backups are to be kept. Where it was
    /// being saved adds what may be left there, whatever the failure.
    fn of_backup(self, destination: BackupDestination) -> Self {
        let message_key = match self.code {
            "unreadable" => "native.error.01",
            "no_space" => "native.error.02",
            "storage" => "native.error.03",
            "cancelled" => "native.error.04",
            _ => self.message_key,
        };
        // An Android document provider's document. Nothing is written to it
        // before it is open, so until then it is whole or empty (the provider
        // may empty it as it opens, even if the open then fails); once
        // opened, it may be empty or incomplete.
        let note_key = match destination {
            BackupDestination::Path => None,
            BackupDestination::ProviderUntouched => Some("native.backup.noteUntouched"),
            BackupDestination::ProviderEmptied => Some("native.backup.noteEmptied"),
        };
        Self {
            message_key,
            note_key,
            ..self
        }
    }

    /// A secret tried again too soon after several wrong ones. The renderer
    /// adds how long is left, from `retry_after_ms`.
    fn wait(left_ms: u64) -> Self {
        Self {
            code: "too_many_attempts",
            message_key: "native.error.05",
            record_id: None,
            note_key: None,
            retry_after_ms: Some(left_ms),
            memory: None,
        }
    }

    fn partial_export() -> Self {
        Self {
            code: "partial_export",
            message_key: "native.error.06",
            record_id: None,
            note_key: None,
            retry_after_ms: None,
            memory: None,
        }
    }

    /// A failure to open a backup, said of the backup: a backup opens with
    /// the credentials its vault had when it was saved, which need not be
    /// the ones the vault has now.
    fn of_restore(self) -> Self {
        let message_key = match self.code {
            "wrong_recovery_key" => "native.error.07",
            "wrong_passphrase" => "native.error.08",
            _ => return self,
        };
        Self {
            message_key,
            ..self
        }
    }

    /// The photo did not reach the vault as the camera window sent it. The
    /// code says which part was wrong, for a report: "photo_body" (the
    /// request's bytes or framing) or "photo_target" (whose records, folders,
    /// name).
    fn photo_not_received(code: &'static str) -> Self {
        Self {
            code,
            message_key: "native.error.09",
            record_id: None,
            note_key: None,
            retry_after_ms: None,
            memory: None,
        }
    }

    fn removal_not_possible() -> Self {
        Self {
            code: "recovery_mode",
            message_key: "native.error.10",
            record_id: None,
            note_key: None,
            retry_after_ms: None,
            memory: None,
        }
    }
}

impl From<VaultError> for PublicText {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Localization => Self {
                code: "invalid",
                message_key: "language.error.formatting",
            },
            VaultError::ApprovalTerminal(state, reason) => match state {
                portal_approval::ApprovalState::Expired => Self {
                    code: "approval_expired",
                    message_key: "portal.approvalExpired",
                },
                portal_approval::ApprovalState::Cancelled => Self {
                    code: "approval_cancelled",
                    message_key: "portal.approvalCancelled",
                },
                _ if reason == Some(portal_approval::ApprovalReason::CodeAttempts) => Self {
                    code: "approval_code_locked",
                    message_key: "portal.codeLocked",
                },
                _ if reason.is_some_and(|r| r.needs_clinic()) => Self {
                    code: "approval_contact_clinic",
                    message_key: "portal.approvalContact",
                },
                _ => Self {
                    code: "approval_refused",
                    message_key: "portal.approvalRefused",
                },
            },
            VaultError::ApprovalRequestMissing => Self {
                code: "approval_missing",
                message_key: "portal.approvalMissing",
            },
            VaultError::ApprovalNeedsClinic => Self {
                code: "approval_contact_clinic",
                message_key: "portal.approvalContact",
            },
            VaultError::PickupRefused => Self {
                code: "pickup_refused",
                message_key: "portal.errorRefused",
            },
            VaultError::ApprovalStillOpen => Self {
                code: "approval_still_open",
                message_key: "portal.approvalStillOpen",
            },
            VaultError::ApprovalCodeMismatch => Self {
                code: "approval_code_mismatch",
                message_key: "portal.codeMismatch",
            },
            VaultError::ApprovalCodeLocked => Self {
                code: "approval_code_locked",
                message_key: "portal.codeLocked",
            },
            VaultError::ApprovalCodeNotOpen => Self {
                code: "approval_code_not_open",
                message_key: "portal.codeNotOpen",
            },
            VaultError::Portal(reason) => {
                use portal_link::LinkError;
                match reason {
                    LinkError::Unavailable => Self {
                        code: "portal_link_unavailable",
                        message_key: "portal.errorUnavailable",
                    },
                    LinkError::InvalidPortal => Self {
                        code: "portal_link_address",
                        message_key: "portal.errorAddress",
                    },
                    LinkError::InvalidCode => Self {
                        code: "portal_link_code",
                        message_key: "portal.errorCode",
                    },
                    LinkError::InvalidQr => Self {
                        code: "portal_link_qr",
                        message_key: "portal.errorQr",
                    },
                    LinkError::InvalidDeviceName => Self {
                        code: "portal_link_device_name",
                        message_key: "portal.errorDeviceName",
                    },
                    LinkError::CodeRejected => Self {
                        code: "portal_link_code_rejected",
                        message_key: "portal.errorCodeRejected",
                    },
                    LinkError::ClinicKeysMissing => Self {
                        code: "portal_link_keys_missing",
                        message_key: "portal.errorKeys",
                    },
                    LinkError::DeviceExists => Self {
                        code: "portal_link_device_exists",
                        message_key: "portal.errorExists",
                    },
                    LinkError::Busy => Self {
                        code: "portal_busy",
                        message_key: "portal.errorBusy",
                    },
                    LinkError::RateLimited(_) => Self {
                        code: "portal_rate_limited",
                        message_key: "portal.errorRateLimited",
                    },
                    LinkError::Cancelled => Self {
                        code: "cancelled",
                        message_key: "portal.errorCancelled",
                    },
                    // Refusals keep the wording they had for every operation but
                    // the status check (#131, `approval_check_issue`).
                    LinkError::Network
                    | LinkError::InvalidResponse
                    | LinkError::DeviceRemoved
                    | LinkError::HttpRefused(_, _) => Self {
                        code: "portal_link_incomplete",
                        message_key: "portal.errorIncomplete",
                    },
                }
            }
            VaultError::Busy => Self {
                code: "busy",
                message_key: "native.error.11",
            },
            VaultError::AlreadyExists => Self {
                code: "already_exists",
                message_key: "native.error.12",
            },
            VaultError::Missing => Self {
                code: "missing",
                message_key: "native.error.13",
            },
            VaultError::Locked => Self {
                code: "locked",
                message_key: "native.error.14",
            },
            VaultError::InUse => Self {
                code: "in_use",
                message_key: "native.error.15",
            },
            VaultError::WrongPassphrase => Self {
                code: "wrong_passphrase",
                message_key: "native.error.16",
            },
            VaultError::Corrupt => Self {
                code: "corrupt",
                message_key: "native.error.17",
            },
            VaultError::NewerFormat => Self {
                code: "vault_newer_format",
                message_key: "error.newerFormat.vault",
            },
            VaultError::NotFound => Self {
                code: "not_found",
                message_key: "native.error.18",
            },
            VaultError::Invalid => Self {
                code: "invalid",
                message_key: "native.error.19",
            },
            VaultError::ProfileAliasesTooMany => Self {
                code: "profile_aliases_too_many",
                message_key: "handover.import.error.previousNamesTooMany",
            },
            VaultError::AiSummaryTooLarge => Self {
                code: "aiSummaryTooLarge",
                message_key: "ai.summaryTooLarge",
            },
            // The reader says it on this code: the answer is shown, not kept.
            VaultError::AiResultsFull => Self {
                code: "ai_results_full",
                message_key: "ai.keepFull",
            },
            VaultError::WeakPassphrase => Self {
                code: "weak_passphrase",
                message_key: "native.error.20",
            },
            // The handover dialog says it on this code: lock and unlock to keep trying, or use
            // the generated key (#360).
            VaultError::PackagePassphraseTriesUsed => Self {
                code: "package_passphrase_tries_used",
                message_key: "native.error.49",
            },
            // A save dialog that opened in the folder that holds the vault: choose another folder
            // (an export, a backup and a recovery kit all say it).
            VaultError::SaveLocationInsideVault => Self {
                code: "save_location_inside_vault",
                message_key: "native.error.51",
            },
            // The file was written and could not be read back and checked: not a typing mistake.
            VaultError::PackageNotVerified => Self {
                code: "package_not_verified",
                message_key: "native.error.52",
            },
            // The package made from the person's own records failed its check before anything was
            // typed: said as that, not as a typing mistake (#710).
            VaultError::HandoverNotPrepared => Self {
                code: "handover_not_prepared",
                message_key: "native.error.54",
            },
            // The person's records are over the package's limits, before anything was typed: said
            // with what to do (hand over fewer documents), not as a typing mistake (#739).
            VaultError::HandoverTooLarge => Self {
                code: "handover_too_large",
                message_key: "native.error.55",
            },
            // A picked file that could not be opened or read: said of the file, not of the drive
            // that holds the vault (#7).
            VaultError::PickedFileNotRead => Self {
                code: "picked_file_not_read",
                message_key: "native.error.56",
            },
            // A line break or tab inside a typed passphrase (a paste can add one the field hides).
            VaultError::PassphraseControlCharacter => Self {
                code: "passphrase_control_character",
                message_key: "native.error.53",
            },
            // Security says it beside the person's Hide: someone has to stay in the library.
            VaultError::LastVisibleProfile => Self {
                code: "last_visible_profile",
                message_key: "native.error.50",
            },
            VaultError::ImportBatchLimit => Self {
                code: "import_batch_limit",
                message_key: "native.error.21",
            },
            VaultError::NotPdf => Self {
                code: "not_pdf",
                message_key: "native.error.22",
            },
            // The reader asks for the document's password on this code (#64).
            VaultError::PdfLocked => Self {
                code: "pdf_locked",
                message_key: "native.error.23",
            },
            VaultError::PdfNotLocked => Self {
                code: "pdf_not_locked",
                message_key: "native.error.24",
            },
            VaultError::PdfAlreadyUnlocked => Self {
                code: "pdf_already_unlocked",
                message_key: "native.error.25",
            },
            VaultError::PdfWrongPassword => Self {
                code: "pdf_wrong_password",
                message_key: "native.error.26",
            },
            VaultError::PdfUnlockFailed => Self {
                code: "pdf_unlock_failed",
                message_key: "native.error.27",
            },
            VaultError::PdfUnlockUnavailable => Self {
                code: "pdf_unlock_unavailable",
                message_key: "native.error.28",
            },
            VaultError::PdfUnlockNoSandbox => Self {
                code: "pdf_unlock_no_sandbox",
                message_key: "native.error.29",
            },
            VaultError::PdfTooLarge => Self {
                code: "pdf_too_large",
                message_key: "native.error.30",
            },
            VaultError::PdfMobileTooLarge => Self {
                code: "pdf_mobile_too_large",
                message_key: if cfg!(target_os = "ios") {
                    "reader.iphone.tooLarge"
                } else {
                    "reader.android.tooLarge"
                },
            },
            VaultError::PdfViewFailed => Self {
                code: "pdf_view_failed",
                message_key: "native.error.31",
            },
            VaultError::PdfViewUnavailable => Self {
                code: "pdf_view_unavailable",
                message_key: "native.error.32",
            },
            VaultError::PdfViewNoSandbox => Self {
                code: "pdf_view_no_sandbox",
                message_key: "native.error.33",
            },
            // A Mac's words name Time Machine and the switch the screen then shows under the
            // message (#696); "This phone ... device backups" is iOS's.
            VaultError::BackupExclusionFailed => Self {
                code: "backup_exclusion_failed",
                message_key: if cfg!(target_os = "macos") {
                    "timeMachine.excludeFailed"
                } else {
                    "native.backupExclusionFailed"
                },
            },
            VaultError::NoSpace => Self {
                code: "no_space",
                message_key: "native.error.34",
            },
            VaultError::Storage => Self {
                code: "storage",
                message_key: "native.error.35",
            },
            VaultError::NewMarkerCapacity => Self {
                code: "new_marker_capacity",
                message_key: "native.error.35",
            },
            VaultError::DocumentCheckBusy => Self {
                code: "document_check_busy",
                message_key: "notifications.checkBusy",
            },
            VaultError::Cancelled => Self {
                code: "cancelled",
                message_key: "native.error.36",
            },
            VaultError::UnsupportedStorage => Self {
                code: "unsupported_storage",
                message_key: "native.error.37",
            },
            VaultError::RemovalChanged => Self {
                code: "removal_changed",
                message_key: "native.error.38",
            },
            VaultError::Unreadable => Self {
                code: "unreadable",
                message_key: "native.error.39",
            },
            VaultError::RecoveryMode => Self {
                code: "recovery_mode",
                message_key: "native.error.40",
            },
            VaultError::RecoveryKeyTypo => Self {
                code: "recovery_key_typo",
                message_key: "native.error.41",
            },
            VaultError::BackupChanged => Self {
                code: "backup_changed",
                message_key: "native.error.42",
            },
            VaultError::BackupUnreadable => Self {
                code: "backup_unreadable",
                message_key: "native.error.43",
            },
            VaultError::BackupNewerFormat => Self {
                code: "backup_newer_format",
                message_key: "error.newerFormat.backup",
            },
            VaultError::WrongRecoveryKey => Self {
                code: "wrong_recovery_key",
                message_key: "native.error.44",
            },
            VaultError::BackupNotOpened => Self {
                code: "backup_not_opened",
                message_key: "native.error.45",
            },
            VaultError::DamagedDocument(_) => Self {
                code: "damaged_document",
                message_key: "native.error.46",
            },
            VaultError::NotPhoto => Self {
                code: "not_a_photo",
                message_key: "native.error.47",
            },
            VaultError::RestoreUnfinished => Self {
                code: "restore_unfinished",
                message_key: "native.error.48",
            },
        }
    }
}

impl From<VaultError> for PublicError {
    fn from(error: VaultError) -> Self {
        let record_id = match error {
            VaultError::DamagedDocument(id) => Some(id),
            _ => None,
        };
        // How long the clinic portal asked to wait, if it said (#131).
        let retry_after_ms = match error {
            VaultError::Portal(portal_link::LinkError::RateLimited(Some(seconds))) => {
                Some(seconds.saturating_mul(1000))
            }
            _ => None,
        };
        let PublicText { code, message_key } = PublicText::from(error);
        Self {
            code,
            message_key,
            record_id,
            note_key: None,
            retry_after_ms,
            memory: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PassphraseRulesRequest {
    passphrase: String,
    initial_profile_name: String,
}

// Wiped however the command ends.
impl Drop for PassphraseRulesRequest {
    fn drop(&mut self) {
        self.passphrase.zeroize();
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateVaultRequest {
    passphrase: String,
    initial_profile_name: String,
    /// The vault username the person chose (#489): given wherever the screen asks for one, and
    /// then the vault is opened by it, as by any vault added later. Without it the vault is made
    /// as before and is opened by the default username.
    #[serde(default)]
    vault_name: Option<String>,
}

// Wiped however the command ends.
impl Drop for CreateVaultRequest {
    fn drop(&mut self) {
        self.passphrase.zeroize();
        if let Some(name) = self.vault_name.as_mut() {
            name.zeroize();
        }
    }
}

// camelCase on the wire, as every other request the renderer sends: without it the renderer's
// `hiddenPeopleDocuments` was an unknown key, silently ignored, and the count was always 0, so the
// removal was refused whenever a hidden person had a lost document.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HideUnavailableRequest {
    confirmed: Vec<Uuid>,
    /// How many damaged documents of hidden people the patient was told of (#360).
    #[serde(default)]
    hidden_people_documents: usize,
    /// How many damaged documents inside a hidden folder (of a person who is shown) the patient
    /// was told of (#574): a separate figure from the hidden people's.
    #[serde(default)]
    hidden_folder_documents: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PassphraseRequest {
    passphrase: String,
}

/// Add a vault (#357 4c): the name it will be found by, its passphrase and its first person.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddVaultRequest {
    name: String,
    passphrase: String,
    initial_profile_name: String,
}

// Wiped however the command ends, including a request refused before it runs.
impl Drop for AddVaultRequest {
    fn drop(&mut self) {
        self.name.zeroize();
        self.passphrase.zeroize();
    }
}

/// "Find my other vaults" (#357 4c-2): the one passphrase tried on every folder the registry does not list.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindVaultsRequest {
    passphrase: String,
}

impl Drop for FindVaultsRequest {
    fn drop(&mut self) {
        self.passphrase.zeroize();
    }
}

/// What the search found: opaque folder ids of the vaults the passphrase opened, and how many
/// folders it did not open or found empty. Nothing about names or contents.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FoundVaultsReply {
    found: Vec<String>,
    not_opened: usize,
    empty: usize,
}

/// One found vault and the name its owner now gives it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedFoundVault {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameFoundRequest {
    vaults: Vec<NamedFoundVault>,
}

impl Drop for NameFoundRequest {
    fn drop(&mut self) {
        for vault in &mut self.vaults {
            vault.name.zeroize();
        }
    }
}

/// Unlock by name (#357): whose vault, and its passphrase. An empty name is the default vault.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedPassphraseRequest {
    name: String,
    passphrase: String,
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for NamedPassphraseRequest {
    fn drop(&mut self) {
        self.name.zeroize();
        self.passphrase.zeroize();
    }
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for PassphraseRequest {
    fn drop(&mut self) {
        self.passphrase.zeroize();
    }
}

/// Writes the backup to a place the patient chose, optionally leaving the videos
/// out (#359).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupWriteRequest {
    pick_id: Uuid,
    #[serde(default)]
    leave_videos_out: bool,
    /// The patient's own calendar day, `YYYY-MM-DD`, for the backup reminder.
    #[serde(default)]
    local_date: Option<String>,
}

/// The passphrase a backup was made with, or its recovery key: exactly one.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RestoreRequest {
    pick_id: Uuid,
    passphrase: Option<String>,
    recovery_key: Option<String>,
    #[serde(default)]
    replace: bool,
    /// Today on the patient's calendar (`YYYY-MM-DD`): the backup reminder starts from it, as it
    /// does for a backup saved (a restore counts as one).
    #[serde(default)]
    local_date: Option<String>,
    /// The vault username typed with it (#489): see [`restore_target`]. Empty: the vault the
    /// screen is on, as before.
    #[serde(default)]
    name: String,
}

/// Where a restore goes, from the vault username typed with it (#489).
enum RestoreTarget {
    /// No username: the vault the screen is on, as before.
    Screen,
    /// The screen's slot holds no vault (a new device, a fresh install, or the default vault
    /// set aside): the backup becomes that vault, opened from then on by the typed username,
    /// whatever its vault was called where the backup was made.
    First,
    /// The vault of that username, which the backup replaces after the native confirmation.
    Named(StoreHandle),
    /// No vault has that username. The backup is opened all the same (the same work as for a
    /// known username), and the answer is that of a wrong passphrase or recovery key, counted as
    /// one. Someone who knows their own backup's secret can still read that answer as "no such
    /// username", where a held one goes on to the replace step: so a restore by username is
    /// metered as an erase by username is, one answer every five minutes
    /// (`vault_restore_inspect`).
    Unknown,
}

fn restore_target(store: &StoreHandle, name: &str) -> Result<RestoreTarget, VaultError> {
    let store = store.pin();
    if !supplied_vault_name(name)? {
        return Ok(RestoreTarget::Screen);
    }
    if matches!(store.status()?, VaultStatus::Absent) {
        // The refusals naming it would meet, before anything is read (as for a new vault).
        store.check_first_name(name)?;
        return Ok(RestoreTarget::First);
    }
    Ok(match store.named(name) {
        Some((_, named)) => RestoreTarget::Named(named),
        None => RestoreTarget::Unknown,
    })
}

/// Only the literally empty legacy argument selects the screen vault. A typed but empty
/// username after Unicode normalization is a refusal, as is any other invalid username.
fn supplied_vault_name(name: &str) -> Result<bool, VaultError> {
    if name.is_empty() {
        Ok(false)
    } else if vault_registry::name_is_valid(name) {
        Ok(true)
    } else {
        Err(VaultError::Invalid)
    }
}

/// The username a set-aside from the unlock screen acts on (#722): always required, the default
/// vault's included. A locked screen starts on the default vault, so an empty username that
/// meant "the screen's vault" let anyone at the device set that vault aside without knowing its
/// username. An empty one is refused as an invalid one is.
fn reset_vault_name(name: &str) -> Result<&str, VaultError> {
    if supplied_vault_name(name)? {
        Ok(name.trim())
    } else {
        Err(VaultError::Invalid)
    }
}

/// The answer to a backup opened for a username no vault has: that of a wrong secret of the
/// kind typed.
fn wrong_backup_secret(credential: &RestoreCredential<'_>) -> VaultError {
    match credential {
        RestoreCredential::Passphrase(_) => VaultError::WrongPassphrase,
        RestoreCredential::RecoveryKey(_) => VaultError::WrongRecoveryKey,
    }
}

impl RestoreRequest {
    fn credential(&self) -> Result<RestoreCredential<'_>, VaultError> {
        match (&self.passphrase, &self.recovery_key) {
            (Some(passphrase), None) => Ok(RestoreCredential::Passphrase(passphrase)),
            (None, Some(key)) => Ok(RestoreCredential::RecoveryKey(key)),
            _ => Err(VaultError::Invalid),
        }
    }

    fn check_credential_format(&self) -> Result<(), VaultError> {
        match self.credential()? {
            RestoreCredential::Passphrase(_) => Ok(()),
            RestoreCredential::RecoveryKey(key) => vault::decode_recovery_key(key).map(drop),
        }
    }

    fn zeroize(&mut self) {
        if let Some(passphrase) = &mut self.passphrase {
            passphrase.zeroize();
        }
        if let Some(key) = &mut self.recovery_key {
            key.zeroize();
        }
    }
}

// Wiped however the command ends, including the early returns that never
// reach the vault.
impl Drop for RestoreRequest {
    fn drop(&mut self) {
        self.zeroize();
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecoverRequest {
    /// The vault's username, as typed on the unlock screen (#489); empty is the default vault.
    #[serde(default)]
    name: String,
    recovery_key: String,
    new_passphrase: String,
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for RecoverRequest {
    fn drop(&mut self) {
        self.name.zeroize();
        self.recovery_key.zeroize();
        self.new_passphrase.zeroize();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoverResponse {
    /// False when the vault could only open read-only, leaving the passphrase
    /// unchanged.
    passphrase_replaced: bool,
    snapshot: VaultSnapshot,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecoveryKeyGroup {
    index: usize,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConfirmRecoveryKeyRequest {
    groups: Vec<RecoveryKeyGroup>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChangePassphraseRequest {
    current_passphrase: String,
    new_passphrase: String,
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for ChangePassphraseRequest {
    fn drop(&mut self) {
        self.current_passphrase.zeroize();
        self.new_passphrase.zeroize();
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NameRequest {
    display_name: String,
    #[serde(default)]
    details: vault::ProfileDetails,
    today: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileDetailsRequest {
    profile_id: Uuid,
    details: vault::ProfileDetails,
    today: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenameProfileRequest {
    profile_id: Uuid,
    display_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FolderRequest {
    profile_id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateFolderRequest {
    folder_id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AssignFoldersRequest {
    record_id: Uuid,
    folder_ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenameRecordRequest {
    record_id: Uuid,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AssignFoldersBatchRequest {
    record_ids: Vec<Uuid>,
    folder_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImportRequest {
    profile_id: Uuid,
    folder_ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExportRequest {
    record_id: Uuid,
    /// Today's date on the patient's own calendar, `YYYY-MM-DD`, for the name the save dialog
    /// suggests. Optional: an older caller that sends none gets the UTC date.
    #[serde(default)]
    local_date: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PhotoRequest {
    record_id: Uuid,
}

/// Whose records a photo goes in, which folders, and its name: the start of a
/// photo request's body (see `split_photo_request`), as JSON
/// `{"profileId", "folderIds", "name"}`. Custom headers do not reach the app
/// on Windows (WebView2), so nothing rides in them.
#[cfg_attr(test, derive(Debug))]
#[derive(PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PhotoTarget {
    profile_id: Uuid,
    folder_ids: Vec<Uuid>,
    name: String,
}
redact_debug!(PhotoTarget);

/// The most a photo request's target may take, before the JPEG.
const MAX_PHOTO_TARGET_BYTES: usize = 4096;

fn photo_target(json: &[u8]) -> Result<PhotoTarget, VaultError> {
    let target: PhotoTarget = serde_json::from_slice(json).map_err(|_| VaultError::Invalid)?;
    vault::validate_folder_assignment_count(target.folder_ids.len())?;
    let name = &target.name;
    // A photo's name ends in ".jpg", which says what an exported copy is.
    let stem = name
        .len()
        .checked_sub(4)
        .filter(|end| {
            name.get(*end..)
                .is_some_and(|tail| tail.eq_ignore_ascii_case(".jpg"))
        })
        .map(|end| &name[..end]);
    if stem.is_none_or(|stem| stem.trim().is_empty()) || name.trim() != name {
        return Err(VaultError::Invalid);
    }
    Ok(target)
}

/// A photo request is one body, which Tauri carries the same way on every
/// platform (`photo_bytes`): the target's length (4 bytes, big-endian), the
/// target, then the JPEG. Each part is bounded; the JPEG is copied into
/// memory that is overwritten, and so is the whole request.
fn split_photo_request(request: &[u8]) -> Result<(PhotoTarget, Zeroizing<Vec<u8>>), PublicError> {
    let framing = || PublicError::photo_not_received("photo_body");
    let length: [u8; 4] = request
        .get(..4)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(framing)?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_PHOTO_TARGET_BYTES {
        return Err(framing());
    }
    let target = request.get(4..4 + length).ok_or_else(framing)?;
    let target =
        photo_target(target).map_err(|_| PublicError::photo_not_received("photo_target"))?;
    let jpeg = &request[4 + length..];
    if jpeg.len() > photo::MAX_PHOTO_BYTES {
        return Err(VaultError::NotPhoto.into());
    }
    Ok((target, Zeroizing::new(jpeg.to_vec())))
}

/// A photo request's bytes, however the IPC brought them, copied into memory
/// that is overwritten. The camera window sends them as the request's raw
/// body. When Tauri uses its postMessage channel instead, as it always does on
/// Android and does on Windows once its custom protocol has failed in a
/// session, the same bytes arrive as a JSON array of numbers.
fn photo_request(
    body: &tauri::ipc::InvokeBody,
) -> Result<(PhotoTarget, Zeroizing<Vec<u8>>), PublicError> {
    let request = photo_bytes_within(body, 4 + MAX_PHOTO_TARGET_BYTES + photo::MAX_PHOTO_BYTES)?;
    split_photo_request(&request)
}

fn photo_bytes_within(
    body: &tauri::ipc::InvokeBody,
    limit: usize,
) -> Result<Zeroizing<Vec<u8>>, PublicError> {
    match body {
        tauri::ipc::InvokeBody::Raw(bytes) => {
            if bytes.len() > limit {
                return Err(VaultError::NotPhoto.into());
            }
            Ok(Zeroizing::new(bytes.clone()))
        }
        tauri::ipc::InvokeBody::Json(serde_json::Value::Array(values)) => {
            // Counted before anything is copied.
            if values.len() > limit {
                return Err(VaultError::NotPhoto.into());
            }
            let mut bytes = Zeroizing::new(Vec::with_capacity(values.len()));
            for value in values {
                let byte = value
                    .as_u64()
                    .and_then(|number| u8::try_from(number).ok())
                    .ok_or_else(|| PublicError::photo_not_received("photo_body"))?;
                bytes.push(byte);
            }
            Ok(bytes)
        }
        tauri::ipc::InvokeBody::Json(_) => Err(PublicError::photo_not_received("photo_body")),
    }
}

/// Cleans the photo (photo.rs) and encrypts it as one import: the same
/// encryption, verification, duplicate check and folder rules as a file the
/// patient picked, and the same source label and media type, so that the
/// vault's format is unchanged. The photo's bytes are overwritten once the
/// import has read them.
fn save_photo(
    store: &VaultStore,
    target: PhotoTarget,
    photo: Zeroizing<Vec<u8>>,
) -> Result<vault::ImportOutcome, VaultError> {
    let cleaned = photo::clean_jpeg(&photo).map_err(|_| VaultError::NotPhoto)?;
    drop(photo);
    // The history says it came from the camera (#71).
    store.import_from(
        target.profile_id,
        target.folder_ids,
        vec![ImportSource {
            display_name: target.name,
            reader: Box::new(std::io::Cursor::new(cleaned)),
        }],
        now_ms(),
        "camera",
    )
}

/// A record's file, decrypted for the photo view: at most a photo's size, and
/// no more than its first chunk when it does not start as a JPEG, so that
/// checking another kind of document is cheap. Overwritten when dropped,
/// including the smaller buffers it outgrows.
#[derive(Default)]
struct PhotoBuffer {
    bytes: Zeroizing<Vec<u8>>,
    refused: bool,
}

impl std::io::Write for PhotoBuffer {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let needed = self.bytes.len() + data.len();
        if needed > photo::MAX_PHOTO_BYTES {
            self.refused = true;
            return Err(std::io::Error::other("larger than a photo"));
        }
        if needed > self.bytes.capacity() {
            let capacity = needed
                .max(2 * self.bytes.capacity())
                .min(photo::MAX_PHOTO_BYTES);
            let mut larger = Zeroizing::new(Vec::with_capacity(capacity));
            larger.extend_from_slice(&self.bytes);
            self.bytes = larger;
        }
        self.bytes.extend_from_slice(data);
        // FF D8 FF (a JPEG) or the PNG signature, as far as the bytes so far go.
        let seen = self.bytes.len().min(photo::SNIFF_BYTES);
        if !photo::could_start_a_picture(&self.bytes[..seen]) {
            self.refused = true;
            return Err(std::io::Error::other("not a JPEG or a PNG"));
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The first `N` bytes of a record's file, and no more: once it has them, it stops the export, so
/// only the first chunk is decrypted.
struct FileStartN<const N: usize> {
    bytes: [u8; N],
    seen: usize,
}

impl<const N: usize> Default for FileStartN<N> {
    fn default() -> Self {
        Self {
            bytes: [0; N],
            seen: 0,
        }
    }
}

impl<const N: usize> FileStartN<N> {
    fn complete(&self) -> bool {
        self.seen == N
    }
}

impl<const N: usize> std::io::Write for FileStartN<N> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let take = data.len().min(N - self.seen);
        self.bytes[self.seen..self.seen + take].copy_from_slice(&data[..take]);
        self.seen += take;
        if self.complete() {
            Err(std::io::Error::other("the first bytes are read"))
        } else {
            Ok(data.len())
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Which picture a record's file starts as (a JPEG: FF D8 FF; a PNG: its 8-byte signature),
/// whatever it is called. A document's details ask this before offering View photo, so the photo
/// itself stays here until the patient asks to see it; `view_photo` then checks the whole file.
fn photo_kind(
    store: &VaultStore,
    record_id: Uuid,
) -> Result<Option<photo::PictureKind>, VaultError> {
    let mut start = FileStartN::<{ photo::SNIFF_BYTES }>::default();
    let exported = store.read_for_view(record_id, &mut start);
    // A file shorter than eight bytes can still be a (too short) JPEG start; `picture_kind` looks
    // only at what was read.
    if start.complete() || exported.is_ok() {
        return Ok(photo::picture_kind(&start.bytes[..start.seen]));
    }
    exported.map(|()| None)
}

/// Whether a record's file starts as a picture does (see `photo_kind`).
fn is_photo(store: &VaultStore, record_id: Uuid) -> Result<bool, VaultError> {
    photo_kind(store, record_id).map(|kind| kind.is_some())
}

/// A photo's name must still describe its bytes: `.jpg` or `.jpeg` for a JPEG, `.png` for a PNG.
/// Ordinary PDF renames retain the vault's existing metadata-only checks.
fn rename_document(store: &VaultStore, record_id: Uuid, name: &str) -> Result<(), VaultError> {
    let old_name = store
        .snapshot()?
        .records
        .into_iter()
        .find(|record| record.id == record_id)
        .ok_or(VaultError::NotFound)?
        .display_name;
    // A failed probe establishes no format. Keep the existing metadata-only
    // rename policy for an unreadable/unknown file, rather than requiring a
    // readable object just to edit its name.
    let kind = if old_name.trim().to_ascii_lowercase().ends_with(".pdf") {
        None
    } else {
        photo_kind(store, record_id).unwrap_or(None)
    };
    if let Some(kind) = kind {
        if !kind.names(name) {
            return Err(VaultError::Invalid);
        }
    }
    store.rename_record(record_id, name)
}

/// The picture a record holds, as a `data:image/jpeg` or `data:image/png` URL for the photo view
/// (the CSP allows `data:` images). The file's own bytes decide: it must start with the JPEG
/// marker FF D8 FF or the PNG signature, whatever it is called, and pass the same checks as a
/// picture being imported, which also drop any metadata from what is shown. The record is
/// unchanged.
fn view_photo(store: &VaultStore, record_id: Uuid) -> Result<String, VaultError> {
    let mut buffer = PhotoBuffer::default();
    let exported = store.read_for_view(record_id, &mut buffer);
    if buffer.refused {
        return Err(VaultError::NotPhoto);
    }
    exported?;
    // `clean_any`: a picture the patient brought keeps what draws it (a JPEG also its orientation
    // and a plain colour profile; the camera's own photos have neither, so they are shown as
    // stored).
    let (kind, cleaned) = photo::clean_any(&buffer.bytes).map_err(|_| VaultError::NotPhoto)?;
    Ok(format!(
        "data:{};base64,{}",
        kind.media_type(),
        BASE64.encode(&*cleaned)
    ))
}

/// Whether a stored PDF may be locked with a password (#54), asked when its
/// details open. This is `pdf_unlock`'s names-only scan, which parses no object,
/// fed by the export: it stops at the first `/Encrypt`. A match is only a hint;
/// the helper decides when the patient unlocks it.
fn is_locked_pdf(store: &VaultStore, record_id: Uuid) -> Result<bool, VaultError> {
    let mut scan = pdf_unlock::LockScan::default();
    let exported = store.read_for_view(record_id, &mut scan);
    if scan.found() {
        return Ok(true);
    }
    exported?;
    Ok(scan.finish())
}

/// The name a locked original keeps once it is unlocked (#54, Ben's D66): its
/// own, with " (locked original)" before the extension, which a rename may not
/// change. The unlocked copy takes the name as it was. A name too long for the
/// words is shortened before them.
fn locked_original_name(name: &str) -> String {
    const WORDS: &str = " (locked original)";
    let extension = name
        .char_indices()
        .rev()
        .nth(3)
        .map(|(at, _)| at)
        .filter(|&at| name[at..].eq_ignore_ascii_case(".pdf"))
        .unwrap_or(name.len());
    let (stem, extension) = name.split_at(extension);
    let room = vault::MAX_RECORD_NAME_LEN - WORDS.chars().count() - extension.chars().count();
    let stem: String = stem.chars().take(room).collect();
    format!("{}{WORDS}{extension}", stem.trim_end())
}

/// What unlocking a PDF did: the unlocked copy, and the original's new name.
#[cfg_attr(test, derive(Debug))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UnlockedPdf {
    record_id: Uuid,
    original_name: String,
}
redact_debug!(UnlockedPdf);

/// Unlocks a stored PDF with the password the patient typed (#54). The
/// document is opened by the PDF helper (`unlock`, `pdf_unlock::unlock_in_helper`
/// outside tests), never beside the vault keys. The unlocked copy is stored
/// beside the original, in the same records and folders, with its name; the
/// locked original is kept (Ben's D66), renamed. The password is not kept.
fn unlock_pdf(
    store: &VaultStore,
    record_id: Uuid,
    password: &str,
    unlock: impl FnOnce(&[u8], &str) -> pdf_unlock::Outcome,
) -> Result<UnlockedPdf, VaultError> {
    use pdf_unlock::{Outcome, Refusal};
    let record = store
        .snapshot()?
        .records
        .into_iter()
        .find(|record| record.id == record_id)
        .ok_or(VaultError::NotFound)?;
    let mut locked = LimitedBuffer::new(pdf_unlock::MAX_LOCKED_PDF_BYTES);
    let exported = store.read_for_view(record_id, &mut locked);
    if locked.over {
        return Err(VaultError::PdfTooLarge);
    }
    exported?;
    let unlocked = match unlock(&locked.bytes, password) {
        Outcome::Unlocked(unlocked) => unlocked,
        Outcome::Refused(Refusal::NotEncrypted) => return Err(VaultError::PdfNotLocked),
        Outcome::Refused(Refusal::WrongPassword) => return Err(VaultError::PdfWrongPassword),
        Outcome::Refused(Refusal::TooLarge) => return Err(VaultError::PdfTooLarge),
        Outcome::Unavailable => return Err(VaultError::PdfUnlockUnavailable),
        Outcome::NoSandbox => return Err(VaultError::PdfUnlockNoSandbox),
        Outcome::Refused(Refusal::Damaged | Refusal::Unsupported | Refusal::NoSuchPage)
        | Outcome::Failed => return Err(VaultError::PdfUnlockFailed),
    };
    drop(locked);
    let outcome = store.import(
        record.profile_id,
        record.folder_ids,
        vec![ImportSource {
            display_name: record.display_name.clone(),
            reader: Box::new(std::io::Cursor::new(unlocked)),
        }],
        now_ms(),
    )?;
    let Some(&copy) = outcome.imported.first() else {
        return Err(VaultError::PdfAlreadyUnlocked);
    };
    let original_name = locked_original_name(&record.display_name);
    store.rename_record(record_id, &original_name)?;
    Ok(UnlockedPdf {
        record_id: copy,
        original_name,
    })
}

/// A record's file, up to a limit: past it, the export stops and `over` says so.
/// Wiped when dropped.
struct LimitedBuffer {
    bytes: zeroize::Zeroizing<Vec<u8>>,
    limit: usize,
    over: bool,
}

impl LimitedBuffer {
    fn new(limit: usize) -> Self {
        Self {
            bytes: zeroize::Zeroizing::new(Vec::new()),
            limit,
            over: false,
        }
    }
}

impl std::io::Write for LimitedBuffer {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.bytes.len() + data.len() > self.limit {
            self.over = true;
            return Err(std::io::Error::other("the file is over the limit"));
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Finishes an import or export whose picker already closed. The paths the
/// picker returned stay native, under `pick_id`; the renderer never sees them.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PickedImportRequest {
    pick_id: Uuid,
    profile_id: Uuid,
    folder_ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PickedExportRequest {
    pick_id: Uuid,
    record_id: Uuid,
}

struct PickedFiles {
    video_cancelled: bool,
    target: vault::PickedImportTarget,
    paths: Vec<tauri_plugin_fs::FilePath>,
}

/// Paths chosen in native pickers, waiting for the command that uses them.
///
/// A picker is a separate activity on Android, so while it is open the webview
/// is hidden. The renderer must not treat that as the app being backgrounded
/// and lock the vault under the picker, or nothing can ever be imported or
/// exported there. Splitting each operation into a pick and a run lets the
/// renderer tell a picker it opened from a real backgrounding, and lets a
/// manual lock, or the native idle deadline, during the I/O phase still cancel
/// the transfer (an automatic or background lock in the renderer waits for
/// it). Entries are dropped when used, when the vault locks or resets, and
/// after a bounded time.
///
/// A picker can still be open when the vault locks and return afterwards, so
/// each pick records the unlocked session its picker opened in and is refused
/// in any later one. A lock or reset ends a session, and an unlock or create
/// starts a new one. Each pick also records the request it was opened for, and is
/// refused for any other record, profile or folders.
#[derive(Default)]
struct PendingPicks {
    session: AtomicU64,
    imports: PickTable<(ImportRequest, PickedFiles)>,
    exports: PickTable<(Uuid, tauri_plugin_fs::FilePath)>,
    backups: PickTable<tauri_plugin_fs::FilePath>,
    /// A person's export that has been prepared (#360): the person, the choices and the key,
    /// held here so that the key never has to come back from the renderer. Ends at lock.
    profile_exports: PickTable<PendingProfileExport>,
    /// A handover file the patient chose to read (#360), kept for its inspect and its import.
    profile_imports: PickTable<tauri_plugin_fs::FilePath>,
    /// A prepared export with the place the patient chose for it.
    profile_export_picks: PickTable<(PendingProfileExport, tauri_plugin_fs::FilePath)>,
    restores: PickTable<tauri_plugin_fs::FilePath>,
    /// The AI helper's preview tickets (#72, AI-02): one per text read, bound
    /// to the record and the session; gone at lock, when the document is
    /// hidden, when a profile changes, and after one save.
    texts: PickTable<TextTicket>,
    /// Destinations chosen for an anonymized text, apart from the document
    /// copies' so that one is never written where the other was meant.
    text_exports: PickTable<(Uuid, tauri_plugin_fs::FilePath)>,
    /// The AI helper's answers as the runtime gave them (#212), for the
    /// document's save to take: gone once saved, at lock, and when the
    /// document is hidden.
    ai_answers: KeptAnswers,
    /// The picked video being added, if one is: its progress and the patient's Cancel. At most
    /// one at a time (a copy of up to 2 GiB is not run twice at once).
    video_import: Mutex<Option<(Uuid, Arc<vault::VideoImportJob>)>>,
    /// The text of pages the reader was shown (#240), so an explanation kept for a document can
    /// only be of a sentence that document's pages gave: gone at lock and when the document is
    /// hidden.
    shown_pages: ShownPages,
}

/// What a preview ticket remembers about its text read.
#[derive(Clone)]
struct TextTicket {
    record_id: Uuid,
    /// The last page (from 1) the text holds, when pages were left out.
    cut_after_page: Option<u32>,
    /// Pages past the text's caps were left out.
    truncated: bool,
    /// Some page had no text, or was cut or refused.
    pages_missing: bool,
    /// The index (from 0) of the last page the text holds.
    last_index: Option<u32>,
    /// The document's page count, as the text read found it: a summary's last page read after a
    /// gap is the document's own last page only if it is the last of these (E4b).
    page_count: u32,
    /// What the pages said (`pages_digest`): a summary kept for this document must be of them.
    pages_digest: [u8; 32],
}

/// A digest of pages (index and text, in order), to tell that a summary request carries the
/// pages a text read gave, unchanged.
fn pages_digest<'a>(pages: impl IntoIterator<Item = (u32, &'a str)>) -> [u8; 32] {
    use sha2::Digest;
    let mut digest = sha2::Sha256::new();
    for (index, text) in pages {
        digest.update(index.to_le_bytes());
        digest.update((text.len() as u64).to_le_bytes());
        digest.update(text.as_bytes());
    }
    digest.finalize().into()
}

impl TextTicket {
    /// Whether a summary written from this text, having read up to `last_page` (cut there or
    /// not), covers only part of the document.
    fn partial(&self, last_page: u32, last_page_cut: bool) -> bool {
        self.truncated || last_page_cut || self.last_index.is_some_and(|last| last_page < last)
    }
}

/// The text of the pages `vault_view_page` showed, as native read it from the document (#240):
/// what a sentence given to `ai_explain` for a document is checked against. Whitespace is
/// collapsed on both sides, since the page's line breaks and spacing are not the reader's.
/// A page shown again replaces its earlier entry; the oldest go past the caps below, and every
/// entry is bound to the session it was shown in. The texts are the document's (PHI): held
/// zeroizing, so they are overwritten when an entry goes.
#[derive(Default)]
struct ShownPages(Mutex<Vec<ShownPage>>);

struct ShownPage {
    session: u64,
    record_id: Uuid,
    page: u32,
    /// The page's text and its readable text, each with whitespace collapsed.
    texts: [zeroize::Zeroizing<String>; 2],
}

/// Pages kept at most, and bytes of text across them: well above the six pages the reader itself
/// keeps drawn, so a page it shows again from its own cache is still known here.
const MAX_SHOWN_PAGES: usize = 32;
const MAX_SHOWN_BYTES: usize = 8 * 1024 * 1024;

/// `text` with every run of whitespace as one space and none at either end.
fn collapse_whitespace(text: &str) -> zeroize::Zeroizing<String> {
    zeroize::Zeroizing::new(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `text` in lower case, character by character, into a buffer that is overwritten when it goes.
/// Per character, as the reader folds: `str::to_lowercase` reads a Greek capital sigma at the end
/// of a word as a final sigma, which would refuse a term the reader found. The buffer is sized
/// for the longest expansion (one character to three bytes from two), so it never moves.
fn fold_case(text: &str) -> zeroize::Zeroizing<String> {
    let mut folded = zeroize::Zeroizing::new(String::with_capacity(text.len() * 2));
    for char in text.chars() {
        folded.extend(char.to_lowercase());
    }
    folded
}

impl ShownPages {
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<ShownPage>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Notes a page shown in `session`, unless `current()` says that session is over: the check
    /// is made under the same lock as the insert, and a lock's `clear` takes that lock after it
    /// has ended the session, so a page shown during a lock is never remembered after it.
    fn note(
        &self,
        current: &dyn Fn() -> u64,
        session: u64,
        record_id: Uuid,
        page: u32,
        text: &str,
        readable_text: &str,
    ) {
        let texts = [
            collapse_whitespace(text),
            collapse_whitespace(readable_text),
        ];
        let mut list = self.list();
        if current() != session {
            return;
        }
        // Nothing from an earlier session stays, and a page shown again replaces itself.
        list.retain(|held| {
            held.session == session && !(held.record_id == record_id && held.page == page)
        });
        list.push(ShownPage {
            session,
            record_id,
            page,
            texts,
        });
        let size = |held: &ShownPage| held.texts[0].len() + held.texts[1].len();
        while list.len() > MAX_SHOWN_PAGES
            || (list.len() > 1 && list.iter().map(size).sum::<usize>() > MAX_SHOWN_BYTES)
        {
            list.remove(0);
        }
    }

    /// The sentence to keep an explanation of `term` with, or `None` when it must be refused:
    /// `context` with whitespace collapsed (so what is filed is exactly the document's own text),
    /// if it is inside a page shown for `record_id` in `session` and, not being empty, holds the
    /// term (case aside). An empty context says nothing about the document, so it passes.
    fn accept(
        &self,
        session: u64,
        record_id: Uuid,
        term: &str,
        context: &str,
    ) -> Option<zeroize::Zeroizing<String>> {
        let wanted = collapse_whitespace(context);
        if wanted.is_empty() {
            return Some(wanted);
        }
        let term = collapse_whitespace(term);
        if !term.is_empty() && !fold_case(&wanted).contains(fold_case(&term).as_str()) {
            return None;
        }
        self.list()
            .iter()
            .any(|held| {
                held.session == session
                    && held.record_id == record_id
                    && held.texts.iter().any(|text| text.contains(wanted.as_str()))
            })
            .then_some(wanted)
    }

    fn forget_record(&self, record_id: Uuid) {
        self.list().retain(|held| held.record_id != record_id);
    }

    fn clear(&self) {
        self.list().clear();
    }
}

/// The AI helper's answers kept for the document's save (see `PendingPicks::ai_answers`), by
/// the id handed to the reader with each: every answer its own, so asking again never loses
/// an earlier one (Ben, D3: older answers stay in the vault, hidden). Each is bound to its
/// document and to the session it was given in, for the text ticket's time.
#[derive(Default)]
struct KeptAnswers(Mutex<KeptAnswerTable>);

#[derive(Default)]
struct KeptAnswerTable {
    entries: HashMap<Uuid, KeptAnswerEntry>,
    /// Counts answers kept, so the oldest is known even when two share an instant.
    kept: u64,
}

struct KeptAnswerEntry {
    kept_at: Instant,
    order: u64,
    session: u64,
    record_id: Uuid,
    answer: model_runtime::KeptAnswer,
}

/// At most this many answers wait for their save; past it the oldest goes.
const MAX_KEPT_ANSWERS: usize = 64;

impl KeptAnswers {
    fn table(&self) -> std::sync::MutexGuard<'_, KeptAnswerTable> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Keeps `answer` for `record_id`'s save, and gives the id to name it by.
    fn keep(&self, session: u64, record_id: Uuid, answer: model_runtime::KeptAnswer) -> Uuid {
        let mut table = self.table();
        table
            .entries
            .retain(|_, entry| entry.kept_at.elapsed() < TEXT_TICKET_TTL);
        while table.entries.len() >= MAX_KEPT_ANSWERS {
            let Some(oldest) = table
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.order)
                .map(|(id, _)| *id)
            else {
                break;
            };
            table.entries.remove(&oldest);
        }
        table.kept += 1;
        let id = Uuid::new_v4();
        let entry = KeptAnswerEntry {
            kept_at: Instant::now(),
            order: table.kept,
            session,
            record_id,
            answer,
        };
        table.entries.insert(id, entry);
        id
    }

    /// The answer kept under `id` for `record_id`, while it is usable in `session`.
    fn get(&self, id: Uuid, record_id: Uuid, session: u64) -> Option<model_runtime::KeptAnswer> {
        let table = self.table();
        let entry = table.entries.get(&id)?;
        (entry.kept_at.elapsed() < TEXT_TICKET_TTL
            && entry.session == session
            && entry.record_id == record_id)
            .then(|| entry.answer.clone())
    }

    fn forget(&self, id: Uuid) {
        self.table().entries.remove(&id);
    }

    fn clear(&self) {
        self.table().entries.clear();
    }

    fn forget_record(&self, record_id: Uuid) {
        self.table()
            .entries
            .retain(|_, entry| entry.record_id != record_id);
    }
}

// A preview is read at the patient's pace; the automatic lock bounds it too.
const TEXT_TICKET_TTL: Duration = Duration::from_secs(60 * 60);

// Long enough to cover the renderer's round trip after the picker closes, and
// short enough that a stale choice cannot be used much later.
const PICK_TTL: Duration = Duration::from_secs(120);
// A backup to restore is chosen, then its passphrase or recovery key typed,
// then what it replaces confirmed: long enough to read that warning.
const RESTORE_PICK_TTL: Duration = Duration::from_secs(15 * 60);
// What storing a pick prunes by: the longest any kind of pick may live. Each
// kind's own limit is applied when the pick is used.
const LONGEST_PICK_TTL: Duration = TEXT_TICKET_TTL;

/// One kind of pending pick, keyed by the id handed to the renderer.
struct PickTable<T>(Mutex<HashMap<Uuid, PickEntry<T>>>);

/// When the picker returned, the session its picker opened in, and the pick.
type PickEntry<T> = (Instant, u64, T);

impl<T> Default for PickTable<T> {
    fn default() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
}

impl<T> PickTable<T> {
    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, PickEntry<T>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn store(&self, session: u64, value: T) -> Uuid {
        let mut entries = self.entries();
        entries.retain(|_, (picked_at, _, _)| picked_at.elapsed() < LONGEST_PICK_TTL);
        let pick_id = Uuid::new_v4();
        entries.insert(pick_id, (Instant::now(), session, value));
        pick_id
    }

    /// Removes the pick whether or not it is still usable: a stale one, or one
    /// from an earlier session, is never used.
    fn take(&self, pick_id: Uuid, session: u64) -> Option<T> {
        self.take_within(pick_id, session, PICK_TTL)
    }

    fn take_within(&self, pick_id: Uuid, session: u64, ttl: Duration) -> Option<T> {
        let (picked_at, picked_in, value) = self.entries().remove(&pick_id)?;
        (picked_at.elapsed() < ttl && picked_in == session).then_some(value)
    }

    /// The pick, left in place for a later `take_within`.
    fn peek_within(&self, pick_id: Uuid, session: u64, ttl: Duration) -> Option<T>
    where
        T: Clone,
    {
        let entries = self.entries();
        let (picked_at, picked_in, value) = entries.get(&pick_id)?;
        (picked_at.elapsed() < ttl && *picked_in == session).then(|| value.clone())
    }

    fn clear(&self) {
        self.entries().clear();
    }

    fn retain(&self, keep: impl FnMut(&T) -> bool) {
        let mut keep = keep;
        self.entries().retain(|_, (_, _, value)| keep(value));
    }
}

impl PendingPicks {
    fn video_slot(&self) -> std::sync::MutexGuard<'_, Option<(Uuid, Arc<vault::VideoImportJob>)>> {
        self.video_import
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Claim the pick and publish its job together. Cancel can reach the pending
    /// pick or the registered job, including while the provider looks up its name.
    fn start_video_import(
        &self,
        id: Uuid,
        request: &ImportRequest,
    ) -> Result<(PickedFiles, Arc<vault::VideoImportJob>), VaultError> {
        let mut slot = self.video_slot();
        let files = self.take_import(id, request)?;
        if slot.is_some() {
            return Err(VaultError::Invalid);
        }
        let job = vault::VideoImportJob::new();
        if files.video_cancelled {
            job.cancel();
        }
        *slot = Some((id, Arc::clone(&job)));
        Ok((files, job))
    }

    fn cancel_video_import(&self, id: Option<Uuid>) {
        let slot = self.video_slot();
        if let Some((running, job)) = slot.as_ref() {
            if id.is_none_or(|id| id == *running) {
                job.cancel();
                return;
            }
        }
        if let Some(id) = id {
            if let Some((_, _, (_, files))) = self.imports.entries().get_mut(&id) {
                files.video_cancelled = true;
            }
        }
    }

    /// Release the reservation if validation, lookup or the import ends early.
    async fn run_video_import(
        &self,
        id: Uuid,
        request: &ImportRequest,
        lookup: impl std::ops::AsyncFnOnce(&tauri_plugin_fs::FilePath) -> Option<String>,
        run: impl std::ops::AsyncFnOnce(
            tauri_plugin_fs::FilePath,
            vault::PickedImportTarget,
            Option<String>,
            Arc<vault::VideoImportJob>,
        ) -> CommandResult<vault::PickedVideoOutcome>,
    ) -> CommandResult<vault::PickedVideoOutcome> {
        let (mut files, job) = self.start_video_import(id, request)?;
        struct Reservation<'a>(&'a PendingPicks, Uuid);
        impl Drop for Reservation<'_> {
            fn drop(&mut self) {
                if let Some((_, job)) = self.0.video_slot().take_if(|(id, _)| *id == self.1) {
                    job.cancel();
                }
            }
        }
        let _reservation = Reservation(self, id);
        let (Some(path), true) = (files.paths.pop(), files.paths.is_empty()) else {
            return Err(VaultError::ImportBatchLimit.into());
        };
        if job.is_cancelled() {
            return Ok(vault::PickedVideoOutcome::Cancelled);
        }
        let name = lookup(&path).await;
        if job.is_cancelled() {
            return Ok(vault::PickedVideoOutcome::Cancelled);
        }
        run(path, files.target, name, job).await
    }

    /// Issues a preview ticket for a text read; any earlier ticket for the
    /// same record ends.
    fn store_text(&self, session: u64, ticket: TextTicket) -> Uuid {
        let record_id = ticket.record_id;
        self.texts.retain(|held| held.record_id != record_id);
        self.texts.store(session, ticket)
    }

    /// The ticket, left in place: valid for this session and record.
    fn peek_text(&self, ticket: Uuid, record_id: Uuid) -> Result<TextTicket, VaultError> {
        let held = self
            .texts
            .peek_within(ticket, self.session(), TEXT_TICKET_TTL)
            .ok_or(VaultError::NotFound)?;
        if held.record_id != record_id {
            return Err(VaultError::Invalid);
        }
        Ok(held)
    }

    /// Ends the ticket: one save, or a preview closed.
    fn take_text(&self, ticket: Uuid, record_id: Uuid) -> Result<TextTicket, VaultError> {
        let held = self
            .texts
            .take_within(ticket, self.session(), TEXT_TICKET_TTL)
            .ok_or(VaultError::NotFound)?;
        if held.record_id != record_id {
            return Err(VaultError::Invalid);
        }
        Ok(held)
    }

    /// Keeps an AI answer for its document's save (#212), from a request that started in
    /// `session` (one started before a lock is never usable), and gives its id.
    fn keep_ai_answer(
        &self,
        session: u64,
        record_id: Uuid,
        answer: model_runtime::KeptAnswer,
    ) -> Uuid {
        self.ai_answers.keep(session, record_id, answer)
    }

    /// The AI answer kept under `kept_id` for this document, if it is still usable: given in
    /// this session, within the text ticket's time, and not yet in the vault.
    fn kept_ai_answer(&self, kept_id: Uuid, record_id: Uuid) -> Option<model_runtime::KeptAnswer> {
        self.ai_answers.get(kept_id, record_id, self.session())
    }

    /// The answer is in the vault now.
    fn forget_ai_answer(&self, kept_id: Uuid) {
        self.ai_answers.forget(kept_id);
    }

    /// The reader was shown this page of `record_id` in `session` (#240): not remembered if the
    /// vault has locked since.
    fn note_shown_page(&self, session: u64, record_id: Uuid, page: u32, shown: &ViewedPage) {
        self.shown_pages.note(
            &|| self.session(),
            session,
            record_id,
            page,
            &shown.text,
            &shown.readable_text,
        );
    }

    /// The sentence an explanation of `term` for `record_id` is kept with (collapsed), if it is
    /// from pages shown for that document in `session` (#240).
    fn explain_context(
        &self,
        session: u64,
        record_id: Uuid,
        term: &str,
        context: &str,
    ) -> Option<zeroize::Zeroizing<String>> {
        self.shown_pages.accept(session, record_id, term, context)
    }

    /// The document was hidden: its tickets end, and its kept answers.
    fn forget_texts_for(&self, record_id: Uuid) {
        self.shown_pages.forget_record(record_id);
        self.ai_answers.forget_record(record_id);
        self.texts.retain(|held| held.record_id != record_id);
    }

    /// A profile's name or details changed: every ticket ends, since the
    /// re-check's identifiers changed.
    fn clear_texts(&self) {
        self.texts.clear();
    }

    fn store_text_export(
        &self,
        session: u64,
        record_id: Uuid,
        destination: tauri_plugin_fs::FilePath,
    ) -> Uuid {
        self.text_exports.store(session, (record_id, destination))
    }

    fn take_text_export(
        &self,
        pick_id: Uuid,
        record_id: Uuid,
    ) -> Result<tauri_plugin_fs::FilePath, VaultError> {
        let (picked_for, destination) = self
            .text_exports
            .take(pick_id, self.session())
            .ok_or(VaultError::NotFound)?;
        if picked_for != record_id {
            return Err(VaultError::Invalid);
        }
        Ok(destination)
    }

    /// The current unlocked session. Read it before opening a picker.
    fn session(&self) -> u64 {
        self.session.load(Ordering::SeqCst)
    }

    fn store_import(
        &self,
        session: u64,
        request: ImportRequest,
        target: vault::PickedImportTarget,
        paths: Vec<tauri_plugin_fs::FilePath>,
    ) -> Uuid {
        self.imports.store(
            session,
            (
                request,
                PickedFiles {
                    target,
                    paths,
                    video_cancelled: false,
                },
            ),
        )
    }

    /// A pick is gone when it was used, expired, or cleared by a lock while the
    /// picker was open. None of those is a mistake in the request.
    fn take_import(
        &self,
        pick_id: Uuid,
        request: &ImportRequest,
    ) -> Result<PickedFiles, VaultError> {
        let (picked_for, files) = self
            .imports
            .take(pick_id, self.session())
            .ok_or(VaultError::NotFound)?;
        if picked_for != *request {
            return Err(VaultError::Invalid);
        }
        Ok(files)
    }

    fn store_export(
        &self,
        session: u64,
        record_id: Uuid,
        destination: tauri_plugin_fs::FilePath,
    ) -> Uuid {
        self.exports.store(session, (record_id, destination))
    }

    fn take_export(
        &self,
        pick_id: Uuid,
        record_id: Uuid,
    ) -> Result<tauri_plugin_fs::FilePath, VaultError> {
        let (picked_for, destination) = self
            .exports
            .take(pick_id, self.session())
            .ok_or(VaultError::NotFound)?;
        if picked_for != record_id {
            return Err(VaultError::Invalid);
        }
        Ok(destination)
    }

    /// Ends the session first, so that a picker returning during the clear
    /// stores a pick that can no longer be used.
    fn clear(&self) {
        {
            let mut slot = self.video_slot();
            self.session.fetch_add(1, Ordering::SeqCst);
            if let Some((_, job)) = slot.take() {
                job.cancel();
            }
            self.imports.clear();
        }
        self.exports.clear();
        self.backups.clear();
        self.profile_exports.clear();
        self.profile_imports.clear();
        self.profile_export_picks.clear();
        self.restores.clear();
        self.texts.clear();
        self.text_exports.clear();
        self.ai_answers.clear();
        self.shown_pages.clear();
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecordIdRequest {
    record_id: Uuid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MarkSeenRequest {
    record_ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileIdRequest {
    profile_id: Uuid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FolderIdRequest {
    folder_id: Uuid,
}

/// An AI answer to keep with a document (#72): its document and the id `ai_summarize` /
/// `ai_explain` kept it under, and for a summary the reader's place for each sentence. The
/// words, the model, the tool, the language and the flags are never page code's.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SaveAiResultRequest {
    record_id: Uuid,
    kept_id: Uuid,
    #[serde(default, deserialize_with = "summary_contract::deserialize_sources")]
    sources: Option<Vec<Option<model_runtime::SourceSpan>>>,
}

/// An AI answer as the reader gets it, with the id it was kept under for its document's save
/// when the request named the document.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AiAnswer<T> {
    #[serde(flatten)]
    answer: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    kept_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AiResultRequest {
    record_id: Uuid,
    result_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetRequest {
    confirmation: String,
    /// The username of the vault to set aside, typed on the unlock screen (#489). Required: an
    /// empty or missing one is refused (#722).
    #[serde(default)]
    name: String,
}

fn current_runtime_info() -> RuntimeInfo {
    RuntimeInfo {
        platform: std::env::consts::OS.to_owned(),
        architecture: std::env::consts::ARCH.to_owned(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        message: "Hello from the Tauri Rust boundary".to_owned(),
        speed_test: cfg!(debug_assertions),
        test_data_home: data_home::override_in_use(),
        build_type: BUILD_TYPE,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

/// Name recorded for an imported file. Desktop pickers return a path, whose
/// final component the vault keeps. Mobile pickers return a URL: its final
/// segment is percent-encoded, and for Android document providers it is a
/// document id that either embeds the storage path ("primary:Documents/labs.pdf")
/// or is opaque ("msf:31").
/// The name given to a picked document whose Android id holds no file name.
const IMPORTED_DOCUMENT_NAME: &str = "Imported document.pdf";

/// What a picked file is called before any stand-in is chosen: a desktop path as it is, a file
/// URL's decoded final segment, and for an Android document the tail of its id
/// ("primary:Movies/clip.mp4" gives "clip.mp4"; an opaque id such as "msf:31" gives "31").
/// Only the first colon of a document id separates the root from the path; a later one belongs
/// to the file name ("primary:Documents/Scan 10:30.pdf").
fn picked_name_tail(path: &tauri_plugin_fs::FilePath) -> String {
    let tauri_plugin_fs::FilePath::Url(url) = path else {
        return path.to_string();
    };
    let segment = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default();
    let decoded = percent_encoding::percent_decode_str(segment).decode_utf8_lossy();
    if url.scheme() != "content" {
        // A file URL's final segment is the file name itself. It may hold a
        // colon ("Scan 10:30.pdf") and need not have an extension.
        return decoded.into_owned();
    }
    let path = decoded.split_once(':').map_or(&*decoded, |(_, path)| path);
    path.rsplit('/').next().unwrap_or_default().to_owned()
}

/// The longest display name an Android provider is believed (characters). A longer one is
/// not used: the id's own tail is, as before.
const MAX_PROVIDED_NAME_CHARS: usize = 255;

/// The name a pick is routed and stored under: the one the document provider reported
/// (`OpenableColumns.DISPLAY_NAME`) when it is a plain file name, otherwise the tail of the id
/// (`picked_name_tail`). An opaque Android id (`msf:31`) says nothing about the file, while the
/// provider's name ("clip.mp4") does. The provider's name is another app's text, so it is used
/// only when it is one path-free line with a stem and an extension, of a bounded length; anything
/// else is as if the provider had given none. "Plain" is the vault's own rule for what a stored
/// name keeps: no character `vault::is_hidden_name_char` names (controls, zero-width and direction
/// characters, line and paragraph separators, the word joiner, the byte order mark), the same
/// predicate `sanitize_basename` drops, so nothing the routing accepts is later changed by the store.
fn routing_name(tail: &str, provided: Option<&str>) -> String {
    let usable = provided.map(str::trim).filter(|name| {
        has_stem_and_extension(name)
            && name.chars().count() <= MAX_PROVIDED_NAME_CHARS
            && !name
                .chars()
                .any(|c| vault::is_hidden_name_char(c) || c == '/' || c == '\\')
    });
    usable.unwrap_or(tail).to_owned()
}

/// Whether `name` ends in `.extension` after a stem (`clip.mp4`, not `31`, `.pdf` or `name.`). A
/// tail of an Android document id that does not is **opaque** (`msf:31`): it says nothing about the
/// file, so only then is the provider asked what it calls it.
fn has_stem_and_extension(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && !extension.is_empty())
}

/// How long one file's provider is given to say its name (Android). Asking only reads a column,
/// but a provider backed by a cloud service may fetch first.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const PROVIDER_NAME_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// How long a whole pick may spend asking providers, however many files it holds: a slow provider
/// is given at most this much in all, not 3 seconds for each of up to 100 files. Once it is spent
/// the rest are not asked and keep the tail of their ids, as if the provider had given no name.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const PROVIDER_NAMES_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);

/// Asks for the names of the files `askable` says to ask about, one after another, within ONE
/// time budget: each question gets at most `each`, and at most what is left of `budget`; when
/// nothing is left a file is not asked. An unanswered, late or refused question is `None`. The
/// asking itself is `ask` (the Android plugin call), so the rule is the same, and testable, on
/// every platform.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
async fn ask_names_within<F, Fut>(
    count: usize,
    askable: impl Fn(usize) -> bool,
    budget: std::time::Duration,
    each: std::time::Duration,
    mut ask: F,
) -> Vec<Option<String>>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = Option<String>>,
{
    let deadline = std::time::Instant::now() + budget;
    let mut names = Vec::with_capacity(count);
    for index in 0..count {
        if !askable(index) {
            names.push(None);
            continue;
        }
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            names.push(None);
            continue;
        }
        names.push(
            tokio::time::timeout(left.min(each), ask(index))
                .await
                .ok()
                .flatten(),
        );
    }
    names
}

/// What each picked file's provider calls it. Only an Android `content://` pick is asked
/// (`ContentResolver`, through the plugin); every other pick, and any answer that is missing or
/// fails, is `None`, which `routing_name` treats as "use the tail of the id".
async fn provider_display_names(
    _app: &tauri::AppHandle,
    paths: &[tauri_plugin_fs::FilePath],
) -> Vec<Option<String>> {
    #[cfg(target_os = "android")]
    {
        // Only an opaque `content://` id is asked (a tail that already names a file needs no
        // question), and the whole pick shares one time budget.
        let tails: Vec<String> = paths.iter().map(picked_name_tail).collect();
        let urls: Vec<Option<String>> = paths
            .iter()
            .map(|path| match path {
                tauri_plugin_fs::FilePath::Url(url) if url.scheme() == "content" => {
                    Some(url.as_str().to_owned())
                }
                _ => None,
            })
            .collect();
        ask_names_within(
            paths.len(),
            |index| urls[index].is_some() && !has_stem_and_extension(&tails[index]),
            PROVIDER_NAMES_BUDGET,
            PROVIDER_NAME_TIMEOUT,
            |index| {
                let url = urls[index].clone().unwrap_or_default();
                async move { tauri_plugin_android_pdf::display_name(_app, &url).await }
            },
        )
        .await
    }
    #[cfg(not(target_os = "android"))]
    {
        vec![None; paths.len()]
    }
}

fn import_display_name(path: &tauri_plugin_fs::FilePath, provided: Option<&str>) -> String {
    let name = routing_name(&picked_name_tail(path), provided);
    if !matches!(path, tauri_plugin_fs::FilePath::Url(url) if url.scheme() == "content") {
        return name;
    }
    // The picker offers only PDFs and pictures, so a tail that does not end in
    // ".pdf", ".jpg", ".jpeg" or ".png" is part of an opaque id rather than a name. The fallback keeps the extension
    // so that an export still suggests a file the platform can open.
    let name = name.as_str();
    let is_file_name = name.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && ["pdf", "jpg", "jpeg", "png"]
                .iter()
                .any(|accepted| extension.eq_ignore_ascii_case(accepted))
    });
    if is_file_name {
        name.to_owned()
    } else {
        IMPORTED_DOCUMENT_NAME.to_owned()
    }
}

/// The name given to a picked video whose Android id holds no file name.
const IMPORTED_VIDEO_NAME: &str = "Imported video.mp4";

/// Name recorded for an imported video: the name it came with, or for an Android document id that
/// holds none (`msf:31`) a stand-in that says what it is. `import_display_name` would call it
/// "Imported document.pdf", which a video must never be named.
fn video_import_display_name(path: &tauri_plugin_fs::FilePath, provided: Option<&str>) -> String {
    let name = routing_name(&picked_name_tail(path), provided);
    let content = matches!(path, tauri_plugin_fs::FilePath::Url(url) if url.scheme() == "content");
    if content && !is_video_name(&name) {
        IMPORTED_VIDEO_NAME.to_owned()
    } else {
        name
    }
}

/// The name an imported picture is stored under: the name it came with when that already ends
/// the way its kind does (`.jpg` or `.jpeg` for a JPEG, `.png` for a PNG), otherwise with the
/// suffix of what it is added, so the stored name always describes the stored bytes (a rename
/// keeps it that way, `rename_document`). The stand-in name an opaque Android document id gets
/// (`Imported document.pdf`) is replaced, so that a picture is never named as a PDF.
fn picture_import_name(name: String, kind: Option<photo::PictureKind>) -> String {
    let Some(kind) = kind else {
        return name;
    };
    if kind.names(&name) {
        return name;
    }
    if name == IMPORTED_DOCUMENT_NAME {
        return format!("Imported picture{}", kind.extension());
    }
    format!("{name}{}", kind.extension())
}

#[tauri::command]
fn runtime_info() -> RuntimeInfo {
    current_runtime_info()
}

/// The sound outputs the microphone test's speaker list shows where the web view cannot route sound
/// itself (WKWebView on a Mac, #636 follow-up): a Mac's outputs, and none on any other platform (the
/// page routes sound itself there, or cannot). Memory only; no output name is logged.
#[tauri::command]
async fn audio_outputs() -> CommandResult<Vec<audio_output::AudioOutput>> {
    tauri::async_runtime::spawn_blocking(|| {
        audio_output::list_outputs(&audio_output::PlatformOutputs)
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Plays the microphone test's recorded clip once on the output the patient chose, and returns when
/// it ended, was stopped (`audio_stop_clip`) or failed. The clip arrives as PCM in the argument and
/// is dropped when this returns: it is never written anywhere. Any failure answers the same way,
/// because the page says only that the test did not work.
#[tauri::command]
async fn audio_play_clip(request: audio_output::PlayClipRequest) -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        audio_output::play_clip(&audio_output::PlatformOutputs, &request)
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Ends the clip that is playing now, if there is one: the test's Stop, a closed dialog.
#[tauri::command]
fn audio_stop_clip() {
    audio_output::stop_clip();
}

/// The models the row shows: name, size, licence, notices, and where to get
/// the file (text only; nothing is opened). Only the listed entries: a backup
/// that is not listed is still accepted by "Add a model file…".
#[tauri::command]
fn ai_model_catalog() -> Vec<local_model::Accepted> {
    local_model::listed(local_model::CATALOG)
}

/// Whether the AI helper (#72) has a model on this computer, and if not,
/// why: not installed, this computer cannot run it, or the file is damaged.
#[tauri::command]
fn ai_model_status(models: State<'_, Arc<local_model::Store>>) -> local_model::ModelStatus {
    match models.status(&local_model::Here) {
        // Once the helper has made this model's context, the reader's question reads from it,
        // as the settings do (model limits).
        local_model::ModelStatus::Installed {
            model,
            capacity: Some(capacity),
        } => {
            // The one place cards are read from (this run's, else the saved one), as the start
            // and the settings read them.
            let card = models.stored_card(&model.sha256);
            local_model::ModelStatus::Installed {
                capacity: Some(model_limits::confirmed_capacity(capacity, card.as_ref())),
                model,
            }
        }
        status => status,
    }
}

/// Every model the app offers, and any other accepted one on this computer, with its state,
/// whether it was added from a file, and whether it is the one in use (#276).
#[tauri::command]
fn ai_models(models: State<'_, Arc<local_model::Store>>) -> Vec<local_model::ModelRow> {
    models.models()
}

/// Each model's limits, for the AI helper settings (model limits): how much of a document it
/// reads at a time, the file's size, and the free memory a start needs (today's rule, or the card's
/// formula when that is more). Once the helper has run a model (in this run of the app or an
/// earlier one of this build, whose card is saved), its room follows the context the helper made,
/// and the file's own claims (trained context, parameters) are given as such. Nothing here reads
/// the model file: the helper's checked card does (`model_limits`).
#[tauri::command]
fn ai_model_limits(models: State<'_, Arc<local_model::Store>>) -> Vec<model_limits::ModelLimits> {
    models
        .models()
        .into_iter()
        .map(|row| {
            let card = models.stored_card(row.model.sha256);
            model_limits::limits(
                row.index,
                &row.model,
                card.as_ref(),
                model_runtime::needed_bytes(row.model.size_bytes),
            )
        })
        .collect()
}

/// Which catalog entry a model command is about (`ai_models`' `index`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelIndexRequest {
    index: usize,
}

/// Makes an installed model the one in use (#276). The helper holding the old one ends first,
/// as at a lock, so an answer being written stops; the choice is kept on this computer,
/// outside the vault. Returns the status of the model now in use.
#[tauri::command]
async fn ai_model_use(
    store: State<'_, StoreHandle>,
    models: State<'_, Arc<local_model::Store>>,
    request: ModelIndexRequest,
) -> Result<local_model::ModelStatus, ModelFailure> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    let models = Arc::clone(models.inner());
    tauri::async_runtime::spawn_blocking(move || {
        models.use_model(request.index)?;
        Ok(models.status(&local_model::Here))
    })
    .await
    .map_err(|_| local_model::ModelError::Storage)?
}

/// Loads the model in use once, right after the patient picks it or its download or file is
/// added (D218), to say now whether it runs on this computer; it is stopped again at once.
/// Only for the row in use and only while the vault is unlocked; otherwise, and while an answer
/// is asked or written, nothing is loaded (`skipped`).
#[tauri::command]
async fn ai_model_check(
    store: State<'_, StoreHandle>,
    models: State<'_, Arc<local_model::Store>>,
    request: ModelIndexRequest,
) -> Result<model_runtime::LoadCheck, ModelFailure> {
    let store = store.pin();
    use model_runtime::LoadCheck;
    if !cfg!(desktop) {
        return Ok(LoadCheck::Skipped);
    }
    let runtime = model_runtime::app();
    // The claim first: a lock after this point ends the check rather than loading while locked.
    let Some(claim) = runtime.load_check_claim() else {
        return Ok(LoadCheck::Skipped);
    };
    let in_use = models
        .models()
        .iter()
        .any(|row| row.index == request.index && row.in_use);
    if !in_use || store.answer_origin().is_none() {
        return Ok(LoadCheck::Skipped);
    }
    Ok(
        tauri::async_runtime::spawn_blocking(move || runtime.check_load(claim))
            .await
            .unwrap_or(LoadCheck::Skipped),
    )
}

/// Why adding or removing a model was refused, as a word for the renderer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelFailure {
    code: &'static str,
    /// For `unsupported`: ram, cpu or platform.
    reason: Option<local_model::Unsupported>,
}

impl From<local_model::ModelError> for ModelFailure {
    fn from(error: local_model::ModelError) -> Self {
        Self {
            code: error.code(),
            reason: match error {
                local_model::ModelError::Unsupported(reason) => Some(reason),
                _ => None,
            },
        }
    }
}

/// A model command refused for the vault's state (#679): `locked`, or as a storage failure.
impl From<VaultError> for ModelFailure {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Locked => Self {
                code: "locked",
                reason: None,
            },
            _ => local_model::ModelError::Storage.into(),
        }
    }
}

#[derive(Clone, Serialize)]
struct ModelAddProgress {
    done: u64,
    total: u64,
    /// Catalog row for a download; picked-file checks stay global.
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
}

/// The model add or download running now, and how far it is (#275). A row
/// that opens again while one runs asks for it (`ai_model_add_active`): it
/// did not hear the progress sent while it was away.
#[derive(Default)]
struct ModelAddActive {
    now: Mutex<Option<ModelAddNow>>,
    // Store operations release their lock before the command reports completion.
    // Keep the next command out until that completion has been emitted too.
    admission: Mutex<()>,
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ModelAddNow {
    /// `download` for a catalog model's download and its check; `check`
    /// for a picked file's.
    kind: &'static str,
    done: u64,
    total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
}

impl ModelAddActive {
    fn get(&self) -> Option<ModelAddNow> {
        *self.now.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn set(&self, now: Option<ModelAddNow>) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) = now;
    }

    /// Called inside the blocking worker: no admission guard crosses an await.
    /// Both progress cleanup and completion emission belong to this admission.
    fn run(
        &self,
        kind: &'static str,
        work: impl FnOnce(&mut ModelAddReport<'_>) -> ModelAddOutcome,
        ended: impl FnOnce(&ModelAddOutcome),
    ) -> ModelAddOutcome {
        let _admission = match self.admission.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return ModelAddOutcome::of(local_model::ModelError::Busy);
            }
        };
        let mut report = ModelAddReport::new(self, kind);
        let outcome = work(&mut report);
        let reported = report.reported;
        drop(report);
        if reported {
            ended(&outcome);
        }
        outcome
    }
}

/// One add's report into `ModelAddActive`. Only a run that has reported
/// progress clears it when it ends, so a click refused as busy never touches
/// the run in progress.
struct ModelAddReport<'a> {
    active: &'a ModelAddActive,
    kind: &'static str,
    index: Option<usize>,
    reported: bool,
}

impl<'a> ModelAddReport<'a> {
    fn new(active: &'a ModelAddActive, kind: &'static str) -> Self {
        Self {
            active,
            kind,
            index: None,
            reported: false,
        }
    }
    fn progress(&mut self, done: u64, total: u64) {
        self.reported = true;
        self.active.set(Some(ModelAddNow {
            kind: self.kind,
            done,
            total,
            index: self.index,
        }));
    }
}

impl Drop for ModelAddReport<'_> {
    fn drop(&mut self) {
        if self.reported {
            self.active.set(None);
        }
    }
}

/// The model add or download running now, if any, and how far it is
/// (#275), for a row that opens while one runs.
#[tauri::command]
fn ai_model_add_active(active: State<'_, Arc<ModelAddActive>>) -> Option<ModelAddNow> {
    active.get()
}

/// How an add ended, always as a value: `outcome` is `added` (with the new
/// `status`), `cancelled`, or the refusal's code (`notListed`, `tooBig`,
/// `incomplete`, `wrongHash`, `noDisk`, `unreadable`, `storage`,
/// `unsupported` with `reason`, `busy`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelAddOutcome {
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<local_model::ModelStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<local_model::Unsupported>,
}

impl ModelAddOutcome {
    fn of(error: local_model::ModelError) -> Self {
        let failure = ModelFailure::from(error);
        Self {
            outcome: failure.code,
            status: None,
            reason: failure.reason,
        }
    }
}

/// Opens the system file picker for a model file (GGUF) and adds what is
/// picked: size checked first, then streamed through SHA-256 into the models
/// folder and kept only when the hash matches. The page never sees a path.
/// `None` when the patient cancelled the picker. Emits
/// `ai-model-add-progress` as it goes; `ai_model_add_cancel` stops it.
#[tauri::command]
async fn ai_model_add_picked(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    models: State<'_, Arc<local_model::Store>>,
    active: State<'_, Arc<ModelAddActive>>,
    locale: Option<UiLocale>,
) -> CommandResult<ModelAddOutcome> {
    let store = store.pin();
    use tauri::Emitter;
    let filter = locale
        .unwrap_or_default()
        .text(MessageId::NativeFilterModels)?;
    let _open = ActivityHold::new(store.idle());
    let picker = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let dialog = file_dialog(&picker);
        #[cfg(desktop)]
        let dialog = dialog.add_filter(&filter, &["gguf"]);
        #[cfg(not(desktop))]
        let _ = &filter;
        dialog.blocking_pick_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    let outcome = |outcome| ModelAddOutcome {
        outcome,
        status: None,
        reason: None,
    };
    let Some(picked) = picked else {
        return Ok(outcome("cancelled"));
    };
    let Ok(source) = picked.into_path() else {
        return Ok(ModelAddOutcome::of(local_model::ModelError::Unreadable));
    };
    let models = Arc::clone(models.inner());
    let active = Arc::clone(active.inner());
    tauri::async_runtime::spawn_blocking(move || {
        active.run(
            "check",
            |report| {
                // About every 8 MiB, and at the start and the end.
                let mut shown = u64::MAX;
                let result = models.add(&source, &local_model::Here, |done, total| {
                    let step = done / (8 * 1024 * 1024);
                    if done == 0 || done == total || step != shown {
                        shown = step;
                        report.progress(done, total);
                        let _ = app.emit(
                            "ai-model-add-progress",
                            ModelAddProgress {
                                done,
                                total,
                                index: None,
                            },
                        );
                    }
                });
                match result {
                    Ok(_) => ModelAddOutcome {
                        outcome: "added",
                        status: Some(models.status(&local_model::Here)),
                        reason: None,
                    },
                    Err(error) => ModelAddOutcome::of(error),
                }
            },
            |ended| {
                // For a row that opened again meanwhile: how this run ended.
                let _ = app.emit("ai-model-add-ended", ended);
            },
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Downloads a model (catalog entry `index`; the default, the first, without one) from its
/// pinned address, only because the patient clicked. Native code makes the request
/// and nothing about the patient or a document is sent. The same checks as
/// a picked file; the same progress event and `ai_model_add_cancel`. Returns
/// the same outcomes, plus `network` and `unavailable`.
#[tauri::command]
async fn ai_model_download(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    models: State<'_, Arc<local_model::Store>>,
    active: State<'_, Arc<ModelAddActive>>,
    request: Option<ModelIndexRequest>,
) -> CommandResult<ModelAddOutcome> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    let index = request.map_or(0, |request| request.index);
    use tauri::Emitter;
    let _open = ActivityHold::new(store.idle());
    let models = Arc::clone(models.inner());
    let active = Arc::clone(active.inner());
    tauri::async_runtime::spawn_blocking(move || {
        active.run(
            "download",
            |report| {
                report.index = Some(index);
                let mut shown = u64::MAX;
                let result = models.download(
                    index,
                    &model_download::Https,
                    &local_model::Here,
                    |done, total| {
                        let step = done / (8 * 1024 * 1024);
                        if done == 0 || done == total || step != shown {
                            shown = step;
                            report.progress(done, total);
                            let _ = app.emit(
                                "ai-model-add-progress",
                                ModelAddProgress {
                                    done,
                                    total,
                                    index: Some(index),
                                },
                            );
                        }
                    },
                );
                match result {
                    Ok(_) => ModelAddOutcome {
                        outcome: "added",
                        status: Some(models.status(&local_model::Here)),
                        reason: None,
                    },
                    Err(error) => ModelAddOutcome::of(error),
                }
            },
            |ended| {
                // For a row that opened again meanwhile: how this run ended.
                let _ = app.emit("ai-model-add-ended", ended);
            },
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Stops the add in progress; it ends with the failure `cancelled` and
/// leaves nothing in the models folder.
#[tauri::command]
fn ai_model_add_cancel(models: State<'_, Arc<local_model::Store>>) {
    models.cancel_add();
}

/// Deletes a model (catalog entry `index`; the one in use without one) and its half-copied
/// file. The folder holds nothing of the patient's, so nothing else is kept. When it was the
/// one in use, In use moves to another installed model, or to none.
#[tauri::command]
async fn ai_model_remove(
    store: State<'_, StoreHandle>,
    models: State<'_, Arc<local_model::Store>>,
    request: Option<ModelIndexRequest>,
) -> Result<local_model::ModelStatus, ModelFailure> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    let models = Arc::clone(models.inner());
    tauri::async_runtime::spawn_blocking(move || {
        models.remove(request.map(|request| request.index))?;
        Ok(models.status(&local_model::Here))
    })
    .await
    .map_err(|_| local_model::ModelError::Storage)?
}

/// A summary of a document's pages in plain words, from the model on this computer (#72): its
/// helper starts on first use and stays while the vault is unlocked. A newer request, a
/// cancel or a lock ends this one. Computers only.
///
/// With the document and its text ticket (`vault_document_text`), the answer is also kept
/// natively for that document's save (#212): the ticket must be current, for that document,
/// and the pages must be the ones that text read gave, unchanged.
#[tauri::command]
async fn ai_summarize(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    mut request: model_runtime::SummarizeRequest,
    answer_id: Uuid,
) -> CommandResult<AiAnswer<model_runtime::SummaryResult>> {
    let store = store.pin();
    // Capture the actual unlocked session before validation can yield.
    let origin = store
        .answer_origin()
        .ok_or_else(|| ai_error(model_runtime::AiError::Cancelled))?;
    let session = picks.session();
    let kept_for = match (request.record_id, request.ticket) {
        (Some(record_id), Some(ticket)) => {
            let text = picks.peek_text(ticket, record_id)?;
            // Kept for the document only as a summary of what its text read gave.
            let sent = pages_digest(
                request
                    .pages
                    .iter()
                    .map(|page| (page.index, page.text.as_str())),
            );
            if sent != text.pages_digest {
                return Err(ai_error(model_runtime::AiError::Failed));
            }
            // The text read's own page count, not the renderer's (E4b).
            request.page_count = Some(text.page_count);
            Some((record_id, text))
        }
        (None, None) => None,
        _ => return Err(ai_error(model_runtime::AiError::Failed)),
    };
    let sent_page_indices: Vec<_> = request.pages.iter().map(|page| page.index).collect();
    let lang = request.lang.clone();
    let mut report = report_progress(app.clone(), answer_id);
    let result = run_ai(
        store.arc(),
        origin,
        announce_answer(app, answer_id),
        move |runtime, ticket, watch| runtime.summarize_for(ticket, request, watch, &mut report),
    )
    .await?;
    let read_pages =
        model_runtime::summary_read_pages(&sent_page_indices, result.last_page, result.tail_page)
            .ok_or_else(|| ai_error(model_runtime::AiError::Failed))?;
    summary_contract::reserve(
        result
            .sentences
            .iter()
            .map(|s| (s.text.as_str(), s.quote.as_str())),
        &result.model.name,
        &result.model.sha256,
        &lang,
    )
    .map_err(summary_error)?;
    let kept_id = kept_for.map(|(record_id, text)| {
        picks.keep_ai_answer(
            session,
            record_id,
            model_runtime::KeptAnswer::Summary {
                sentences: result.sentences.clone(),
                // As the reader says it: by its number from 1, 0 when no page was read.
                last_page: if text.last_index.is_some() {
                    result.last_page + 1
                } else {
                    0
                },
                read_pages,
                partial: text.partial(result.last_page, result.last_page_cut),
                pages_missing: text.pages_missing,
                model: result.model.clone(),
                lang,
                created_at: now_ms(),
            },
        )
    });
    Ok(AiAnswer {
        answer: result,
        kept_id,
    })
}

/// The speed check (#305 PR 4): how fast the AI helper reads and writes on this computer, from one
/// short fixed FAKE request, started only by the patient. It takes the same single answer slot and
/// the unlocked session's hold as any answer (so it cannot run while locked or beside another
/// answer), a lock or `ai_cancel` stops it, and its threads are the app's own (never more than the
/// computer's CPUs). The result is kept per model, build and thread count.
#[tauri::command]
async fn ai_speed_check(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    models: State<'_, Arc<local_model::Store>>,
    answer_id: Uuid,
) -> CommandResult<speed_check::Speed> {
    let store = store.pin();
    let origin = store
        .answer_origin()
        .ok_or_else(|| ai_error(model_runtime::AiError::Cancelled))?;
    let sha256 = models
        .in_use_sha256()
        .ok_or_else(|| ai_error(model_runtime::AiError::NotInstalled))?;
    let stats = run_ai(
        store.arc(),
        origin,
        announce_answer(app, answer_id),
        move |runtime, ticket, watch| runtime.speed_check_for(ticket, watch),
    )
    .await?;
    let Some(speed) = speed_check::measure(&stats) else {
        return Err(PublicError {
            code: "aiSpeedUnmeasured",
            message_key: "ai.speed.failed",
            record_id: None,
            note_key: None,
            retry_after_ms: None,
            memory: None,
        });
    };
    // Kept only under the thread count it was read on: a check whose helper ran on another count
    // than the app's own now (it changed since the helper started) is no measurement for this key.
    if !speed_check::read_on(&stats, speed_threads()) {
        return Err(PublicError {
            code: "aiSpeedUnmeasured",
            message_key: "ai.speed.failed",
            record_id: None,
            note_key: None,
            retry_after_ms: None,
            memory: None,
        });
    }
    if !keep_speed(&models, sha256, speed, now_ms()) {
        return Err(ai_error(model_runtime::AiError::Storage));
    }
    Ok(speed)
}

/// The thread count a speed is kept and found under: the app's own (`model_runtime::threads`),
/// which is the count the helper reads a prompt on (`Stats::batch_threads`), never the answer's
/// own count (a fixed few, at most 3). One key for the check that saves it and the question that
/// reads it.
fn speed_threads() -> u32 {
    model_runtime::threads()
}

fn keep_speed(
    models: &local_model::Store,
    sha256: &str,
    speed: speed_check::Speed,
    at_ms: u64,
) -> bool {
    models.save_speed(sha256, speed_threads(), speed, at_ms)
}

fn recorded_speed(models: &local_model::Store) -> Option<speed_check::Speed> {
    recorded_speed_for(models, models.in_use_sha256()?)
}

fn recorded_speed_for(models: &local_model::Store, sha256: &str) -> Option<speed_check::Speed> {
    models.speed_for(sha256, speed_threads())
}

/// What was measured for the model in use on this computer, for the reader's "about N minutes"
/// and the settings: nothing until the patient has run the check.
#[tauri::command]
fn ai_model_speed(models: State<'_, Arc<local_model::Store>>) -> Option<speed_check::Speed> {
    recorded_speed(&models)
}

/// What a term means in its sentence, from the model on this computer (#72). With the
/// document, which must be a readable PDF, the answer is also kept for that document's save,
/// and its sentence must then be from the pages the reader was shown for that document (#240).
#[tauri::command]
async fn ai_explain(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    mut request: model_runtime::ExplainRequest,
    answer_id: Uuid,
) -> CommandResult<AiAnswer<model_runtime::ExplainResult>> {
    let store = store.pin();
    // Capture the actual unlocked session before validation can yield.
    let origin = store
        .answer_origin()
        .ok_or_else(|| ai_error(model_runtime::AiError::Cancelled))?;
    let session = picks.session();
    let kept_for = request.record_id;
    if let Some(record_id) = kept_for {
        // The sentence an explanation is kept with must be from this document's own pages, as
        // native showed them to the reader (#240): the model's words are never filed on a
        // document under a sentence it does not contain. What is asked and filed is that
        // sentence with its whitespace collapsed, exactly the document's own words; a sentence
        // that has anything must hold the term.
        let mut sentence = picks
            .explain_context(session, record_id, request.term.trim(), &request.context)
            .ok_or_else(|| PublicError::from(VaultError::Invalid))?;
        request.context = std::mem::take(&mut *sentence);
        // Validation may outlive its originating session. It must not count
        // as unowned activity in whichever session is open when it returns.
        let store = Arc::clone(store.arc());
        tauri::async_runtime::spawn_blocking(move || readable_pdf(&store, record_id))
            .await
            .map_err(|_| PublicError::from(VaultError::Storage))??;
    }
    let (term, context, lang) = (
        request.term.trim().to_owned(),
        request.context.clone(),
        request.lang.clone(),
    );
    let result = run_ai(
        store.arc(),
        origin,
        announce_answer(app, answer_id),
        move |runtime, ticket, watch| runtime.explain_for(ticket, request, watch),
    )
    .await?;
    let kept_id = kept_for.map(|record_id| {
        picks.keep_ai_answer(
            session,
            record_id,
            model_runtime::KeptAnswer::Explain {
                term,
                context,
                text: result.text.clone(),
                model: result.model.clone(),
                lang,
                created_at: now_ms(),
            },
        )
    });
    Ok(AiAnswer {
        answer: result,
        kept_id,
    })
}

/// The record is there, shown, available, and a PDF: one the reader can open.
fn readable_pdf(store: &VaultStore, record_id: Uuid) -> Result<(), VaultError> {
    let snapshot = store.snapshot()?;
    let record = snapshot
        .records
        .iter()
        .find(|record| record.id == record_id)
        .ok_or(VaultError::NotFound)?;
    if !record.available || record.hidden.is_some() {
        return Err(VaultError::NotFound);
    }
    if !(record.media_type == "application/pdf"
        || record.display_name.to_ascii_lowercase().ends_with(".pdf"))
    {
        return Err(VaultError::NotPdf);
    }
    Ok(())
}

/// Ends the AI run in flight, if any: the reader or its panel closed. Its helper stops; the
/// next run starts it again.
#[tauri::command]
fn ai_cancel() {
    model_runtime::app().cancel();
}

/// Runs `work` on the app's model runtime away from the IPC thread, only while the vault is
/// unlocked, held as activity for the idle lock until it ends (`held_for_answer`).
async fn run_ai<T, F>(
    store: &Arc<VaultStore>,
    origin: idle::AnswerOrigin,
    announce: impl FnOnce(Duration) + Send + 'static,
    work: F,
) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(
            &'static model_runtime::ModelRuntime,
            local_runner::Ticket,
            local_runner::AnswerWatch,
        ) -> Result<T, model_runtime::AiError>
        + Send
        + 'static,
{
    use model_runtime::AiError;
    if !cfg!(desktop) {
        return Err(ai_error(AiError::NotInstalled));
    }
    let runtime = model_runtime::app();
    let (hold, ticket) = store
        .admit_answer(origin, model_runtime::ANSWER_LIMIT.ceiling, || {
            runtime.reserve_answer()
        })
        .ok_or_else(|| ai_error(AiError::Cancelled))?;
    held_for_answer(hold, announce, move |watch| work(runtime, ticket, watch))
        .await
        .map_err(ai_error)
}

/// The renderer's word that an answer was asked, with its own time limit: the renderer's
/// automatic lock waits for it that long at most, as the native one does (D19).
const AI_ANSWER_STARTED: &str = "ai-answer-started";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AiAnswerStarted {
    answer_id: Uuid,
    limit_ms: u64,
}

fn announce_answer(
    app: tauri::AppHandle,
    answer_id: Uuid,
) -> impl FnOnce(Duration) + Send + 'static {
    move |limit| {
        use tauri::Emitter;
        let limit_ms = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX);
        let _ = app.emit(
            AI_ANSWER_STARTED,
            AiAnswerStarted {
                answer_id,
                limit_ms,
            },
        );
    }
}

/// How far a summary is, for the page (#72): its stage, counts, and the time left when there is
/// a number, keyed by the answer's id as `ai-answer-started` is, so that the page drops an
/// abandoned answer's. Counts and seconds only, never a word. No event before the helper
/// reads (the page's own "before" stage); checking is one event, 1 of 1.
const AI_ANSWER_PROGRESS: &str = "ai-answer-progress";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AiAnswerProgress {
    answer_id: Uuid,
    stage: &'static str,
    done: u32,
    total: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimate_seconds: Option<u32>,
}

impl AiAnswerProgress {
    fn new(
        answer_id: Uuid,
        progress: local_runner::Progress,
        estimate_seconds: Option<u32>,
    ) -> Self {
        use local_runner::Stage;
        Self {
            answer_id,
            stage: match progress.stage {
                Stage::Reading => "reading",
                Stage::Writing => "writing",
                Stage::Checking => "checking",
            },
            done: progress.done,
            total: progress.total,
            estimate_seconds,
        }
    }
}

fn report_progress(
    app: tauri::AppHandle,
    answer_id: Uuid,
) -> impl FnMut(local_runner::Progress, Option<u32>) + Send + 'static {
    move |progress, estimate_seconds| {
        use tauri::Emitter;
        let _ = app.emit(
            AI_ANSWER_PROGRESS,
            AiAnswerProgress::new(answer_id, progress, estimate_seconds),
        );
    }
}

#[cfg(test)]
mod answer_progress_event_tests {
    use super::*;
    use local_runner::{Progress, Stage};

    #[test]
    fn the_progress_event_carries_counts_seconds_and_the_answers_id_only() {
        let answer_id = Uuid::from_u128(7);
        let reading = serde_json::to_value(AiAnswerProgress::new(
            answer_id,
            Progress {
                stage: Stage::Reading,
                done: 512,
                total: 1148,
            },
            Some(123),
        ))
        .unwrap();
        assert_eq!(
            reading,
            serde_json::json!({
                "answerId": answer_id.to_string(),
                "stage": "reading",
                "done": 512,
                "total": 1148,
                "estimateSeconds": 123,
            })
        );
        // No number yet: no key. Checking is one step.
        let checking = serde_json::to_value(AiAnswerProgress::new(
            answer_id,
            Progress {
                stage: Stage::Checking,
                done: 1,
                total: 1,
            },
            None,
        ))
        .unwrap();
        assert_eq!(
            checking,
            serde_json::json!({
                "answerId": answer_id.to_string(),
                "stage": "checking",
                "done": 1,
                "total": 1,
            })
        );
        let writing = serde_json::to_value(AiAnswerProgress::new(
            answer_id,
            Progress {
                stage: Stage::Writing,
                done: 3,
                total: 10,
            },
            None,
        ))
        .unwrap();
        assert_eq!(writing["stage"], "writing");
    }
}

/// Runs an AI answer's `work` off the IPC thread as activity for the idle lock (D19): touched
/// when it starts and when it ends, and held in between, however it ends (an answer, an
/// error, a cancel, the limit). Until the answer is asked (the helper may be starting), for
/// at most the longest answer limit; from then on, for at most that answer's own limit, which
/// `announce` is told too. A lock still locks at once: it stops the answer and drops the hold.
async fn held_for_answer<T: Send + 'static>(
    hold: idle::AnswerHold,
    announce: impl FnOnce(Duration) + Send + 'static,
    work: impl FnOnce(local_runner::AnswerWatch) -> Result<T, model_runtime::AiError> + Send + 'static,
) -> Result<T, model_runtime::AiError> {
    use model_runtime::AiError;
    if !hold.is_current() {
        return Err(AiError::Cancelled);
    }
    let watch = hold.watch(announce);
    let result = tauri::async_runtime::spawn_blocking(move || work(watch))
        .await
        .map_err(|_| AiError::Failed)?;
    if !hold.finish(!matches!(result, Err(AiError::Cancelled))) {
        return Err(AiError::Cancelled);
    }
    result
}

fn summary_error(error: summary_contract::Error) -> PublicError {
    ai_error(match error {
        summary_contract::Error::TooLarge => model_runtime::AiError::SummaryTooLarge,
        summary_contract::Error::Invalid => model_runtime::AiError::Failed,
    })
}

/// An AI run's failure for the renderer: its code says which; the words are the panel's.
fn ai_error(error: model_runtime::AiError) -> PublicError {
    use model_runtime::AiError;
    let message_key = match error {
        AiError::NotInstalled | AiError::Damaged => "ai.notInstalled.title",
        AiError::Memory(_) => "ai.error.memory",
        AiError::Busy => "ai.error.busy",
        AiError::Storage => "ai.error.storage",
        AiError::SummaryTooLarge => "ai.summaryTooLarge",
        AiError::Cancelled | AiError::Failed => "ai.failed",
    };
    PublicError {
        code: error.code(),
        message_key,
        record_id: None,
        note_key: None,
        retry_after_ms: None,
        // How much a refusal for memory needed and how much was free (#305).
        memory: match error {
            AiError::Memory(shortfall) => shortfall,
            _ => None,
        },
    }
}

// Only the debug-assertions `kdf_benchmark` makes one (#579); a release build has no use for it.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpeedTestReport {
    #[serde(flatten)]
    measured: vault::KdfBenchmark,
    platform: String,
    architecture: String,
    app_version: String,
}

/// What `vault_history` returns: entries checked from the start of the chain, whether they are
/// all of it, and, after a damaged part, the later entries the pinned end proves (D146).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditHistory {
    entries: Vec<AuditHistoryEntry>,
    later_entries: Vec<AuditHistoryEntry>,
    complete: bool,
    /// The time of the last entry checked from the start, when the history is not complete.
    checked_until_ms: Option<u64>,
    /// The time of the first later entry, when there is one.
    checked_from_ms: Option<u64>,
    /// Every event the manifest pins is shown, even when part of the storage is damaged.
    every_event_shown: bool,
    /// How many entries were left out for being about a hidden person (#360): counted, never
    /// named, and shown again once the person is restored.
    about_hidden_people: usize,
}

impl From<vault::HistoryView> for AuditHistory {
    fn from(view: vault::HistoryView) -> Self {
        // The warning's date is the last entry shown, and only when the history is not complete.
        let checked_until_ms = if view.complete {
            None
        } else {
            view.entries.last().map(|entry| entry.at_ms)
        };
        let checked_from_ms = view.later.first().map(|entry| entry.at_ms);
        Self {
            entries: view.entries.into_iter().map(Into::into).collect(),
            later_entries: view.later.into_iter().map(Into::into).collect(),
            complete: view.complete,
            checked_until_ms,
            checked_from_ms,
            every_event_shown: view.every_event_shown,
            about_hidden_people: view.about_hidden_people,
        }
    }
}

/// One history entry shown in Security, after native code authenticated it from the start of
/// the chain. IDs and chain hashes stay native.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditHistoryEntry {
    seq: u64,
    at_ms: u64,
    app: String,
    event: history::HistoryEvent,
    name: Option<String>,
    old_name: Option<String>,
    from: Option<Vec<String>>,
    from_total: Option<u64>,
    to: Option<Vec<String>>,
    to_total: Option<u64>,
    how: Option<String>,
    place: Option<String>,
    previous_session: Option<String>,
}

impl From<history::HistoryEntry> for AuditHistoryEntry {
    fn from(entry: history::HistoryEntry) -> Self {
        Self {
            seq: entry.seq,
            at_ms: entry.at_ms,
            app: entry.app,
            event: entry.event,
            name: entry.name,
            old_name: entry.old_name,
            from: entry
                .from
                .map(|folders| folders.into_iter().map(|folder| folder.name).collect()),
            from_total: entry.from_total,
            to: entry
                .to
                .map(|folders| folders.into_iter().map(|folder| folder.name).collect()),
            to_total: entry.to_total,
            how: entry.how,
            place: entry.place,
            previous_session: entry.previous_session,
        }
    }
}

/// Times the passphrase key derivation on this device, for the record in
/// ARGON2_BENCHMARK.md. It uses a made-up passphrase, reads no vault and
/// changes nothing.
///
/// For testers: **only in a build with debug assertions** (development and the evaluation builds,
/// which are made with `--debug`). A release build neither contains this command nor registers it
/// (`#[cfg(debug_assertions)]` here and on its entry in the handler list), and the Security row is
/// hidden when `runtime_info` says `speedTest: false` (#579). The permission that `build.rs` and the
/// capability file name for it stays in every build: a permission for a command that does not exist
/// allows nothing. `the_passphrase_speed_test_is_not_in_a_release_build` pins all of this.
///
/// Admission shares the vault's KDF guard, so a speed test cannot overlap
/// another passphrase operation. Locking remains available throughout.
#[cfg(debug_assertions)]
#[tauri::command]
async fn kdf_benchmark(store: State<'_, StoreHandle>) -> CommandResult<SpeedTestReport> {
    let store = store.pin();
    let store = Arc::clone(store.arc());
    let measured = tauri::async_runtime::spawn_blocking(move || store.benchmark_kdf())
        .await
        .map_err(|_| PublicError {
            code: "speed_test_failed",
            message_key: "native.error.speedTest",
            note_key: None,
            record_id: None,
            retry_after_ms: None,
            memory: None,
        })??;
    let RuntimeInfo {
        platform,
        architecture,
        app_version,
        ..
    } = current_runtime_info();
    Ok(SpeedTestReport {
        measured,
        platform,
        architecture,
        app_version,
    })
}

#[tauri::command]
async fn vault_status(store: State<'_, StoreHandle>) -> CommandResult<VaultStatus> {
    let store = store.pin();
    run_blocking(store.arc(), VaultStore::status).await
}

/// First setup's passphrase checklist (#69): three answers, only while no
/// vault exists. The request, passphrase and all, is wiped as the judgement
/// returns; nothing is kept, logged, or echoed in an error.
#[tauri::command]
async fn vault_passphrase_rules(
    store: State<'_, StoreHandle>,
    request: PassphraseRulesRequest,
) -> CommandResult<PassphraseRules> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.new_passphrase_rules(&request.passphrase, &request.initial_profile_name)
    })
    .await
}

#[tauri::command]
async fn vault_create(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: CreateVaultRequest,
) -> CommandResult<VaultSnapshot> {
    let store = store.pin();
    // iOS: no vault is created or opened while the data folder cannot be kept out of device
    // backups; the flag is set again on every attempt (backup_exclusion.rs).
    backup_exclusion::ensure().map_err(PublicError::from)?;
    let started = desktop_background::opening_epoch();
    let relock = Arc::clone(picks.inner());
    let picks = Arc::clone(picks.inner());
    let created = match request.vault_name.take() {
        // A username for the vault (#489): the vault is made, then its username written, by the
        // source, which can reach the registry.
        Some(name) => {
            let name = zeroize::Zeroizing::new(name);
            let passphrase = zeroize::Zeroizing::new(std::mem::take(&mut request.passphrase));
            let profile = std::mem::take(&mut request.initial_profile_name);
            drop(request);
            let vaults = store.clone();
            let made = tauri::async_runtime::spawn_blocking(move || {
                vaults
                    .create_named(&name, &passphrase, &profile, now_ms())
                    .inspect(|_| {
                        picks.clear();
                        cloud_ai_on_lock();
                    })
            })
            .await
            .map_err(|_| PublicError::from(VaultError::Storage))?;
            match made {
                Ok(()) => run_blocking(store.arc(), VaultStore::snapshot).await,
                Err(error) => Err(error.into()),
            }
        }
        None => {
            run_blocking(store.arc(), move |store| {
                let result = store
                    .create(&request.passphrase, &request.initial_profile_name, now_ms())
                    .inspect(|_| {
                        picks.clear();
                        cloud_ai_on_lock();
                    })
                    .and_then(|_| store.snapshot());
                request.passphrase.zeroize();
                result
            })
            .await
        }
    };
    // Wrong tries at an earlier vault say nothing about this one.
    if created.is_ok() {
        forget_vault(throttle.inner(), &store).await;
        refuse_unlock_closed_meanwhile(store.arc(), &relock, started).await?;
    }
    created
}

#[tauri::command]
async fn vault_unlock(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: PassphraseRequest,
) -> CommandResult<VaultSnapshot> {
    let store = store.pin();
    // iOS: no vault is created or opened while the data folder cannot be kept out of device
    // backups; the flag is set again on every attempt (backup_exclusion.rs).
    backup_exclusion::ensure().map_err(PublicError::from)?;
    let started = desktop_background::opening_epoch();
    let relock = Arc::clone(picks.inner());
    let picks = Arc::clone(picks.inner());
    tried(
        throttle.inner(),
        Attempt::Unlock,
        Holds::of(&store),
        run_blocking(store.arc(), move |store| {
            let result = store
                .unlock(&request.passphrase)
                // A pick can read the session after a lock clears it but pass its
                // unlocked check before the lock lands. Starting a new session here
                // leaves such a pick in the one that ended.
                .inspect(|_| {
                    picks.clear();
                    cloud_ai_on_lock();
                });
            request.passphrase.zeroize();
            result
        }),
    )
    .await?;
    refuse_unlock_closed_meanwhile(store.arc(), &relock, started).await?;
    after_open(store.arc(), &store.all());
    run_blocking(store.arc(), VaultStore::snapshot).await
}

#[tauri::command]
fn vault_minimize_lock_state() -> Option<u64> {
    desktop_background::pending_minimize_generation()
}

/// Called from the renderer's layout effect only after it has committed the concealed screen.
/// This records the renderer acknowledgment for the same minimize generation; the independent
/// native worker must also have completed before a restored child WebView can be shown.
#[cfg(windows)]
#[tauri::command]
fn vault_minimize_lock_ack(app: tauri::AppHandle, generation: u64) {
    use tauri::Manager;
    let callback_app = app.clone();
    let _ = app.run_on_main_thread(move || {
        if desktop_background::minimize_lock_acknowledged(generation)
            == desktop_background::MinimizeAck::ShowRestoredWindow
        {
            if let Some(window) = callback_app.get_webview_window("main") {
                // Do not activate or focus the window: reveal only its concealed child WebView.
                let _ = window.as_ref().show();
            }
        }
    });
}

/// The screen's word that the vault locked natively, without the screen asking: the window was
/// closed to the tray, Quit was chosen in the tray, Windows minimized it, or the native idle lock
/// fell due. The vault is already locked when it is sent; the screen then lets go of everything it
/// shows (the library, an open letter, any summary or text read from it) exactly as its own lock
/// does, and does not wait for a `visibilitychange` that a hidden window may never get (#206).
const VAULT_LOCKED: &str = "vault-locked";

/// What locked the vault, as the screen is told it: it says why on the unlock screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum LockedBy {
    /// Closing the window to the tray, or Quit from the tray.
    Closed,
    #[cfg(any(windows, test))]
    /// Minimizing the Windows main window.
    Minimized,
    /// The native idle lock.
    Idle,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultLocked {
    by: LockedBy,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation: Option<u64>,
}

/// Tells the screen the vault locked natively. Minimize has a separate generation-tagged signal
/// sent before waiting for an in-flight vault operation so the renderer can conceal at once.
fn tell_screen_vault_locked<R: tauri::Runtime>(app: &tauri::AppHandle<R>, by: LockedBy) {
    use tauri::Emitter;
    let _ = app.emit(
        VAULT_LOCKED,
        VaultLocked {
            by,
            generation: None,
        },
    );
}

#[cfg(any(windows, test))]
pub(crate) fn tell_screen_minimize_lock<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    generation: u64,
) {
    use tauri::Emitter;
    let _ = app.emit(
        VAULT_LOCKED,
        VaultLocked {
            by: LockedBy::Minimized,
            generation: Some(generation),
        },
    );
}

/// Before a hidden window is shown again (from the tray, or by a second launch): if the vault is
/// locked, the screen is told once more, so a page that did not run while hidden lets go before it
/// is drawn. Never waits for the vault: while an unlock holds it, nothing is said (#206).
pub(crate) fn tell_screen_if_locked<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    tell_screen_if_locked_by(app, LockedBy::Closed);
}

fn tell_screen_if_locked_by<R: tauri::Runtime>(app: &tauri::AppHandle<R>, by: LockedBy) {
    if let Some(store) = app.try_state::<StoreHandle>() {
        if store.arc().is_unlocked_now() == Some(false) {
            tell_screen_vault_locked(app, by);
        }
    }
}

/// Whether a second launch brings the running window forward: always, except a start from the
/// login entry (`--background`), which finds myCarlos already running and changes nothing.
#[cfg_attr(not(windows), allow(dead_code))]
fn second_launch_shows_window<S: AsRef<str>>(args: &[S]) -> bool {
    !args
        .iter()
        .any(|arg| arg.as_ref() == desktop_background::BACKGROUND_ARG)
}

/// The lock the background mode runs on close-to-tray and on Quit, as `run` gives it: from the
/// app's own vault and picks. Tests take it from here too, so they test `run`'s wiring.
#[cfg_attr(not(desktop), allow(dead_code))]
fn close_lock<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Arc<dyn Fn() + Send + Sync> {
    let vaults = app.state::<StoreHandle>().inner().clone();
    let picks = Arc::clone(app.state::<Arc<PendingPicks>>().inner());
    let app = app.clone();
    // The vault the screen is on when the window closes, not the one at start-up (#357).
    Arc::new(move || lock_vault_for_background(&app, &vaults, &picks, LockedBy::Closed, false))
}

/// One turn of the idle-lock thread, as `run` spawns it: lock every vault that is due (each has its
/// own deadline), and if any locked, tell the screen (a hidden window's own idle timer may not run).
/// Returns whether any locked.
fn idle_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stores: &[Arc<VaultStore>],
    picks: &PendingPicks,
    now: Instant,
) -> bool {
    let locked = lock_all_if_idle(stores, picks, now);
    if locked {
        tell_screen_vault_locked(app, LockedBy::Idle);
    }
    locked
}

fn lock_vault_for_background<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    vaults: &StoreHandle,
    picks: &PendingPicks,
    by: LockedBy,
    #[cfg_attr(not(windows), allow(unused_variables))] minimize_worker: bool,
) {
    let vaults = vaults.pin();
    lock_vault_now(vaults.arc(), picks);
    // A locked screen starts on the default vault, as after `vault_lock` and the idle lock (#357,
    // #562 review): otherwise a window closed to the tray on another vault reopens on that vault's
    // lock screen, and "Forgot your passphrase?" there acts on it, not on the vault the name field
    // shows. Done before the screen is told, so what it then reads is already the default.
    let received = app.try_state::<Arc<ReceivedFiles>>();
    vaults.return_to_default(|| match &received {
        Some(received) => stop_work_for_switch(picks, received),
        None => stop_work_for_lock(picks),
    });
    #[cfg(windows)]
    if minimize_worker {
        use tauri::Manager;
        let lock_app = app.clone();
        let callback_app = lock_app.clone();
        let _ = lock_app.run_on_main_thread(move || {
            let completion = desktop_background::minimize_lock_completed();
            if completion == desktop_background::MinimizeAck::ShowRestoredWindow {
                if let Some(window) = callback_app.get_webview_window("main") {
                    let _ = window.as_ref().show();
                }
            }
            if let Some(generation) = desktop_background::pending_minimize_generation() {
                tell_screen_minimize_lock(&callback_app, generation);
            }
        });
    } else {
        tell_screen_vault_locked(app, by);
    }
    #[cfg(not(windows))]
    tell_screen_vault_locked(app, by);
}

/// Windows' WebView2 can remain `visible` when its top-level window is minimized. Tauri's Wry
/// adapter replaces Tao's WM_SIZE dimensions with a current client-size query, so ask the native
/// window state on every resize instead. The event callback runs on Tao's event loop before it
/// handles the next window event; this captures the minimize transition even if restore follows
/// immediately. Do not use focus changes: native pickers and ordinary app navigation can change
/// focus without leaving the app.
#[cfg(windows)]
fn windows_minimize_event<R: tauri::Runtime>(
    window: &tauri::Window<R>,
    event: &tauri::WindowEvent,
) {
    use tauri::Manager;
    let tauri::WindowEvent::Resized(_) = event else {
        return;
    };
    if window.label() != "main" {
        return;
    }
    let app = window.app_handle().clone();
    if window.is_minimized().unwrap_or(false) {
        let Some((generation, start_worker)) = desktop_background::minimized() else {
            return;
        };
        // Hide the child WebView before Windows can expose a restored frame. Keep the top-level
        // window visible and recoverable in the taskbar while its native lock is pending.
        if let Some(webview) = app.get_webview_window("main") {
            let _ = webview.as_ref().hide();
        }
        // Conceal the renderer before its lock request waits on an in-flight native operation.
        // The shared lifecycle epoch refuses that operation as it completes; the independent
        // worker then locks the native store.
        tell_screen_minimize_lock(&app, generation);
        if start_worker {
            let vaults = app.state::<StoreHandle>().inner().clone();
            let picks = Arc::clone(app.state::<Arc<PendingPicks>>().inner());
            desktop_background::run_off_thread("minimize-lock", move || {
                lock_vault_for_background(&app, &vaults, &picks, LockedBy::Minimized, true);
            });
        }
    } else {
        match desktop_background::restoring() {
            desktop_background::MinimizeRestore::None => {}
            desktop_background::MinimizeRestore::WaitingForAck(generation) => {
                // The child is already hidden from the confirmed minimize transition. Reannounce
                // in case the minimized WebView missed the first event.
                tell_screen_minimize_lock(&app, generation);
            }
            desktop_background::MinimizeRestore::Ready => {
                if let Some(webview) = app.get_webview_window("main") {
                    let _ = webview.as_ref().show();
                }
            }
        }
    }
}

/// Everything that holds the vault's contents lets go: what `vault_lock` does, for the places that
/// lock without a command (closing the window to the tray, Quit from the tray).
fn lock_vault_now(store: &VaultStore, picks: &PendingPicks) {
    stop_work_for_lock(picks);
    store.lock();
    // Again once locked: a request that came in meanwhile stops too.
    stop_work_for_lock(picks);
}

/// An unlock, recovery or creation that completes after the window was closed to the tray (or
/// while it is still hidden there) is closed again and refused (#206 review): the close found
/// nothing to lock while the unlock was in flight, and the screen ignores a lock it is not yet
/// ready for, so the vault would otherwise open in a window nobody can see.
async fn refuse_unlock_closed_meanwhile(
    store: &Arc<VaultStore>,
    picks: &Arc<PendingPicks>,
    started: desktop_background::OpeningEpoch,
) -> CommandResult<()> {
    if desktop_background::unlock_refused(started) {
        // On the blocking pool: the lock waits for the vault's mutex.
        let picks = Arc::clone(picks);
        run_blocking(store, move |store| {
            lock_vault_now(store, &picks);
            Ok(())
        })
        .await?;
        return Err(VaultError::Cancelled.into());
    }
    Ok(())
}

/// The Preferences "Running in the background" choices. On a phone there is no such mode.
#[cfg(desktop)]
fn background_state(
    app: &tauri::AppHandle,
) -> CommandResult<Arc<desktop_background::desktop::Background>> {
    app.try_state::<Arc<desktop_background::desktop::Background>>()
        .map(|state| Arc::clone(state.inner()))
        .ok_or_else(|| PublicError::from(VaultError::Storage))
}

/// The Android notices setting's phone (#643): the Kotlin plugin's host on an Android phone once
/// `android_notices::connect` has run at startup, `NotConnected` everywhere else (every platform
/// answers "not supported", so the screen shows nothing and no permission is asked).
fn android_notices() -> &'static android_notices::Notices<Box<dyn android_notices::Host>> {
    android_notices::notices()
}

/// The Android notices switch, as it stands (supported on an Android phone with the check connected,
/// the patient's choice, why notices are not coming). Asks the phone nothing (the permission is read,
/// never requested). One function for every platform; anything else answers "not supported". It
/// reads the phone through the plugin, so it runs off the async runtime like the others.
#[tauri::command]
async fn android_notices_status() -> CommandResult<android_notices::Status> {
    tauri::async_runtime::spawn_blocking(|| android_notices().status())
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Turns the Android notices check on or off. The phone's notification permission is asked for only
/// when it is turned on, never before; a refusal turns the switch off again and the status says why.
#[tauri::command]
async fn android_notices_set(
    store: State<'_, StoreHandle>,
    enabled: bool,
) -> CommandResult<android_notices::Status> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    tauri::async_runtime::spawn_blocking(move || android_notices().set(enabled))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Test builds only: runs the one check now, the same call the hourly job makes. A release build
/// neither contains this command nor registers it (`#[cfg(debug_assertions)]` here and on its entry
/// in the handler list); the setting's `checkNow` flag comes from the same condition. The permission
/// that `build.rs` and the capability file name for it stays in every build, as for `kdf_benchmark`.
/// `the_android_check_now_is_not_in_a_release_build` pins all of this.
#[cfg(debug_assertions)]
#[tauri::command]
async fn android_notices_check_now() -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(|| android_notices().check_now())
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Settings > Preferences on a Mac (#696): whether the data folder is included in Time Machine.
/// Off unless the patient turned it on. Elsewhere `supported` is false and the row is not shown.
#[tauri::command]
async fn backup_time_machine_status() -> CommandResult<backup_exclusion::TimeMachineStatus> {
    tauri::async_runtime::spawn_blocking(backup_exclusion::time_machine_status)
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Saves and applies the Time Machine choice (#696). Turned off, the exclusion is enforced as on
/// iOS: while it cannot be set, this says so and a vault is not created or opened.
#[tauri::command]
async fn backup_set_time_machine(
    enabled: bool,
) -> CommandResult<backup_exclusion::TimeMachineStatus> {
    tauri::async_runtime::spawn_blocking(move || backup_exclusion::set_time_machine(enabled))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(PublicError::from)
}

#[tauri::command]
async fn background_status(
    app: tauri::AppHandle,
    locale: Option<UiLocale>,
) -> CommandResult<desktop_background::Status> {
    #[cfg(desktop)]
    {
        let background = background_state(&app)?;
        if let Some(locale) = locale {
            background.report_locale(locale);
        }
        Ok(background.status())
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, locale);
        Ok(desktop_background::Status::unsupported())
    }
}

#[tauri::command]
async fn background_set_keep_running(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    enabled: bool,
) -> CommandResult<desktop_background::Status> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    #[cfg(desktop)]
    {
        let background = background_state(&app)?;
        let status =
            tauri::async_runtime::spawn_blocking(move || background.set_keep_running(enabled))
                .await
                .map_err(|_| PublicError::from(VaultError::Storage))?
                .map_err(|_| PublicError::from(VaultError::Storage))?;
        // Tray notices need this switch (#230): the notice keys follow it.
        tray_notices::set_keep_running(status.keep_running);
        sync_notice_keys_soon(store.pin().arc());
        Ok(status)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, store, enabled);
        Err(PublicError::from(VaultError::Storage))
    }
}

#[tauri::command]
async fn background_set_start_at_login(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    enabled: bool,
) -> CommandResult<desktop_background::Status> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    #[cfg(desktop)]
    {
        let background = background_state(&app)?;
        tauri::async_runtime::spawn_blocking(move || background.set_start_at_login(enabled))
            .await
            .map_err(|_| PublicError::from(VaultError::Storage))?
            .map_err(|_| PublicError::from(VaultError::Storage))
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, enabled);
        Err(PublicError::from(VaultError::Storage))
    }
}

/// Whether a document is waiting, as the tray check last found it (#230), and the date to unlock
/// by when a Portal named one (#726): the unlock screen shows the one sentence. No document,
/// clinic or person is part of the answer.
#[tauri::command]
async fn tray_waiting_status() -> CommandResult<tray_poller::TrayWaiting> {
    Ok(tray_poller::status_now())
}

/// The interface's language, so the tray icon's menu and tooltip are worded in it.
#[tauri::command]
async fn background_report_locale(app: tauri::AppHandle, locale: UiLocale) -> CommandResult<()> {
    #[cfg(desktop)]
    {
        background_state(&app)?.report_locale(locale);
    }
    #[cfg(not(desktop))]
    let _ = (app, locale);
    Ok(())
}

/// The ids of the vaults on this device other than `store`'s, as their notice keys carry them (an
/// open vault's own, a locked one's from its header), or `None` when one of them cannot be read:
/// the caller then wipes nothing, because a key is kept rather than guessed about (#357).
fn other_vault_ids(
    store: &Arc<VaultStore>,
    vaults: &[Arc<VaultStore>],
) -> Option<std::collections::HashSet<Uuid>> {
    let mut ids = std::collections::HashSet::new();
    for other in vaults.iter().filter(|other| !Arc::ptr_eq(other, store)) {
        match other.notice_key_vault() {
            vault::NoticeKeyVault::Id(id) => {
                ids.insert(id);
            }
            // A slot with no vault made in it holds no keys.
            vault::NoticeKeyVault::None => {}
            vault::NoticeKeyVault::Unknown => return None,
        }
    }
    Some(ids)
}

/// After a vault is reset: its notice keys go, and every key of a vault the device does not hold;
/// another vault's keys stay (#357). On a device with the one vault, that is every key.
/// `reset_id` is the id the vault had before the reset, so its own keys go
/// even when another vault's id cannot be read.
async fn wipe_notice_keys_of_reset_vault(
    store: &Arc<VaultStore>,
    vaults: Vec<Arc<VaultStore>>,
    reset_id: Option<Uuid>,
) {
    let store = Arc::clone(store);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        notice_key::after_reset(reset_id, other_vault_ids(&store, &vaults).as_ref());
    })
    .await;
}

/// After the vault opens: remote-notice work owed from before (a revocation, a check a push
/// asked for) runs in the background, so opening never waits on the network.
fn after_open(store: &Arc<VaultStore>, vaults: &[Arc<VaultStore>]) {
    #[cfg(target_os = "ios")]
    let for_push = Arc::clone(store);
    #[cfg(target_os = "ios")]
    let push_session = store.portal_link_ticket();
    let store = Arc::clone(store);
    let vaults = vaults.to_vec();
    let opened = tauri::async_runtime::spawn_blocking(move || {
        // Notice keys of a vault this device no longer holds go (#230); another vault's stay, so
        // switching between vaults keeps each one's keys (#357). With the one vault, `held` is just
        // it and every other key goes, as before. If another vault's id cannot be read, nothing is
        // wiped now.
        if let Some(vault_id) = store.open_vault_id() {
            if let Some(held) =
                notice_key::held_with_open(vault_id, other_vault_ids(&store, &vaults))
            {
                notice_key::after_open(&held);
            }
        }
        // Keys whose link was removed before their wipe finished (#160). One read of the vault id
        // and its links under one guard: a vault that locked meanwhile is skipped, never swept with
        // an empty link set.
        store.sweep_notice_keys();
        store.after_open();
        // The notices switch is kept in the vault: read it now it is open, then bring the notice
        // keys in line with the two switches (#230).
        tray_notices::set_notices(store.notification_status(None).enabled);
        let _ = store.sync_notice_keys();
    });
    // iPhone: the push token is asked for again and bound if it changed, after the work above so
    // that two syncs never run side by side. Also in the background, and never an unlock error.
    #[cfg(target_os = "ios")]
    refresh_iphone_push_soon(for_push, push_session, opened);
    #[cfg(not(target_os = "ios"))]
    drop(opened);
}

/// The app handle the opening-time push refresh needs: `after_open` is called from commands that
/// are not given one, and the handle is the same for the life of the process. Set once at setup.
#[cfg(target_os = "ios")]
static IPHONE_APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

#[cfg(target_os = "ios")]
struct IphonePushOpening {
    store: Arc<VaultStore>,
    session: u64,
    after_open: tauri::async_runtime::JoinHandle<()>,
}

#[cfg(target_os = "ios")]
static IPHONE_OPENINGS: std::sync::Mutex<ios_push_handles::OpeningRefreshQueue<IphonePushOpening>> =
    std::sync::Mutex::new(ios_push_handles::OpeningRefreshQueue::new());

/// After the vault opens, while iPhone notices are on (the iPhone push refresh, #494's follow-up):
/// ask Apple for the token again, bind it to the portal only if its digest differs from the one
/// the Keychain remembers, and make good a destination the portal lost (the one repair). Runs
/// after `after_open`'s own background work, off the unlock path: nothing here is awaited by an
/// unlock and no failure of it is an unlock error; a failure that needs a look sets the attention
/// flag, which Settings shows (and the Keychain keeps across restarts).
///
/// The system's permission question is never asked here. The permission is read as it stands: only
/// a plain "authorized" asks Apple for a token (`requestToken` asks the system for authorization
/// first, which a provisional or ephemeral status would turn into the question); if it cannot be
/// read, or is anything else but "denied", nothing is changed (a destination is not revoked on a
/// guess); if it is "denied", no token is asked for and the policy revokes what the portal holds,
/// as it does when the permission is withdrawn while the vault is open.
#[cfg(target_os = "ios")]
fn refresh_iphone_push_soon(
    store: Arc<VaultStore>,
    session: u64,
    after_open: tauri::async_runtime::JoinHandle<()>,
) {
    let Some(app) = IPHONE_APP.get().cloned() else {
        return;
    };
    if !IPHONE_OPENINGS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .enqueue(IphonePushOpening {
            store,
            session,
            after_open,
        })
    {
        // A worker is already running and now holds this opening as the latest one: an opening it
        // replaced is dropped on purpose, with its `after_open` handle left unawaited (that task
        // still runs to its end). Only the latest opening refreshes, so do not "fix" this by
        // queueing every opening.
        return;
    }
    tauri::async_runtime::spawn(async move {
        // Cleared on a panic or an aborted task, so a later opening can start a new worker.
        let worker = ios_push_handles::OpeningRefreshWorker::new(&IPHONE_OPENINGS);
        loop {
            let opening = IPHONE_OPENINGS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            let Some(opening) = opening else {
                break;
            };
            refresh_iphone_push(app.clone(), opening).await;
        }
        worker.finished();
    });
}

#[cfg(target_os = "ios")]
async fn refresh_iphone_push(app: tauri::AppHandle, opening: IphonePushOpening) {
    let IphonePushOpening {
        store,
        session,
        after_open,
    } = opening;
    let _ = after_open.await;
    let due = tauri::async_runtime::spawn_blocking({
        let store = Arc::clone(&store);
        move || store.iphone_push_refresh_due(session)
    })
    .await
    .unwrap_or(false);
    if !due {
        return;
    }
    let state = Arc::clone(iphone_push_state());
    let Some(status) = tauri_plugin_ios_push::permission(&app)
        .await
        .ok()
        .and_then(|reply| {
            reply
                .get("status")
                .and_then(|s| s.as_str())
                .map(str::to_owned)
        })
    else {
        return;
    };
    state.record_permission(&status);
    // `requestToken` asks the system for authorization first, so it is called only for a plain
    // "authorized": a "provisional" or "ephemeral" status (granted for the policy) would show
    // the system question at unlock.
    let token = match ios_push_handles::opening_refresh_for(&status) {
        ios_push_handles::OpeningRefresh::AskForToken => {
            // The vault that asks, read before the ask: what comes back is noted for it only.
            let asking = store.open_vault_id();
            match ios_push::request_token(&app).await {
                Ok(token) => {
                    state.record_token(asking);
                    Some(token)
                }
                Err(refusal) => {
                    state.record_refusal(asking, refusal);
                    None
                }
            }
        }
        ios_push_handles::OpeningRefresh::WithoutToken => None,
        ios_push_handles::OpeningRefresh::Nothing => return,
    };
    let memory = ios_push_native::KeychainMemory(app);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        // Failures are recorded as the attention flag inside; nothing is returned to a caller.
        let _ = store.refresh_push_handle(
            token.as_ref(),
            &state,
            &memory,
            session,
            &portal_client::api,
        );
    })
    .await;
}

/// After a switch changes, or a link is made, while the vault is open (#230): the keys follow.
fn sync_notice_keys_soon(store: &Arc<VaultStore>) {
    let store = Arc::clone(store);
    tauri::async_runtime::spawn_blocking(move || {
        let _ = store.sync_notice_keys();
    });
}

#[tauri::command]
async fn vault_lock(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    received: State<'_, Arc<ReceivedFiles>>,
) -> CommandResult<()> {
    let store = store.pin();
    cancel_native_pdf(&app);
    stop_work_for_lock(&picks);
    let picks = Arc::clone(picks.inner());
    let received = Arc::clone(received.inner());
    let vaults = store.clone();
    let result = run_blocking(store.arc(), move |store| {
        store.lock();
        // Again once locked: a request that came in meanwhile stops too.
        stop_work_for_lock(&picks);
        // A locked screen starts on the default vault (#357); with one vault there is nowhere to go.
        vaults.return_to_default(|| stop_work_for_switch(&picks, &received));
        Ok(())
    })
    .await;
    // Again once locked: a reader still being opened stops too.
    cancel_native_pdf(&app);
    result
}

/// What stops with a lock, whichever way the vault locks (the command, the idle deadline, and a
/// switch to another vault): the picks a native dialog was about to hand over, a page still being
/// drawn, a text being read, and the AI model with its answer. One list, so a lock path cannot
/// forget one of them (#357).
fn stop_work_for_lock(picks: &PendingPicks) {
    picks.clear();
    pdf_view::cancel_views();
    pdf_view::cancel_text_reads();
    local_runner::on_lock();
    // The cloud AI session (#72): what was prepared is dropped, a send is stopped, consent goes off.
    cloud_ai_on_lock();
}

/// How often the native timer checks the idle deadline.
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(2);
/// The renderer reports input at most this often (`TOUCH_THROTTLE_MS`).
const RENDERER_TOUCH_THROTTLE: Duration = Duration::from_secs(10);
// The native deadline must not fire while the renderer is working: input
// reaches it up to one throttle late, which the margin must cover. The check
// interval only makes the native lock later.
const _: () = assert!(idle::MARGIN.as_secs() > RENDERER_TOUCH_THROTTLE.as_secs());

/// Locks the vault as the `vault_lock` command does, and clears pending picks,
/// once it has been idle past its deadline. Returns whether it locked. This is
/// the backstop for a renderer that hung, crashed or was suspended before its
/// own timer could lock.
/// What the app stops when the screen moves from one vault to another (#357): everything a lock
/// stops, and the files the operating system offered the app, which belong to the session they came
/// in, not to whichever vault the owner opens next.
fn stop_work_for_switch(picks: &PendingPicks, received: &ReceivedFiles) {
    stop_work_for_lock(picks);
    received.clear();
}

/// The idle check over EVERY store the device has, not only the current one: a vault left open by
/// any path still locks at its own deadline. Whether any locked (the caller then returns the screen
/// to the default vault).
fn lock_all_if_idle(stores: &[Arc<VaultStore>], picks: &PendingPicks, now: Instant) -> bool {
    // Every store is checked: no short-circuit, each has its own deadline.
    let mut any = false;
    for store in stores {
        any |= lock_if_idle(store, picks, now);
    }
    any
}

fn lock_if_idle(store: &VaultStore, picks: &PendingPicks, now: Instant) -> bool {
    let locked = store.lock_if_idle(now);
    if locked {
        stop_work_for_lock(picks);
    }
    locked
}

/// A lock, an idle lock or a reset ends the cloud AI session (#72): what was prepared is dropped, a
/// send that is running is asked to stop, and consent goes off. Nothing with the feature off.
fn cloud_ai_on_lock() {
    #[cfg(feature = "cloud-ai")]
    cloud_ai::on_lock();
}

/// Counts time as activity until it is dropped, on every path, for at most
/// its cap: a native picker until it closes (the grace), or an AI answer
/// until it ends (its time limit).
struct ActivityHold<'a> {
    idle: &'a IdleDeadline,
    id: idle::HoldId,
}

impl<'a> ActivityHold<'a> {
    fn new(idle: &'a IdleDeadline) -> Self {
        Self::capped(idle, idle::GRACE)
    }

    fn capped(idle: &'a IdleDeadline, cap: Duration) -> Self {
        let id = idle.hold_started(Instant::now(), cap);
        Self { idle, id }
    }
}

impl Drop for ActivityHold<'_> {
    fn drop(&mut self) {
        self.idle.hold_ended(self.id, Instant::now());
    }
}

/// The renderer reports user input, which the native idle deadline cannot see,
/// at most every 10 seconds.
#[tauri::command]
fn vault_touch(store: State<'_, StoreHandle>) {
    let store = store.pin();
    store.idle().touch(Instant::now());
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutoLockRequest {
    minutes: u64,
}

/// The auto-lock setting lives in the renderer. It sends it when a session
/// starts and whenever it changes, retrying until one is accepted, so the
/// native deadline uses the same delay (clamped to 1-15 minutes). The renderer
/// restarts its own deadline then, so this counts as activity too.
#[tauri::command]
fn vault_set_auto_lock(store: State<'_, StoreHandle>, request: AutoLockRequest) {
    let store = store.pin();
    store
        .idle()
        .set_delay_minutes(request.minutes, Instant::now());
}

/// `Locked` unless the vault is unlocked (#679). For the commands that change a setting of this
/// device and touch nothing in the vault: the screens that offer them exist only while unlocked,
/// and the native side holds them to that too (THREAT_MODEL.md IPC-01). Asked on the blocking
/// pool: an unlock under way holds the session for seconds.
/// `every_device_setting_command_asks_for_an_unlocked_vault_first` lists them.
async fn require_unlocked(store: &Arc<VaultStore>) -> Result<(), VaultError> {
    let store = Arc::clone(store);
    tauri::async_runtime::spawn_blocking(move || store.require_unlocked())
        .await
        .map_err(|_| VaultError::Storage)?
}

/// Runs a vault operation on the blocking thread pool.
///
/// Tauri runs a plain synchronous command on the main thread, and a synchronous
/// body marked `command(async)` on an async runtime worker. Neither may block,
/// and these operations all take the vault mutex, which import, export and
/// unlock hold for their whole duration; the mutating ones also make two fsynced
/// manifest commits. A stalled worker could also delay `vault_lock`.
async fn run_blocking<T, F>(store: &Arc<VaultStore>, operation: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&VaultStore) -> Result<T, VaultError> + Send + 'static,
{
    // A command is activity when it starts and again when it ends, so a long
    // one does not leave the deadline where it was before it began. One the
    // lock cut off (it returns `Cancelled`) is not: that lock must not be
    // undone by its own cancel. (A provider export's write pass reports a
    // partial copy instead, and is touched like any other failure.)
    let idle = Arc::clone(store.idle());
    idle.touch(Instant::now());
    let store = Arc::clone(store);
    let result = tauri::async_runtime::spawn_blocking(move || operation(&store))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?;
    if !matches!(result, Err(VaultError::Cancelled)) {
        idle.touch(Instant::now());
    }
    result.map_err(Into::into)
}

#[tauri::command]
async fn vault_snapshot(store: State<'_, StoreHandle>) -> CommandResult<VaultSnapshot> {
    let store = store.pin();
    run_blocking(store.arc(), VaultStore::snapshot).await
}

/// The audit history for Security, as far as it checks out (Ben's D129 and D146, mycarlos#120).
/// Only entries native code authenticated are returned: `entries` from the start of the chain,
/// and `laterEntries` after a damaged part, which the manifest's pinned head proves (empty when
/// none do). `complete` says whether `entries` are the whole chain. When not, `checkedUntilMs` is
/// the time of the last of `entries` and `checkedFromMs` the time of the first of `laterEntries`
/// (each null when there is none), so the screen can say which events can't be checked.
/// `everyEventShown` says the shown entries are still every event the manifest pins (only
/// pieces without events are damaged), so the screen says so and marks no gap (#120 C1).
#[tauri::command]
async fn vault_history(store: State<'_, StoreHandle>) -> CommandResult<AuditHistory> {
    let store = store.pin();
    audit_history_result(run_blocking(store.arc(), VaultStore::history_view_for_display).await)
}

/// What Security receives for a history read: the view, or `history_unverified` when the read
/// itself failed (a storage error, say), which is never shown as damage; other errors as they are.
fn audit_history_result(result: CommandResult<vault::HistoryView>) -> CommandResult<AuditHistory> {
    match result {
        Ok(view) => Ok(view.into()),
        Err(error) if matches!(error.code, "corrupt" | "unreadable" | "storage") => {
            Err(PublicError {
                code: "history_unverified",
                message_key: "interface.history.error.unverified",
                record_id: None,
                note_key: None,
                retry_after_ms: None,
                memory: None,
            })
        }
        Err(error) => Err(error),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PortalLinkRequest {
    portal_base: String,
    code: String,
    device_name: String,
    profile_id: Option<Uuid>,
}

impl Drop for PortalLinkRequest {
    fn drop(&mut self) {
        self.code.zeroize();
    }
}

/// The words of the scan window, from the page (it knows the language in use): three short texts.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScanLabelsRequest {
    title: String,
    hint: String,
    cancel: String,
}

impl ScanLabelsRequest {
    /// Short, not empty, and no control characters: they are drawn in a native window.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn valid(&self) -> bool {
        [&self.title, &self.hint, &self.cancel].iter().all(|text| {
            !text.trim().is_empty() && text.len() <= 400 && !text.chars().any(char::is_control)
        })
    }
}

/// What a camera scan gave back to the page (#639): the text of a QR code (not yet checked: the page
/// hands it to `vault_portal_parse_link_qr`), a refused permission, or nothing.
// Only the Android build constructs these (an iPhone scans from the page, a computer has no camera
// window), so every other target would warn that they are never built.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum LinkQrScan {
    Text { text: String },
    Denied,
    Cancelled,
}

/// Opens the phone's own camera window, only from the patient's tap, and returns what it read. Android
/// uses a first-party scanner (CameraX and ZXing, bundled: no Google Play services); iPhone uses
/// Tauri's barcode plugin from the page. Nothing is saved or sent, and no frame leaves the window.
#[tauri::command]
async fn vault_scan_link_qr(
    app: tauri::AppHandle,
    labels: ScanLabelsRequest,
) -> CommandResult<LinkQrScan> {
    #[cfg(target_os = "android")]
    {
        if !labels.valid() {
            return Err(VaultError::Invalid.into());
        }
        let outcome = tauri_plugin_android_scanner::scan(
            &app,
            tauri_plugin_android_scanner::Labels {
                title: &labels.title,
                hint: &labels.hint,
                cancel: &labels.cancel,
            },
        )
        .await
        .ok_or_else(|| PublicError::from(VaultError::Cancelled))?;
        Ok(match outcome {
            tauri_plugin_android_scanner::Outcome::Text { text } => LinkQrScan::Text { text },
            tauri_plugin_android_scanner::Outcome::Denied => LinkQrScan::Denied,
            tauri_plugin_android_scanner::Outcome::Cancelled => LinkQrScan::Cancelled,
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, labels);
        Err(VaultError::Portal(portal_link::LinkError::Unavailable).into())
    }
}

/// Reads what a camera scanner returned (#639) and gives back the two things the Connect form is
/// filled with: the portal address and the link code, as the portal shows it. Nothing is sent, opened
/// or saved, and no vault is needed: a scan that is not the portal's link QR is one plain refusal.
#[tauri::command]
fn vault_portal_parse_link_qr(payload: String) -> CommandResult<portal_link::qr::ScannedLink> {
    portal_link::qr::parse_link_qr(payload.as_bytes())
        .map_err(|refused| VaultError::Portal(portal_link::LinkError::from(refused)).into())
}

#[tauri::command]
async fn vault_portal_link(
    store: State<'_, StoreHandle>,
    request: PortalLinkRequest,
) -> CommandResult<portal_link::LinkSummary> {
    let store = store.pin();
    if !portal_client::available() {
        return Err(VaultError::Portal(portal_link::LinkError::Unavailable).into());
    }
    // Capture before queuing work: an old IPC request must not begin linking
    // in a session opened while it waited for a blocking worker.
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    // User input already touches the native deadline. HTTP completion is not
    // new activity and must not keep an unattended or newly unlocked vault open.
    tauri::async_runtime::spawn_blocking(move || {
        let linked = store.link_portal(
            &request.portal_base,
            &request.code,
            &request.device_name,
            request.profile_id,
            now_ms(),
            session,
        );
        // A new link gets its notice key when tray notices are wanted (#230).
        if linked.is_ok() {
            let _ = store.sync_notice_keys();
        }
        linked
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(Into::into)
}

#[tauri::command]
async fn vault_portal_connect(
    store: State<'_, StoreHandle>,
    request: PortalLinkRequest,
) -> CommandResult<PortalConnectResult> {
    let store = store.pin();
    if !portal_client::available() {
        return Err(VaultError::Portal(portal_link::LinkError::Unavailable).into());
    }
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || {
        let connected = store.connect_portal(
            &request.portal_base,
            &request.code,
            &request.device_name,
            request.profile_id,
            now_ms(),
            session,
        );
        // A new link gets its notice key when tray notices are wanted (#230).
        if connected.is_ok() {
            let _ = store.sync_notice_keys();
        }
        connected
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map(|(link, error)| PortalConnectResult {
        link,
        approval_error: error.map(PublicError::from),
    })
    .map_err(Into::into)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PortalConnectResult {
    link: portal_link::LinkSummary,
    approval_error: Option<PublicError>,
}

/// What a status check of a linked device's approval found (#131).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceApprovalCheck {
    capture: vault::SnapshotCapture,
    link: portal_link::LinkSummary,
    expires_in_ms: Option<u64>,
    issue: Option<PublicError>,
    /// The vault went into read-only recovery during the check.
    recovery: bool,
}

/// Why a status check could not finish, as the clinic view is told. Only
/// here are these told apart from a connection failure (every other clinic
/// operation keeps `portal_link_incomplete` for all of them): a reply that
/// did not parse or verify, and a device removed from the portal account,
/// are said and not asked again; another refusal is said plainly and
/// retried, like a connection failure.
fn approval_check_issue(error: VaultError) -> PublicError {
    use portal_link::LinkError;
    let (code, message_key) = match &error {
        VaultError::Portal(LinkError::InvalidResponse) => {
            ("approval_reply_invalid", "portal.approvalReplyInvalid")
        }
        VaultError::Portal(LinkError::DeviceRemoved) => {
            ("portal_device_removed", "portal.deviceRemoved")
        }
        VaultError::Portal(LinkError::HttpRefused(_, _)) => {
            ("portal_refused", "portal.approvalUnanswered")
        }
        _ => return PublicError::from(error),
    };
    // A refusal may say how long to wait (maintenance sends Retry-After).
    let retry_after_ms = match error {
        VaultError::Portal(LinkError::HttpRefused(_, Some(seconds))) => {
            Some(seconds.saturating_mul(1000))
        }
        _ => None,
    };
    PublicError {
        code,
        message_key,
        record_id: None,
        note_key: None,
        retry_after_ms,
        memory: None,
    }
}

/// A read-only status check of one linked device's approval, for the clinic
/// view's automatic refresh (#131). It never sends or starts a request. Like
/// the other clinic commands it is not activity: a check, however often it
/// runs, never keeps an unattended vault open.
#[tauri::command]
async fn vault_refresh_device_approval(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
) -> CommandResult<DeviceApprovalCheck> {
    let store = store.pin();
    if !portal_client::available() {
        return Err(VaultError::Portal(portal_link::LinkError::Unavailable).into());
    }
    // Captured before queuing: a check queued in an older session must not
    // read or save anything in a newer one.
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.refresh_device_approval(link_id, session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map(|check| DeviceApprovalCheck {
            capture: check.capture,
            link: check.link,
            expires_in_ms: check.expires_in_ms,
            issue: check.issue.map(approval_check_issue),
            recovery: check.recovery,
        })
        .map_err(Into::into)
}

/// Why a code the patient typed was not taken (clinic code v1). A code that
/// is not 9 digits, and a refusal by the portal, are said as such; the rest
/// as a status check says them.
fn approval_code_issue(error: VaultError) -> PublicError {
    use portal_link::LinkError;
    let (code, message_key) = match &error {
        VaultError::Invalid => ("approval_code_format", "portal.codeFormat"),
        VaultError::Portal(LinkError::HttpRefused(_, _)) => {
            ("approval_code_refused", "portal.codeRefused")
        }
        _ => return approval_check_issue(error),
    };
    PublicError {
        code,
        message_key,
        record_id: None,
        note_key: None,
        retry_after_ms: None,
        memory: None,
    }
}

/// Takes the code a clinic emailed for a linked device's open request
/// (clinic code v1). It is checked natively and sent to the portal only if it
/// matches this clinic; it is never saved or logged, and the typed text is
/// wiped here once used.
#[tauri::command]
async fn vault_submit_approval_code(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
    mut code: String,
) -> CommandResult<()> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || {
        let result = store.submit_approval_code(link_id, &code, session);
        code.zeroize();
        result
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(approval_code_issue)
}

#[tauri::command]
async fn vault_request_device_approval(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
) -> CommandResult<()> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.request_staff_approval(link_id, session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

#[tauri::command]
async fn vault_restart_device_approval(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
) -> CommandResult<()> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.restart_staff_approval(link_id, session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

/// Try again (#143): forgets a clinic's remembered refusals, so that the next
/// check downloads and checks its documents again.
#[tauri::command]
async fn vault_forget_refused_deliveries(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
) -> CommandResult<()> {
    let store = store.pin();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.forget_refusals(link_id))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

#[tauri::command]
async fn vault_portal_remove_link(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
) -> CommandResult<()> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.remove_portal_link(link_id, session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

#[tauri::command]
async fn vault_portal_stop_checking_link(
    store: State<'_, StoreHandle>,
    link_id: Uuid,
) -> CommandResult<()> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.stop_checking_portal_link(link_id, session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

/// Removes every incomplete attempt (#160); returns how many.
#[tauri::command]
async fn vault_portal_remove_incomplete_links(
    store: State<'_, StoreHandle>,
) -> CommandResult<usize> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.remove_incomplete_portal_links(session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

/// Each working clinic link: whether it offers sending now, and its verified upload requests
/// (#282, portal_send.rs). Asks the portals; an unreachable one is one link's problem.
#[tauri::command]
async fn vault_send_clinics(
    store: State<'_, StoreHandle>,
) -> CommandResult<Vec<portal_send::ClinicSend>> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || {
        portal_send::clinics(
            &store,
            session,
            &portal_send::portal_gateway,
            now_ms() / 1000,
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(Into::into)
}

/// The PDFs the patient added themselves, which a request may be answered with (#282): ids,
/// names and sizes only.
#[tauri::command]
async fn vault_sendable_pdfs(
    store: State<'_, StoreHandle>,
) -> CommandResult<Vec<vault::sent_record::SendablePdf>> {
    let store = store.pin();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.sendable_pdfs(None))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SendToClinicRequest {
    link_id: Uuid,
    request_ref: String,
    record_id: Uuid,
}

/// Answers a clinic's upload request with one PDF the patient added (#282): sealed, kept as
/// queued, then sent. The reply says how far it got; the sent record says the rest.
#[tauri::command]
async fn vault_send_to_clinic(
    store: State<'_, StoreHandle>,
    request: SendToClinicRequest,
) -> CommandResult<portal_send::SendReply> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || {
        let now = now_ms();
        portal_send::send(
            &store,
            session,
            &portal_send::portal_gateway,
            request.link_id,
            &request.request_ref,
            request.record_id,
            now / 1000,
            now,
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(Into::into)
}

/// Resumes a send whose connection dropped, in the same run and session (#282).
#[tauri::command]
async fn vault_resume_send(
    store: State<'_, StoreHandle>,
    message_id: Uuid,
) -> CommandResult<portal_send::SendReply> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || {
        portal_send::resume(
            &store,
            session,
            &portal_send::portal_gateway,
            message_id,
            now_ms(),
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(Into::into)
}

/// The sent record, brought up to date from the portals where they answer (#282).
#[tauri::command]
async fn vault_sent_messages(
    store: State<'_, StoreHandle>,
) -> CommandResult<vault::sent_record::SentList> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || {
        let now = now_ms();
        portal_send::refresh(
            &store,
            session,
            &portal_send::portal_gateway,
            now / 1000,
            now,
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(Into::into)
}

#[tauri::command]
async fn vault_check_documents(
    store: State<'_, StoreHandle>,
) -> CommandResult<portal_pickup::CheckResult> {
    let store = store.pin();
    let session = store.portal_link_ticket();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.check_documents(session))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

#[tauri::command]
async fn vault_notification_status(
    store: State<'_, StoreHandle>,
    locale: Option<UiLocale>,
) -> CommandResult<document_notification_runtime::Status> {
    let store = store.pin();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.notification_status(locale))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))
}

/// "Show a test notice": the same generic notice an arrival shows, with a fixed sentence, so a
/// person can confirm Windows lets myCarlos notify. No vault data is read, nothing is recorded,
/// and a second press within a few seconds is refused.
#[tauri::command]
async fn vault_send_test_notice(
    store: State<'_, StoreHandle>,
) -> CommandResult<document_notification_runtime::TestNotice> {
    let store = store.pin();
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.send_test_notice())
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))
}

#[tauri::command]
async fn vault_set_notifications(
    store: State<'_, StoreHandle>,
    enabled: bool,
) -> CommandResult<document_notification_runtime::Status> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    let store = Arc::clone(store.arc());
    let status = tauri::async_runtime::spawn_blocking({
        let store = Arc::clone(&store);
        move || store.set_notifications(enabled)
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))??;
    // Tray notices need this switch (#230): the notice keys follow it.
    tray_notices::set_notices(status.enabled);
    sync_notice_keys_soon(&store);
    Ok(status)
}

/// This run's knowledge of iPhone push: the permission the plugin last reported and why the last
/// ask failed. In memory only.
#[cfg(target_os = "ios")]
fn iphone_push_state() -> &'static Arc<ios_push_handles::IosPushState> {
    static STATE: std::sync::OnceLock<Arc<ios_push_handles::IosPushState>> =
        std::sync::OnceLock::new();
    STATE.get_or_init(Default::default)
}

/// The iPhone Settings switch, as it stands: whether this is an iPhone, the patient's choice and
/// why notices are not coming. Asks the system nothing (it reads the permission without asking).
/// One function for every platform (the body differs inside), so the renderer's grant, the command
/// count and the store-pin check each see one command; anything but an iPhone answers "not an iPhone".
#[tauri::command]
async fn vault_iphone_push_status(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
) -> CommandResult<ios_push_handles::IphonePushStatus> {
    let store = store.pin();
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (&app, &store);
        Ok(ios_push_handles::IphonePushStatus::NOT_AN_IPHONE)
    }
    #[cfg(target_os = "ios")]
    {
        let state = Arc::clone(iphone_push_state());
        if let Ok(reply) = tauri_plugin_ios_push::permission(&app).await {
            if let Some(status) = reply.get("status").and_then(|s| s.as_str()) {
                state.record_permission(status);
            }
        }
        let store = Arc::clone(store.arc());
        let memory = ios_push_native::KeychainMemory(app);
        tauri::async_runtime::spawn_blocking(move || store.iphone_push_status(&state, &memory))
            .await
            .map_err(|_| VaultError::Storage)?
            .map_err(Into::into)
    }
}

/// Turns notices for a closed myCarlos on or off. The system's permission question, and Apple's
/// token, are asked for only when it is turned on. One function for every platform, as above.
#[tauri::command]
async fn vault_iphone_push_set(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    enabled: bool,
) -> CommandResult<ios_push_handles::IphonePushStatus> {
    let store = store.pin();
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (&app, &store, enabled);
        Ok(ios_push_handles::IphonePushStatus::NOT_AN_IPHONE)
    }
    #[cfg(target_os = "ios")]
    {
        let state = Arc::clone(iphone_push_state());
        let session = store.portal_link_ticket();
        let token = if enabled {
            // The vault that asks, read before the ask: what comes back is noted for it only.
            let asking = store.open_vault_id();
            match ios_push::request_token(&app).await {
                Ok(token) => {
                    state.record_token(asking);
                    Some(token)
                }
                Err(refusal) => {
                    state.record_refusal(asking, refusal);
                    None
                }
            }
        } else {
            None
        };
        let store = Arc::clone(store.arc());
        let memory = ios_push_native::KeychainMemory(app);
        tauri::async_runtime::spawn_blocking(move || {
            let (_, bound) = store.set_iphone_push(
                enabled,
                token.as_ref(),
                &state,
                &memory,
                session,
                &portal_client::api,
            )?;
            // Settings says so when no place for notices could be left at the portal, and the
            // Keychain keeps that across a restart (cleared when notices are turned off).
            store.settle_attention(session, enabled, &bound, &memory);
            store.iphone_push_status(&state, &memory)
        })
        .await
        .map_err(|_| VaultError::Storage)?
        .map_err(Into::into)
    }
}

/// Whether the iPhone's sound-route sheet can be shown, without showing it: the Record dialog
/// shows its route button only on `ready`. One function for every platform; anything but an
/// iPhone answers `notAnIphone`. Changes nothing in the app's audio session.
#[tauri::command]
async fn iphone_route_picker_probe(app: tauri::AppHandle) -> route_picker::RoutePickerState {
    #[cfg(not(target_os = "ios"))]
    {
        let _ = &app;
        route_picker::RoutePickerState::NotAnIphone
    }
    #[cfg(target_os = "ios")]
    {
        route_picker::from_plugin(tauri_plugin_ios_audio_route::probe(&app).await)
    }
}

/// Shows the sound-route sheet; the patient's tap on the Record dialog's button asked for it.
/// Answers as `iphone_route_picker_probe` does (`unavailable` if the system view cannot be
/// opened, and the page then removes its button).
#[tauri::command]
async fn iphone_route_picker_show(app: tauri::AppHandle) -> route_picker::RoutePickerState {
    #[cfg(not(target_os = "ios"))]
    {
        let _ = &app;
        route_picker::RoutePickerState::NotAnIphone
    }
    #[cfg(target_os = "ios")]
    {
        route_picker::from_plugin(tauri_plugin_ios_audio_route::show(&app).await)
    }
}

#[tauri::command]
async fn vault_set_automatic_document_checks(
    enabled: bool,
    store: tauri::State<'_, StoreHandle>,
) -> CommandResult<document_notification_runtime::Status> {
    let store = store.pin();
    require_unlocked(store.arc()).await?;
    let store = Arc::clone(store.arc());
    tauri::async_runtime::spawn_blocking(move || store.set_automatic_checks(enabled))
        .await
        .map_err(|_| VaultError::Storage)?
        .map_err(Into::into)
}

#[tauri::command]
async fn vault_change_passphrase(
    store: State<'_, StoreHandle>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: ChangePassphraseRequest,
) -> CommandResult<()> {
    let store = store.pin();
    // The current passphrase is checked as at unlock, and counted with it:
    // a vault left open must not let the passphrase be guessed without end.
    tried(
        throttle.inner(),
        Attempt::Unlock,
        Holds::of(&store),
        run_blocking(store.arc(), move |store| {
            let result =
                store.change_passphrase(&request.current_passphrase, &request.new_passphrase);
            request.current_passphrase.zeroize();
            request.new_passphrase.zeroize();
            result
        }),
    )
    .await
}

/// A recovery key on its way to the renderer, wiped from native memory once
/// it has been serialized. (The serialized response is Tauri's to free.)
struct ShownRecoveryKey(zeroize::Zeroizing<String>);

impl Serialize for ShownRecoveryKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// The one place a key leaves the native side: the new recovery key, shown
/// once so that the patient can write it down. The current passphrase
/// authorizes it, as it does a passphrase change.
#[tauri::command]
async fn vault_recovery_key_begin(
    store: State<'_, StoreHandle>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: PassphraseRequest,
) -> CommandResult<ShownRecoveryKey> {
    let store = store.pin();
    // As for a passphrase change: the passphrase is counted with unlock's.
    tried(
        throttle.inner(),
        Attempt::Unlock,
        Holds::of(&store),
        run_blocking(store.arc(), move |store| {
            let result = store
                .begin_recovery_key(&request.passphrase)
                .map(ShownRecoveryKey);
            request.passphrase.zeroize();
            result
        }),
    )
    .await
}

/// The button of a native confirmation that closes it and changes nothing.
#[cfg(test)]
const NATIVE_CANCEL: &str = "Cancel";

/// Asks in a trusted native dialog, which page code cannot press, before
/// something that cannot be undone. Blocks until it is answered.
///
/// The first button keeps things as they are: on Windows and macOS it is
/// the Enter/Return default, and a dialog can appear while the patient is
/// typing. Linux has no explicit default and needs device testing. The button
/// that goes ahead comes second, and Cancel, which does what the first does,
/// third. macOS assigns both safe keyboard shortcuts explicitly, independently
/// of these localized titles.
///
/// Three buttons, though two do the same, because each slot has a meaning
/// of its own on some platform. With two buttons and the safe one first,
/// the button that goes ahead would take the slot that Android reports
/// for the back button and a tap outside. The third keeps that platform
/// cancellation role; macOS assigns its keyboard equivalent explicitly.
///
/// On a computer the dialog is given the app's window. On Windows and
/// macOS it then cannot end up behind it, and macOS shows it as an alert of
/// the window, whose keys are the documented ones. The Linux dialogs take
/// no notice of the window.
fn confirmed_natively<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    title: &str,
    message: impl Into<String>,
    keep: &str,
    go_ahead: &str,
    cancel: &str,
) -> bool {
    // The dialog reports these words as answers of its own, not as the
    // button that was given them.
    if !native_labels_safe(keep, go_ahead, cancel) {
        return false;
    }
    let message = message.into();
    #[cfg(target_os = "macos")]
    {
        return native_confirmation_macos::confirm(app, title, &message, keep, go_ahead, cancel);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let dialog = app
            .dialog()
            .message(message)
            .title(title)
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNoCancelCustom(
                keep.to_owned(),
                go_ahead.to_owned(),
                cancel.to_owned(),
            ));
        #[cfg(desktop)]
        let dialog = match app.get_webview_window(MAIN_WINDOW) {
            Some(window) => dialog.parent(&window),
            None => dialog,
        };
        agreed_natively(&dialog.blocking_show_with_result(), go_ahead)
    }
}

/// The label of the app's one window, which is the default one.
#[cfg(desktop)]
const MAIN_WINDOW: &str = "main";

/// A native file dialog owned by the app's window. Every file picker and save dialog of the app
/// is opened through this and never through `app.dialog().file()`: with no owner, Windows shows
/// the picker as a separate top-level window that is not modal to the app, so the patient can
/// carry on in the app behind it, lose it behind the window or in the taskbar, and leave the
/// operation waiting on a dialog that looks closed. Owned, it stays above the window and
/// blocks it. No timeout is added: a patient may leave a dialog open as long as they like.
fn file_dialog(app: &tauri::AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file();
    #[cfg(desktop)]
    let dialog = match app.get_webview_window(MAIN_WINDOW) {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    };
    dialog
}

/// `file_dialog` for every "Save as": opened in the person's Documents folder, never in the
/// folder the system last used. That could be the folder that holds the vault, where a save is
/// refused, and an export that was refused for where it was going looked like a typing mistake
/// (#360 export error 19). Every save picker goes through here; a source-scan test pins it.
fn save_dialog(app: &tauri::AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let dialog = file_dialog(app);
    match app.path().document_dir() {
        Ok(folder) => dialog.set_directory(folder),
        Err(_) => dialog,
    }
}

/// Only the button that goes ahead counts as agreement: not the first
/// button, a closed dialog, or an answer the dialog could not give.
#[cfg(any(test, not(target_os = "macos")))]
fn agreed_natively(answer: &MessageDialogResult, go_ahead: &str) -> bool {
    matches!(answer, MessageDialogResult::Custom(label) if label == go_ahead)
}

/// What the native confirmation says before a new recovery key takes the
/// place of the one the vault has.
#[cfg(test)]
const REPLACE_RECOVERY_KEY_WARNING: &str = "Your current recovery key will stop working once the new one is saved: a kit you saved or printed for it will no longer open this vault. Backups saved before now still open with the passphrase or recovery key they were saved with, the current key among them; once this is done, myCarlos says what to do about them. Before you continue, make sure you have written down or saved the new key. If you did not ask to replace your recovery key, choose Keep current key.";

impl ConfirmRecoveryKeyRequest {
    fn groups(&self) -> Vec<(usize, &str)> {
        self.groups
            .iter()
            .map(|group| (group.index, group.value.as_str()))
            .collect()
    }
}

impl Drop for ConfirmRecoveryKeyRequest {
    fn drop(&mut self) {
        for group in &mut self.groups {
            group.value.zeroize();
        }
    }
}

/// Makes the recovery key being set up the vault's. Replacing a key the
/// vault already has shuts the earlier one out, so, as for a reset, a
/// trusted native dialog confirms that first; the renderer's own check of
/// the key is not enough. Returns nothing if the patient cancelled there.
#[tauri::command]
async fn vault_recovery_key_confirm(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    request: ConfirmRecoveryKeyRequest,
    locale: Option<UiLocale>,
) -> CommandResult<Option<VaultSnapshot>> {
    let store = store.pin();
    let locale = locale.unwrap_or_default();
    let title = locale.text(MessageId::NativeRecoveryTitle)?;
    let warning = locale.text(MessageId::NativeRecoveryWarning)?;
    let keep = locale.text(MessageId::NativeRecoveryKeep)?;
    let replace = locale.text(MessageId::NativeRecoveryReplace)?;
    let cancel = locale.text(MessageId::NativeCancel)?;
    run_blocking(store.arc(), move |store| {
        confirm_recovery_key_asking(store, &request.groups(), now_ms, || {
            confirmed_natively(&app, &title, warning, &keep, &replace, &cancel)
        })
    })
    .await
}

/// A catalogue error cannot turn a safe or cancel response into consent.
fn native_labels_safe(keep: &str, go_ahead: &str, cancel: &str) -> bool {
    !keep.trim().is_empty()
        && !go_ahead.trim().is_empty()
        && !cancel.trim().is_empty()
        && keep != go_ahead
        && keep != cancel
        && go_ahead != cancel
        && !["Yes", "No", "Ok", "Cancel"].contains(&go_ahead)
}

/// What `vault_recovery_key_confirm` decides, apart from the dialog, which
/// `confirm` shows: whether it answered yes.
fn confirm_recovery_key_asking(
    store: &VaultStore,
    groups: &[(usize, &str)],
    now_ms: impl FnOnce() -> u64,
    confirm: impl FnOnce() -> bool,
) -> Result<Option<VaultSnapshot>, VaultError> {
    // A mistyped answer is refused before anything is asked.
    let replaces = store.check_recovery_key(groups)?;
    // Held until the key is stored, for as long as a hold lasts, so that
    // the automatic lock does not fall while the dialog is read: it would
    // forget the key being set up, and the patient would press "Replace
    // key" to a vault that had locked.
    let _open = ActivityHold::new(store.idle());
    // A vault's first key replaces nothing, and is not asked about.
    if replaces && !confirm() {
        return Ok(None);
    }
    // Stored only if the key being set up, and whether it replaces one, are
    // still what the patient was asked about.
    store
        .confirm_recovery_key_replacing(groups, now_ms(), replaces)
        .map(Some)
}

/// The short label of the recovery key being set up, for the kit the page
/// prints. Not secret.
#[tauri::command]
async fn vault_recovery_key_label(store: State<'_, StoreHandle>) -> CommandResult<String> {
    let store = store.pin();
    run_blocking(store.arc(), VaultStore::pending_recovery_key_label).await
}

/// Saves the kit for the recovery key being set up to a file the patient
/// picks. Returns false if the picker was cancelled.
#[tauri::command]
async fn vault_recovery_kit_save(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    locale: Option<UiLocale>,
) -> CommandResult<bool> {
    let store = store.pin();
    let locale = locale.unwrap_or_default();
    // Nothing is asked for unless a key is waiting to be confirmed.
    let name = run_blocking(store.arc(), |store| store.recovery_kit_name(now_ms())).await?;
    // Held until the kit is written, so that the automatic lock cannot fall
    // between the picker closing and the write.
    let _open = ActivityHold::new(store.idle());
    let dialog = app.clone();
    let destination = tauri::async_runtime::spawn_blocking(move || {
        save_dialog(&dialog)
            .set_file_name(name)
            .blocking_save_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    let Some(destination) = destination else {
        return Ok(false);
    };
    if let Ok(path) = destination.clone().into_path() {
        return run_blocking(store.arc(), move |store| {
            store
                .save_recovery_kit_in(&path, now_ms(), locale)
                .map(|()| true)
        })
        .await;
    }
    // Android content providers return a URI rather than a path.
    run_blocking(store.arc(), move |store| {
        use std::io::Write as _;
        let kit = store.recovery_kit_in(now_ms(), locale)?;
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        let mut output = app
            .fs()
            .open(destination, options)
            .map_err(|_| VaultError::Storage)?;
        output.write_all(kit.as_bytes())?;
        Ok(true)
    })
    .await
}

#[tauri::command]
async fn vault_recovery_key_cancel(store: State<'_, StoreHandle>) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), |store| {
        store.cancel_recovery_key();
        Ok(())
    })
    .await
}

/// "Forgot your passphrase?": opens the vault whose username is typed with its recovery key and
/// sets a new passphrase (#489). The vault is found as `vault_unlock_named` finds it
/// (`VaultSlots::recover_named`): an unknown username, a vault that cannot be read and a wrong key
/// are one answer, and every attempt is one counted recovery-key try, taken before the lookup.
#[tauri::command]
async fn vault_recover(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    received: State<'_, Arc<ReceivedFiles>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: RecoverRequest,
) -> CommandResult<RecoverResponse> {
    let store = store.pin();
    supplied_vault_name(&request.name)?;
    // iOS: no vault is created or opened while the data folder cannot be kept out of device
    // backups; the flag is set again on every attempt (backup_exclusion.rs).
    backup_exclusion::ensure().map_err(PublicError::from)?;
    let started = desktop_background::opening_epoch();
    let relock = Arc::clone(picks.inner());
    let picks = Arc::clone(picks.inner());
    let received = Arc::clone(received.inner());
    let back_received = Arc::clone(&received);
    let vaults = store.clone();
    let (opened, passphrase_replaced) = tried_with_holds(
        throttle.inner(),
        Attempt::RecoveryKey,
        |(opened, _): &(Arc<VaultStore>, bool)| Holds::of(&store.with_store(Arc::clone(opened))),
        async move {
            let name = zeroize::Zeroizing::new(std::mem::take(&mut request.name));
            let key = zeroize::Zeroizing::new(std::mem::take(&mut request.recovery_key));
            let passphrase = zeroize::Zeroizing::new(std::mem::take(&mut request.new_passphrase));
            drop(request);
            tauri::async_runtime::spawn_blocking(move || {
                vaults
                    .recover_named(&name, &key, &passphrase, || {
                        cancel_native_pdf(&app);
                        stop_work_for_switch(&picks, &received)
                    })
                    // As for unlock: a pick from the session that ended stays there.
                    .inspect(|_| {
                        picks.clear();
                        cloud_ai_on_lock();
                    })
            })
            .await
            .map_err(|_| PublicError::from(VaultError::Storage))?
            .map_err(Into::into)
        },
    )
    .await?;
    refuse_moved_unlock_closed_meanwhile(&opened, &store, &relock, &back_received, started).await?;
    after_open(&opened, &store.all());
    Ok(RecoverResponse {
        passphrase_replaced,
        snapshot: run_blocking(&opened, VaultStore::snapshot).await?,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupPickRequest {
    /// Today's date on the patient's own calendar, `YYYY-MM-DD`.
    #[serde(default)]
    local_date: Option<String>,
}

/// Whether `text` reads as a date, `YYYY-MM-DD`: digits and two dashes,
/// nothing that could reach a file name otherwise.
fn is_plain_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// The name a single-document export suggests in the save dialog: "Document <date>" plus the
/// document's own extension, never the document's name, which can be a person's, a clinic's or a
/// test's name and is then written in the clear beside a plain copy. The dialog stays editable,
/// so a patient who wants the original name can type it. The date is the patient's own day where
/// the renderer gives one that reads as a date, else the UTC date. The suffix is kept, with its
/// own case, only when it is a kind the vault stores (`EXPORT_NAME_KINDS`): any other dotted end
/// of a name is part of the name ("Dr.Smith", "J.Lopez", "Lab results 14.30"), not a kind, and
/// would put it back in the file name.
fn export_suggested_name(display_name: &str, local_date: Option<&str>, now_ms: u64) -> String {
    /// The kinds of document the vault stores, as file name suffixes (case does not matter).
    const EXPORT_NAME_KINDS: [&str; 5] = ["pdf", "jpg", "jpeg", "png", "mp4"];
    let date = local_date
        .filter(|date| is_plain_date(date))
        .map_or_else(|| vault::utc_date_text(now_ms), str::to_owned);
    match display_name.rsplit_once('.') {
        Some((_, extension))
            if EXPORT_NAME_KINDS
                .iter()
                .any(|kind| extension.eq_ignore_ascii_case(kind)) =>
        {
            format!("Document {date}.{extension}")
        }
        _ => format!("Document {date}"),
    }
}

/// What a saved backup was: the name of the file written, where the
/// platform says it, and how many bytes it holds, which tells a complete
/// file from an empty or partial one.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedBackup {
    name: Option<String>,
    bytes: Option<u64>,
}

/// Counts what passes through it.
struct Counted<W> {
    inner: W,
    bytes: Arc<AtomicU64>,
}

impl<W: std::io::Write> std::io::Write for Counted<W> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buffer)?;
        self.bytes.fetch_add(written as u64, Ordering::Relaxed);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Runs a command that tries a secret for `attempt`: refused, before any
/// work, while the wait after earlier wrong tries runs. The try is counted
/// before it runs, so that tries sent together cannot all pass; a wrong
/// passphrase or recovery key then stays counted, the right one clears the
/// count, and anything else (a key mistyped in its check characters, a
/// storage error) is taken back off it, with the time of the wrong try
/// before it, unless another try has counted since. `command` is only the
/// check of the secret: what follows a right one (reading the vault's state)
/// runs after it, so that its failure does not leave the count.
async fn tried<T>(
    throttle: &Arc<AttemptThrottle>,
    attempt: Attempt,
    holds: Holds,
    command: impl std::future::Future<Output = CommandResult<T>>,
) -> CommandResult<T> {
    tried_with_holds(throttle, attempt, |_| holds, command).await
}

async fn tried_with_holds<T>(
    throttle: &Arc<AttemptThrottle>,
    attempt: Attempt,
    holds: impl FnOnce(&T) -> Holds,
    command: impl std::future::Future<Output = CommandResult<T>>,
) -> CommandResult<T> {
    // A try the app is killed during stays counted: that must not be a way
    // round the count.
    let now = now_ms();
    let started = on_throttle(throttle, move |throttle| throttle.begin(attempt, now))
        .await?
        .map_err(PublicError::wait)?;
    let result = command.await;
    let now = now_ms();
    // A right secret clears the counts only when the device holds one vault: with several, it
    // opens one of them and says nothing of guesses at the others (#562 review F1).
    let holds = result.as_ref().ok().map(holds);
    let alone = match holds {
        Some(holds) => holds.alone_on_device().await,
        None => false,
    };
    let outcome = match &result {
        Ok(_) if alone => Outcome::Right,
        Ok(_) => Outcome::RightWithOthers,
        Err(error) if matches!(error.code, "wrong_passphrase" | "wrong_recovery_key") => {
            Outcome::Wrong
        }
        Err(_) => Outcome::Neither,
    };
    // A settle lost to a failed thread leaves the try counted, as a kill does.
    let _ = on_throttle(throttle, move |throttle| {
        throttle.settle(attempt, started, outcome, now)
    })
    .await;
    result
}

/// The vaults the device holds, as a command that tries a secret sees them: what decides whether a
/// right secret may clear the counts (`tried`). A command that has a vault store passes
/// [`Holds::of`] its handle.
struct Holds(StoreHandle);

impl Holds {
    fn of(store: &StoreHandle) -> Self {
        let store = store.pin();
        Self(store)
    }

    /// Whether the vault this handle is on is the only vault there is, asked AFTER the command ran
    /// (a vault added while it ran is seen, #562 review). A doubt leaves the counts: see
    /// [`device_is_alone`].
    async fn alone_on_device(self) -> bool {
        device_is_alone(&self.0).await
    }
}

/// Whether the vault `store` is on is the only vault the device has: no other listed vault that
/// exists (or cannot be told not to: `other_vault_exists`) and no unlisted one either (a vault an
/// add made whose name was not written, or one a lost registry left: `unlisted_vault_exists`). The
/// list of vaults is read now, not when the command began. A check that could not run is "not
/// alone": a doubt leaves the counts as they were.
async fn device_is_alone(store: &StoreHandle) -> bool {
    let store = store.pin();
    let (this, all, source) = (Arc::clone(store.arc()), store.all(), store.clone());
    tauri::async_runtime::spawn_blocking(move || {
        !other_vault_exists(&this, &all) && !source.unlisted_vault_exists()
    })
    .await
    .unwrap_or(false)
}

/// The vault the counts were about is gone or replaced: its counts go too, **but only when it was
/// the only vault on the device** (#357 4c). With several vaults the counts are about the device,
/// not about one vault: a vault made, set aside or restored while another exists must not be a way
/// to start the counter again. A vault that cannot be read is taken to exist, so a doubt leaves the
/// counts as they were.
async fn forget_vault(throttle: &Arc<AttemptThrottle>, store: &StoreHandle) {
    let store = store.pin();
    if !device_is_alone(&store).await {
        return;
    }
    let now = now_ms();
    // A clear lost to a failed thread leaves the counts as they were.
    let _ = on_throttle(throttle, move |throttle| throttle.forget_vault(now)).await;
}

/// Whether any vault of the device other than `this` exists (or cannot be told not to).
fn other_vault_exists(this: &Arc<VaultStore>, all: &[Arc<VaultStore>]) -> bool {
    all.iter()
        .filter(|other| !Arc::ptr_eq(other, this))
        .any(|other| !matches!(other.status(), Ok(VaultStatus::Absent)))
}

/// Runs `work` on the throttle away from the async runtime, as it reads and
/// writes its file.
async fn on_throttle<R, F>(throttle: &Arc<AttemptThrottle>, work: F) -> CommandResult<R>
where
    R: Send + 'static,
    F: FnOnce(&AttemptThrottle) -> R + Send + 'static,
{
    let throttle = Arc::clone(throttle);
    tauri::async_runtime::spawn_blocking(move || work(&throttle))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))
}

/// Asks where to save an encrypted backup. The backup itself is written by
/// `vault_backup_picked`, so that the renderer can treat it as a transfer.
#[tauri::command]
async fn vault_backup_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: BackupPickRequest,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let session = picks.session();
    // Named by the patient's own date where the renderer gives one that
    // reads as a date, else by the UTC date.
    let date = request
        .local_date
        .as_deref()
        .filter(|date| is_plain_date(date))
        .map_or_else(|| vault::utc_date_text(now_ms()), str::to_owned);
    // Nothing is asked for unless there is a writable vault to back up.
    run_blocking(store.arc(), |store| match store.snapshot()?.recovery {
        None => Ok(()),
        Some(_) => Err(VaultError::RecoveryMode),
    })
    .await?;
    let name = run_blocking(store.arc(), move |store| store.backup_file_name(&date)).await?;
    let _open = ActivityHold::new(store.idle());
    let destination = tauri::async_runtime::spawn_blocking(move || {
        save_dialog(&app).set_file_name(name).blocking_save_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    Ok(destination.map(|destination| picks.backups.store(session, destination)))
}

/// "Not now" on the backup reminder: it stays away for 14 days from the patient's own `localDate`
/// (`YYYY-MM-DD`), or fails, so the page does not promise a pause that was not kept.
#[tauri::command]
async fn vault_backup_reminder_snooze(
    store: State<'_, StoreHandle>,
    local_date: String,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.snooze_backup_reminder(&local_date)
    })
    .await
}

/// How big a backup would be, and how much of it is video, asked before the
/// patient chooses where to save it.
#[tauri::command]
async fn vault_backup_size(store: State<'_, StoreHandle>) -> CommandResult<vault::BackupSize> {
    let store = store.pin();
    run_blocking(store.arc(), |store| store.backup_size()).await
}

/// The records a backup was made without the file of, for the Hidden list to say
/// why a video's file is missing: those whose latest history event is "hidden,
/// left out of the backup".
#[tauri::command]
async fn vault_left_out_records(store: State<'_, StoreHandle>) -> CommandResult<Vec<Uuid>> {
    let store = store.pin();
    run_blocking(store.arc(), |store| store.left_out_records()).await
}

#[tauri::command]
async fn vault_backup_picked(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: BackupWriteRequest,
) -> CommandResult<SavedBackup> {
    let store = store.pin();
    let leave_videos_out = request.leave_videos_out;
    let local_day = request
        .local_date
        .as_deref()
        .and_then(vault::day_of_date_text);
    let store = store.pin();
    let destination = picks
        .backups
        .take(request.pick_id, picks.session())
        .ok_or(VaultError::NotFound)?;
    if let Ok(path) = destination.clone().into_path() {
        // The name the patient gave it, or the one they saved over, for the
        // steps that follow a key replacement: the file to keep.
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        // Written beside the destination and renamed over it only once
        // complete: a failure leaves nothing there.
        return run_blocking(store.arc(), move |store| {
            store.backup_atomic_with(&path, now_ms(), leave_videos_out, local_day)?;
            Ok(SavedBackup {
                name,
                bytes: std::fs::metadata(&path).ok().map(|metadata| metadata.len()),
            })
        })
        .await
        .map_err(|error| error.of_backup(BackupDestination::Path));
    }
    // Android content providers return a URI rather than a path, and no
    // name. A backup holds only ciphertext, so a partial one left by a
    // failure is not readable, only incomplete, and restoring it is
    // refused. Whether the document was opened, and so emptied, decides
    // what a failure says may be left there.
    let emptied = Arc::new(AtomicBool::new(false));
    let opened = Arc::clone(&emptied);
    let bytes = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&bytes);
    run_blocking(store.arc(), move |store| {
        // Opening the document empties it, and it may be an earlier backup:
        // find a document that cannot be backed up before that.
        let plan = store.plan_backup(leave_videos_out)?;
        store.verify_for_backup_planned(&plan)?;
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        let opening = Opening::new(store.idle());
        let place = destination.to_string();
        let output = app
            .fs()
            .open(destination, options)
            .map_err(|_| VaultError::Storage)?;
        opened.store(true, Ordering::Release);
        drop(opening);
        store.backup_planned(
            std::io::BufWriter::new(Counted {
                inner: output,
                bytes: counted,
            }),
            now_ms(),
            &plan,
        )?;
        store.record_backup_saved(&place, leave_videos_out, local_day);
        Ok(())
    })
    .await
    .map(|()| SavedBackup {
        name: None,
        bytes: Some(bytes.load(Ordering::Relaxed)),
    })
    .map_err(|error| {
        error.of_backup(if emptied.load(Ordering::Acquire) {
            BackupDestination::ProviderEmptied
        } else {
            BackupDestination::ProviderUntouched
        })
    })
}

/// What a person's export needs once it has been prepared: who, whether the history excerpt
/// goes, and the key the package is made under. The key is held only here, and zeroed when
/// the last copy goes.
#[derive(Clone)]
struct PendingProfileExport {
    profile_id: Uuid,
    include_history: bool,
    secret: ProfileExportSecret,
}

#[derive(Clone)]
enum ProfileExportSecret {
    Key(Zeroizing<[u8; 16]>),
    Passphrase(Zeroizing<String>),
}

impl ProfileExportSecret {
    fn as_secret(&self) -> vault::PackageSecret<'_> {
        match self {
            Self::Key(key) => vault::PackageSecret::Key(key),
            Self::Passphrase(passphrase) => vault::PackageSecret::Passphrase(passphrase),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileExportPrepareRequest {
    profile_id: Uuid,
    include_history: bool,
    /// A passphrase the patient typed for the package. None: a key is generated.
    #[serde(default)]
    passphrase: Option<String>,
}

/// What a person's export holds, in counts. Names no document.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileExportSummary {
    documents: usize,
    hidden: usize,
    folders: usize,
    ai_answers: usize,
    with_clinic_evidence: usize,
    left_out_damaged: usize,
    /// Of the folders, those the patient hid, which arrive hidden with their documents (#574).
    hidden_folders: usize,
    evidence_left_out: usize,
    history_entries: usize,
    plaintext_bytes: u64,
}

impl From<&vault::ExportReport> for ProfileExportSummary {
    fn from(report: &vault::ExportReport) -> Self {
        Self {
            documents: report.documents,
            hidden: report.hidden,
            folders: report.folders,
            ai_answers: report.ai_answers,
            with_clinic_evidence: report.with_clinic_evidence,
            left_out_damaged: report.left_out_damaged,
            hidden_folders: report.hidden_folders,
            evidence_left_out: report.evidence_left_out,
            history_entries: report.history_entries,
            plaintext_bytes: report.plaintext_bytes,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileExportPrepared {
    export_id: Uuid,
    /// The generated key as it is shown (7 groups of 4), once; none when the patient typed a
    /// passphrase of their own. It is not stored in the vault: lost, the person exports again.
    generated_key: Option<ShownPackageKey>,
    summary: ProfileExportSummary,
}

/// A generated handover key on its way to the renderer, wiped from native memory once it has
/// been serialized, as [`ShownRecoveryKey`] is (#695). (The serialized response is Tauri's to free.)
struct ShownPackageKey(Zeroizing<String>);

impl Serialize for ShownPackageKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// A pick made earlier, asked for by its id (the handover export's save step).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfilePickRequest {
    pick_id: Uuid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileExportPickRequest {
    export_id: Uuid,
    #[serde(default)]
    local_date: Option<String>,
}

/// What a saved handover file was: its name where the platform says it, its size, and what it holds.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedProfileExport {
    name: Option<String>,
    bytes: Option<u64>,
    summary: ProfileExportSummary,
}

/// Prepares one person's export (#360): says what it would hold and makes the key. Nothing is
/// written. A typed passphrase is checked here, so a weak one, or the vault's own, is refused
/// before anything is asked.
#[tauri::command]
async fn vault_profile_export_prepare(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ProfileExportPrepareRequest,
) -> CommandResult<ProfileExportPrepared> {
    let store = store.pin();
    let session = picks.session();
    let options = vault::ExportOptions {
        include_history: request.include_history,
    };
    let profile_id = request.profile_id;
    let (secret, generated_key) = match request.passphrase {
        Some(passphrase) => {
            let passphrase = Zeroizing::new(passphrase);
            let typed = passphrase.clone();
            run_blocking(store.arc(), move |store| {
                store.check_package_passphrase(profile_id, &typed)
            })
            .await?;
            (ProfileExportSecret::Passphrase(passphrase), None)
        }
        None => {
            let (key, text) = vault::generate_package_key();
            (ProfileExportSecret::Key(key), Some(ShownPackageKey(text)))
        }
    };
    let report = run_blocking(store.arc(), move |store| {
        store.profile_export_preview(profile_id, options)
    })
    .await?;
    let pending = PendingProfileExport {
        profile_id,
        include_history: request.include_history,
        secret,
    };
    // A lock during the checks (a passphrase derivation takes seconds) ended the session: the
    // key is not kept for one that is gone.
    if picks.session() != session {
        return Err(VaultError::Locked.into());
    }
    Ok(ProfileExportPrepared {
        export_id: picks.profile_exports.store(session, pending),
        generated_key,
        summary: ProfileExportSummary::from(&report),
    })
}

/// Asks where to save a prepared export. The file name is generic: it names no person.
#[tauri::command]
async fn vault_profile_export_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ProfileExportPickRequest,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let session = picks.session();
    // The patient reads the key off the screen and may take a while; the preparation keeps
    // as long as a text preview does.
    let pending = picks
        .profile_exports
        .peek_within(request.export_id, session, TEXT_TICKET_TTL)
        .ok_or(VaultError::NotFound)?;
    let date = request
        .local_date
        .as_deref()
        .filter(|date| is_plain_date(date))
        .map_or_else(|| vault::utc_date_text(now_ms()), str::to_owned);
    // Nothing is asked for unless there is a writable vault.
    run_blocking(store.arc(), |store| match store.snapshot()?.recovery {
        None => Ok(()),
        Some(_) => Err(VaultError::RecoveryMode),
    })
    .await?;
    let name = format!("mycarlos-handover-{date}.mycarlosprofile");
    let _open = ActivityHold::new(store.idle());
    let destination = tauri::async_runtime::spawn_blocking(move || {
        save_dialog(&app).set_file_name(name).blocking_save_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    let Some(destination) = destination else {
        return Ok(None);
    };
    // The preparation is spent by the pick that takes it: two picks of one preparation do not
    // make two destinations under one key. And a lock while the dialog was open ended the
    // session: nothing is stored for one that is gone.
    if picks.session() != session
        || picks
            .profile_exports
            .take_within(request.export_id, session, TEXT_TICKET_TTL)
            .is_none()
    {
        return Err(VaultError::NotFound.into());
    }
    Ok(Some(
        picks
            .profile_export_picks
            .store(session, (pending, destination)),
    ))
}

/// Writes the prepared export to the place chosen: read back with its key and checked before
/// it replaces anything.
#[tauri::command]
async fn vault_profile_export_picked(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ProfilePickRequest,
) -> CommandResult<SavedProfileExport> {
    let store = store.pin();
    let (pending, destination) = picks
        .profile_export_picks
        .take(request.pick_id, picks.session())
        .ok_or(VaultError::NotFound)?;
    let options = vault::ExportOptions {
        include_history: pending.include_history,
    };
    if let Ok(path) = destination.clone().into_path() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        return run_blocking(store.arc(), move |store| {
            let report = store.export_profile_atomic(
                pending.profile_id,
                options,
                pending.secret.as_secret(),
                &path,
                now_ms(),
            )?;
            Ok(SavedProfileExport {
                name,
                bytes: std::fs::metadata(&path).ok().map(|metadata| metadata.len()),
                summary: ProfileExportSummary::from(&report),
            })
        })
        .await;
    }
    // Android content providers give a document, not a path: it is opened for reading and
    // writing, written, and read back in place. (A failure may leave the document empty:
    // nothing is renamed over it, so nothing earlier survives there.)
    let place = destination.to_string();
    run_blocking(store.arc(), move |store| {
        // Every refusal first: opening the document empties it.
        store.check_export(pending.profile_id, pending.secret.as_secret())?;
        let mut options_open = OpenOptions::new();
        options_open
            .read(true)
            .write(true)
            .create(true)
            .truncate(true);
        let opening = Opening::new(store.idle());
        let mut file = app
            .fs()
            .open(destination, options_open)
            .map_err(|_| VaultError::Storage)?;
        drop(opening);
        let report = store.export_profile_to_open_file(
            pending.profile_id,
            options,
            pending.secret.as_secret(),
            &mut file,
            &place,
            now_ms(),
        )?;
        let bytes = file.metadata().ok().map(|metadata| metadata.len());
        Ok(SavedProfileExport {
            name: None,
            bytes,
            summary: ProfileExportSummary::from(&report),
        })
    })
    .await
}

/// Asks which handover file to read (#360). Nothing is read until the patient gives its key.
#[tauri::command]
async fn vault_profile_import_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let session = picks.session();
    // Only into a vault that can take it.
    run_blocking(store.arc(), |store| match store.snapshot()?.recovery {
        None => Ok(()),
        Some(_) => Err(VaultError::RecoveryMode),
    })
    .await?;
    let _open = ActivityHold::new(store.idle());
    // No filter: a phone's picker filters by file type, and a handover file has none it knows.
    let source =
        tauri::async_runtime::spawn_blocking(move || file_dialog(&app).blocking_pick_file())
            .await
            .map_err(|_| PublicError::from(VaultError::Storage))?;
    let Some(source) = source else {
        return Ok(None);
    };
    if picks.session() != session {
        return Err(VaultError::Locked.into());
    }
    Ok(Some(picks.profile_imports.store(session, source)))
}

/// A handover file opened for reading and seeking: a regular file, opened without following a
/// link or waiting on a pipe or a device, or the document an Android provider gives.
///
/// Read through `PickedReader`: a cloud folder's file (OneDrive) opens before it is downloaded,
/// so being offline shows only at a read, and that failure is said of the file
/// (`PickedFileNotRead`), never of the vault's storage (#7).
fn open_profile_import_source(
    app: &tauri::AppHandle,
    source: tauri_plugin_fs::FilePath,
) -> Result<std::io::BufReader<vault::PickedReader<std::fs::File>>, VaultError> {
    let picked = |file| std::io::BufReader::new(vault::PickedReader(file));
    if let Ok(path) = source.clone().into_path() {
        return vault::open_picked_read(&path)
            .map(picked)
            .map_err(|_| VaultError::Invalid);
    }
    let mut options = OpenOptions::new();
    options.read(true);
    app.fs()
        .open(source, options)
        .map(picked)
        .map_err(|_| VaultError::Invalid)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileImportKeyRequest {
    pick_id: Uuid,
}

/// Whether the chosen file opens with a generated key or a typed passphrase, from its header
/// alone: so that the screen asks for the right one. Says "newer" for a file from a newer
/// myCarlos, and `invalid` for anything that is not a handover file.
#[tauri::command]
async fn vault_profile_import_key_kind(
    app: tauri::AppHandle,
    picks: State<'_, Arc<PendingPicks>>,
    request: ProfileImportKeyRequest,
) -> CommandResult<&'static str> {
    let source = picks
        .profile_imports
        .peek_within(request.pick_id, picks.session(), TEXT_TICKET_TTL)
        .ok_or(VaultError::NotFound)?;
    tauri::async_runtime::spawn_blocking(move || {
        let file = open_profile_import_source(&app, source)?;
        match vault::package_key_kind(file)? {
            vault::PackageKeyKind::Key => Ok("key"),
            vault::PackageKeyKind::Passphrase => Ok("passphrase"),
        }
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(|error: VaultError| error.into())
}

/// What opens a file, as typed: a key is read (case, spaces and dashes do not matter) and its
/// check characters catch a typo before anything is tried; a recovery key typed here is said
/// to be one. The distinct codes are for the screen to word; their message is the generic one
/// until it does.
enum ProfileImportSecretValue {
    Key(Zeroizing<[u8; 16]>),
    Passphrase(Zeroizing<String>),
}

impl ProfileImportSecretValue {
    /// The key or the passphrase a patient typed for a handover file: exactly one.
    fn parse(key: Option<String>, passphrase: Option<String>) -> Result<Self, PublicError> {
        // Wrapped before anything is decided, so that a refusal (both given, or neither) wipes
        // them too (#695).
        let key = key.map(Zeroizing::new);
        let passphrase = passphrase.map(Zeroizing::new);
        match (key, passphrase) {
            (Some(text), None) => vault::parse_package_key(&text)
                .map(Self::Key)
                .map_err(|error| {
                    let mut public = PublicError::from(VaultError::Invalid);
                    public.code = match error {
                        vault::PackageError::RecoveryKeyEntered => "package_key_is_recovery_key",
                        _ => "package_key_typo",
                    };
                    public
                }),
            (None, Some(passphrase)) => Ok(Self::Passphrase(passphrase)),
            _ => Err(VaultError::Invalid.into()),
        }
    }

    fn as_secret(&self) -> vault::PackageSecret<'_> {
        match self {
            Self::Key(key) => vault::PackageSecret::Key(key),
            Self::Passphrase(passphrase) => vault::PackageSecret::Passphrase(passphrase),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileImportInspectRequest {
    pick_id: Uuid,
    today: String,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    passphrase: Option<String>,
}

// Wiped however the command ends, a pick that is gone included (#695).
impl Drop for ProfileImportInspectRequest {
    fn drop(&mut self) {
        self.key.zeroize();
        self.passphrase.zeroize();
    }
}

/// A person this vault already holds, from the same file or the same documents.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileAlreadyHere {
    profile_id: Uuid,
    /// "package" (the same file) or "content" (the same original PDFs).
    by: &'static str,
    matching_documents: usize,
}

impl From<vault::AlreadyHere> for ProfileAlreadyHere {
    fn from(found: vault::AlreadyHere) -> Self {
        Self {
            profile_id: found.profile_id,
            by: match found.by {
                vault::DuplicateBy::Package => "package",
                vault::DuplicateBy::Content => "content",
            },
            matching_documents: found.matching_documents,
        }
    }
}

/// What a handover file holds, as its person's label and counts. Names no document.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileImportPreview {
    exported_at_ms: u64,
    display_name: String,
    full_name: Option<String>,
    birth_date: Option<String>,
    previous_full_names: Vec<String>,
    previous_names_too_many: bool,
    documents: usize,
    hidden: usize,
    folders: usize,
    ai_answers: usize,
    with_clinic_evidence: usize,
    history_entries: usize,
    plaintext_bytes: u64,
    already_here: Option<ProfileAlreadyHere>,
}

/// Opens the chosen file with its key and says what it holds and whether this vault has it.
/// Refuses a file that is cut short, altered or extended, or from a newer myCarlos. Nothing is
/// written. The pick stays for `vault_profile_import`.
#[tauri::command]
async fn vault_profile_import_inspect(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: ProfileImportInspectRequest,
) -> CommandResult<ProfileImportPreview> {
    let store = store.pin();
    let source = picks
        .profile_imports
        .peek_within(request.pick_id, picks.session(), TEXT_TICKET_TTL)
        .ok_or(VaultError::NotFound)?;
    let secret = ProfileImportSecretValue::parse(request.key.take(), request.passphrase.take())?;
    // The pick stays for the import, so the same file could be tried again and again: each try
    // is counted as a backup's secret is, in its own count (#695).
    let holds = Holds::of(&store);
    tried(throttle.inner(), Attempt::Handover, holds, async move {
        run_blocking(store.arc(), move |store| {
            let file = open_profile_import_source(&app, source)?;
            let preview = store.inspect_profile_package(
                file,
                secret.as_secret(),
                &request.today,
                now_ms(),
            )?;
            Ok(ProfileImportPreview {
                exported_at_ms: preview.exported_at_ms,
                display_name: preview.display_name,
                full_name: preview.full_name,
                birth_date: preview.birth_date,
                previous_full_names: preview.previous_full_names,
                previous_names_too_many: preview.previous_names_too_many,
                documents: preview.documents,
                hidden: preview.hidden,
                folders: preview.folders,
                ai_answers: preview.ai_answers,
                with_clinic_evidence: preview.with_clinic_evidence,
                history_entries: preview.history_entries,
                plaintext_bytes: preview.plaintext_bytes,
                already_here: preview.already_here.map(ProfileAlreadyHere::from),
            })
        })
        .await
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileImportRequest {
    pick_id: Uuid,
    today: String,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    passphrase: Option<String>,
    /// What to call the person here; the file's label when none.
    #[serde(default)]
    display_name: Option<String>,
    /// Make the person although this vault already has them.
    #[serde(default)]
    allow_duplicate: bool,
}

// Wiped however the command ends (#695).
impl Drop for ProfileImportRequest {
    fn drop(&mut self) {
        self.key.zeroize();
        self.passphrase.zeroize();
    }
}

/// What an import did, in counts that name no document, and the receipt code the source can
/// recompute from the file and its key.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileImportOutcome {
    /// "imported", or "alreadyHere" (nothing was written).
    status: &'static str,
    profile_id: Option<Uuid>,
    documents: usize,
    folders: usize,
    hidden: usize,
    ai_answers: usize,
    ai_answers_dropped: usize,
    evidence_kept: usize,
    evidence_dropped: usize,
    history_entries: usize,
    receipt_code: Option<String>,
    already_here: Option<ProfileAlreadyHere>,
}

/// Makes a person from the chosen file: staged, re-encrypted under this vault's keys, verified,
/// published and committed together, or not at all.
#[tauri::command]
async fn vault_profile_import(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: ProfileImportRequest,
) -> CommandResult<ProfileImportOutcome> {
    let store = store.pin();
    // The secret is read first: a key that is mistyped is told so with the pick still there to
    // try again, and the pick is spent only by a try that goes ahead. The patient may have been
    // a while at the preview, so it keeps as long as the preparation of an export does.
    let secret = ProfileImportSecretValue::parse(request.key.take(), request.passphrase.take())?;
    let options = vault::ImportOptions {
        display_name: request.display_name.take(),
        allow_duplicate: request.allow_duplicate,
    };
    // Counted as the inspect is, in the handover count (#695). The pick is taken inside, so a
    // try refused to wait does not spend it.
    let picks = Arc::clone(picks.inner());
    let holds = Holds::of(&store);
    tried(throttle.inner(), Attempt::Handover, holds, async move {
        let source = picks
            .profile_imports
            .take_within(request.pick_id, picks.session(), TEXT_TICKET_TTL)
            .ok_or(VaultError::NotFound)?;
        run_blocking(store.arc(), move |store| {
            let file = open_profile_import_source(&app, source)?;
            let result = store.import_profile_package(
                file,
                secret.as_secret(),
                &options,
                &request.today,
                now_ms(),
            )?;
            Ok(match result {
                vault::ImportResult::Imported(done) => ProfileImportOutcome {
                    status: "imported",
                    profile_id: Some(done.profile_id),
                    documents: done.documents,
                    folders: done.folders,
                    hidden: done.hidden,
                    ai_answers: done.ai_answers,
                    ai_answers_dropped: done.ai_answers_dropped,
                    evidence_kept: done.evidence_kept,
                    evidence_dropped: done.evidence_dropped,
                    history_entries: done.history_entries,
                    receipt_code: Some(done.receipt_code),
                    already_here: None,
                },
                vault::ImportResult::AlreadyHere(found) => ProfileImportOutcome {
                    status: "alreadyHere",
                    profile_id: None,
                    documents: 0,
                    folders: 0,
                    hidden: 0,
                    ai_answers: 0,
                    ai_answers_dropped: 0,
                    evidence_kept: 0,
                    evidence_dropped: 0,
                    history_entries: 0,
                    receipt_code: None,
                    already_here: Some(found.into()),
                },
            })
        })
        .await
    })
    .await
}

/// Asks which backup to restore. Only while no vault is open.
#[tauri::command]
async fn vault_restore_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    locale: Option<UiLocale>,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let locale = locale.unwrap_or_default();
    let session = picks.session();
    run_blocking(store.arc(), |store| match store.status()? {
        VaultStatus::Unlocked => Err(VaultError::Invalid),
        _ => Ok(()),
    })
    .await?;
    let _backup_filter = locale.text(MessageId::NativeFilterBackups)?;
    let source = tauri::async_runtime::spawn_blocking(move || {
        let picker = file_dialog(&app);
        // Phone pickers filter by file type, and a backup has none they know,
        // so a filter there could hide every file.
        #[cfg(desktop)]
        let picker = picker.add_filter(&_backup_filter, &["mycarlosbackup"]);
        picker.blocking_pick_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    Ok(source.map(|source| picks.restores.store(session, source)))
}

fn open_restore_source(
    app: &tauri::AppHandle,
    source: tauri_plugin_fs::FilePath,
) -> Result<Box<dyn std::io::Read + Send>, VaultError> {
    // Said of the file, and that nothing changed: a restore that cannot
    // start from it has not touched the vault.
    if let Ok(path) = source.clone().into_path() {
        // As for imports: a regular file, opened without following a link or
        // waiting on a pipe or device, and read as a picked file, so that a cloud folder's
        // file that cannot be downloaded is said of the file and not of the vault's storage.
        return Ok(Box::new(std::io::BufReader::new(vault::PickedReader(
            vault::open_picked_read(&path).map_err(|_| VaultError::BackupNotOpened)?,
        ))));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    let file = app
        .fs()
        .open(source, options)
        .map_err(|_| VaultError::BackupNotOpened)?;
    Ok(Box::new(std::io::BufReader::new(file)))
}

/// Opens the chosen backup with its credential and says what restoring it
/// would replace. The pick stays for `vault_restore`.
#[tauri::command]
async fn vault_restore_inspect(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: RestoreRequest,
) -> CommandResult<RestorePreview> {
    let store = store.pin();
    let source = picks
        .restores
        .peek_within(request.pick_id, picks.session(), RESTORE_PICK_TTL)
        .ok_or(VaultError::NotFound)?;
    // A vault username (#489) is metered as an erase by username is: someone who knows their own
    // backup's secret learns from the answer whether a username is held (a wrong secret for one
    // no vault has, the preview for one that is), so at most one such answer every five minutes
    // ([`LAST_NAMED_RESTORE_MS`]). The place is taken before the username is looked up, so the
    // lookup is metered too. Give it back only for a failure independent of the username.
    let started = now_ms();
    let reserved = if supplied_vault_name(&request.name)? {
        request.check_credential_format()?;
        Some(reserve_add(&LAST_NAMED_RESTORE_MS, started).map_err(PublicError::wait)?)
    } else {
        None
    };
    let (into, unknown, first) = match restore_target(&store, &request.name) {
        Ok(RestoreTarget::Screen) => (store.clone(), false, false),
        Ok(RestoreTarget::First) => (store.clone(), false, true),
        Ok(RestoreTarget::Named(named)) => (named, false, false),
        Ok(RestoreTarget::Unknown) => (store.clone(), true, false),
        Err(error) => {
            if let Some(before) = reserved.filter(|_| !matches!(error, VaultError::AlreadyExists)) {
                release_add(&LAST_NAMED_RESTORE_MS, started, before);
            }
            return Err(error.into());
        }
    };
    let (pick_id, name) = (request.pick_id, request.name.clone());
    let refundable = Arc::new(AtomicBool::new(false));
    let refund_here = Arc::clone(&refundable);
    let result = tried(
        throttle.inner(),
        Attempt::Backup,
        Holds::of(&into),
        async move {
            run_blocking(into.arc(), move |store| {
                let result = request.credential().and_then(|credential| {
                    let wrong = wrong_backup_secret(&credential);
                    let source = open_restore_source(&app, source).inspect_err(|_| {
                        refund_here.store(true, Ordering::Release);
                    })?;
                    let preview =
                        store
                            .inspect_backup(source, credential)
                            .inspect_err(|error| {
                                if matches!(
                                    error,
                                    VaultError::WrongPassphrase
                                        | VaultError::WrongRecoveryKey
                                        | VaultError::BackupUnreadable
                                        | VaultError::BackupNewerFormat
                                ) {
                                    refund_here.store(true, Ordering::Release);
                                }
                            })?;
                    if unknown {
                        return Err(wrong);
                    }
                    if first && preview.replaces != RestoreReplaces::Nothing {
                        return Err(VaultError::BackupChanged);
                    }
                    Ok(preview)
                });
                request.zeroize();
                result
            })
            .await
            .map_err(PublicError::of_restore)
        },
    )
    .await;
    if let Some(before) = reserved {
        if result.is_ok() {
            *INSPECTED_NAMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(InspectedNamed {
                pick: pick_id,
                name: vault_registry::normalise_name(&name),
                started,
            });
        } else if refundable.load(Ordering::Acquire)
            || result
                .as_ref()
                .is_err_and(|error| error.code == "too_many_attempts")
        {
            release_add(&LAST_NAMED_RESTORE_MS, started, before);
        }
    }
    result
}

/// When a restore by vault username last answered about a username.
static LAST_NAMED_RESTORE_MS: AtomicU64 = AtomicU64::new(0);

struct InspectedNamed {
    pick: Uuid,
    name: zeroize::Zeroizing<String>,
    started: u64,
}

/// One successful inspection grants one commit attempt for that pick and name, within its meter
/// window. The entry is removed atomically when claimed.
static INSPECTED_NAMED: Mutex<Option<InspectedNamed>> = Mutex::new(None);

fn claim_named_inspection(
    inspected: &mut Option<InspectedNamed>,
    pick: Uuid,
    name: &str,
    current_reservation: u64,
    now: u64,
) -> bool {
    if inspected.as_ref().is_some_and(|entry| {
        entry.pick == pick
            && entry.name.as_str() == name
            && entry.started == current_reservation
            && now.saturating_sub(entry.started) < ADD_INTERVAL_MS
    }) {
        inspected.take();
        true
    } else {
        false
    }
}

/// What the native confirmation says before a restore replaces a vault. It
/// is worked out here from the backup and the vault themselves, never taken
/// from the renderer.
#[cfg(test)]
fn restore_warning(preview: &RestorePreview) -> Option<String> {
    restore_warning_in(preview, UiLocale::En).unwrap()
}

fn restore_warning_in(
    preview: &RestorePreview,
    locale: UiLocale,
) -> Result<Option<String>, ui_text::UiTextError> {
    let documents = locale.documents(preview.document_count)?;
    let key = match preview.replaces {
        RestoreReplaces::Nothing => return Ok(None),
        RestoreReplaces::OtherVault => MessageId::NativeRestoreOther,
        RestoreReplaces::Unreadable => MessageId::NativeRestoreUnreadable,
        RestoreReplaces::SameVault if preview.differs_from_this_device => {
            MessageId::NativeRestoreChanged
        }
        RestoreReplaces::SameVault => MessageId::NativeRestoreSame,
    };
    let kept = locale.text(MessageId::NativeSetAsideKept)?;
    Ok(Some(locale.render(
        key,
        &[("documents", &documents), ("kept", &kept)],
    )?))
}

/// Restores the chosen backup. Replacing a vault sets it aside (#71), so, as
/// for a reset, a trusted native dialog confirms that first, and says what
/// would change; the renderer's own agreement is not enough. Returns false if the
/// patient cancelled there.
///
/// With a vault username (#489, [`restore_target`]) it restores into the vault of that username,
/// whose dialog names it; onto a device with no vault in the screen's slot it makes the backup
/// that vault under the typed username. A username no vault has is answered as a wrong secret.
#[tauri::command]
async fn vault_restore(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    request: RestoreRequest,
    locale: Option<UiLocale>,
) -> CommandResult<bool> {
    let store = store.pin();
    // A restore writes a vault into the data folder: the same refusal as creating one.
    backup_exclusion::ensure().map_err(PublicError::from)?;
    let locale = locale.unwrap_or_default();
    // Checked before the dialog, and taken only after it, so that a cancelled
    // dialog leaves the pick for another try.
    let source = picks
        .restores
        .peek_within(request.pick_id, picks.session(), RESTORE_PICK_TTL)
        .ok_or(VaultError::NotFound)?;
    let named = supplied_vault_name(&request.name)?;
    let started = now_ms();
    let reserved = if named {
        request.check_credential_format()?;
        let typed = vault_registry::normalise_name(&request.name);
        let inspected = claim_named_inspection(
            &mut INSPECTED_NAMED.lock().unwrap_or_else(|e| e.into_inner()),
            request.pick_id,
            &typed,
            LAST_NAMED_RESTORE_MS.load(Ordering::Acquire),
            started,
        );
        if inspected {
            None
        } else {
            Some(reserve_add(&LAST_NAMED_RESTORE_MS, started).map_err(PublicError::wait)?)
        }
    } else {
        None
    };
    let (store, unknown, first) = match restore_target(&store, &request.name) {
        Ok(RestoreTarget::Screen) => (store, false, false),
        Ok(RestoreTarget::First) => (store, false, true),
        Ok(RestoreTarget::Named(named)) => (named, false, false),
        Ok(RestoreTarget::Unknown) => (store, true, false),
        Err(error) => {
            if let Some(before) = reserved.filter(|_| !matches!(error, VaultError::AlreadyExists)) {
                release_add(&LAST_NAMED_RESTORE_MS, started, before);
            }
            return Err(error.into());
        }
    };
    let request = Arc::new(request);
    let preview = {
        let (app, request) = (app.clone(), Arc::clone(&request));
        tried(
            throttle.inner(),
            Attempt::Backup,
            Holds::of(&store),
            run_blocking(store.arc(), move |store| {
                let credential = request.credential()?;
                let wrong = wrong_backup_secret(&credential);
                let preview =
                    store.inspect_backup(open_restore_source(&app, source)?, credential)?;
                if unknown {
                    return Err(wrong);
                }
                if first && preview.replaces != RestoreReplaces::Nothing {
                    return Err(VaultError::BackupChanged);
                }
                Ok(preview)
            }),
        )
        .await
        .map_err(PublicError::of_restore)?
    };
    if let Some(warning) = restore_warning_in(&preview, locale)? {
        // The renderer must have asked for a replacement too.
        if !request.replace {
            return Err(PublicError::from(VaultError::AlreadyExists));
        }
        // The vault it replaces is named as typed, when it was chosen by its username.
        let title = if !named {
            locale.text(MessageId::NativeRestoreTitle)?
        } else {
            locale.render(
                MessageId::NativeRestoreNamedTitle,
                &[("name", request.name.trim())],
            )?
        };
        let keep = locale.text(MessageId::NativeVaultKeep)?;
        let replace = locale.text(MessageId::NativeRestoreReplace)?;
        let cancel = locale.text(MessageId::NativeCancel)?;
        let dialog_app = app.clone();
        let confirmed = tauri::async_runtime::spawn_blocking(move || {
            confirmed_natively(&dialog_app, &title, warning, &keep, &replace, &cancel)
        })
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?;
        if !confirmed {
            return Ok(false);
        }
    }
    let source = picks
        .restores
        .take_within(request.pick_id, picks.session(), RESTORE_PICK_TTL)
        .ok_or(VaultError::NotFound)?;
    let target = store.clone();
    run_blocking(store.arc(), move |store| {
        let restore = |before_commit: &mut vault::BeforeVaultCommit<'_>| {
            store.restore_confirmed_before_commit(
                open_restore_source(&app, source.clone())?,
                request.credential()?,
                &preview,
                before_commit,
            )?;
            store.restart_backup_reminder(request.local_date.as_deref());
            Ok(())
        };
        if named {
            target.restore_named(&request.name, first, restore)
        } else {
            restore(&mut || Ok(()))
        }
    })
    .await
    .map_err(PublicError::of_restore)?;
    // The vault the counts were about is replaced, or there was none.
    forget_vault(throttle.inner(), &store).await;
    Ok(true)
}

#[tauri::command]
async fn vault_create_profile(
    store: State<'_, StoreHandle>,
    request: NameRequest,
) -> CommandResult<Uuid> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.create_profile_with_details(
            &request.display_name,
            request.details,
            &request
                .today
                .unwrap_or_else(|| vault::utc_date_text(now_ms())),
            now_ms(),
        )
    })
    .await
}

#[tauri::command]
async fn vault_update_profile_details(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ProfileDetailsRequest,
) -> CommandResult<()> {
    let store = store.pin();
    // The AI helper's re-check reads these details: an open preview ends.
    picks.clear_texts();
    run_blocking(store.arc(), move |store| {
        store.update_profile_details(
            request.profile_id,
            request.details,
            &request.today,
            now_ms(),
        )
    })
    .await
}

#[tauri::command]
async fn vault_rename_profile(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: RenameProfileRequest,
) -> CommandResult<()> {
    let store = store.pin();
    picks.clear_texts();
    run_blocking(store.arc(), move |store| {
        store.rename_profile(request.profile_id, &request.display_name, now_ms())
    })
    .await
}

/// Only a hint for an available PDF still in Shared with me. Unsupported devices,
/// locked documents and uncertain text return no identity, never a trust claim.
#[tauri::command]
async fn vault_shared_identity(
    store: State<'_, StoreHandle>,
    record_id: Uuid,
) -> CommandResult<Option<document_identity::FoundIdentity>> {
    let store = store.pin();
    // Phones cannot run this helper. Return before decrypting any document.
    if !cfg!(desktop) {
        return Ok(None);
    }
    let ticket = pdf_view::ViewTicket::identity();
    let store = Arc::clone(store.arc());
    let result = tauri::async_runtime::spawn_blocking(move || {
        let snapshot = store.snapshot()?;
        let record = snapshot
            .records
            .iter()
            .find(|record| record.id == record_id)
            .ok_or(VaultError::NotFound)?;
        if record.profile_id != snapshot.shared_profile_id
            || !record.available
            || record.hidden.is_some()
            || !record.display_name.to_ascii_lowercase().ends_with(".pdf")
            || record.plaintext_size > pdf_unlock::MAX_LOCKED_PDF_BYTES as u64
        {
            return Ok(None);
        }
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        let mut document =
            zeroize::Zeroizing::new(Vec::with_capacity(record.plaintext_size as usize));
        store.read_for_suggestion(record_id, &mut *document)?;
        let found = match pdf_view::view_in_helper(&document, "", 0, 1, &ticket) {
            pdf_view::Outcome::Shown(shown) => {
                document_identity::from_text(&zeroize::Zeroizing::new(shown.text))
            }
            _ => None,
        };
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        Ok(found)
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    if !ticket.is_current() {
        return Err(VaultError::Cancelled.into());
    }
    result.map_err(Into::into)
}

#[tauri::command]
async fn vault_create_folder(
    store: State<'_, StoreHandle>,
    request: FolderRequest,
) -> CommandResult<Uuid> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.create_folder(
            request.profile_id,
            request.parent_id,
            &request.name,
            now_ms(),
        )
    })
    .await
}

#[tauri::command]
async fn vault_update_folder(
    store: State<'_, StoreHandle>,
    request: UpdateFolderRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.update_folder(request.folder_id, request.parent_id, &request.name)
    })
    .await
}

#[tauri::command]
async fn vault_rename_record(
    store: State<'_, StoreHandle>,
    request: RenameRecordRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        rename_document(store, request.record_id, &request.name)
    })
    .await
}

#[tauri::command]
async fn vault_assign_folders(
    store: State<'_, StoreHandle>,
    request: AssignFoldersRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.assign_folders(request.record_id, request.folder_ids)
    })
    .await
}

#[tauri::command]
async fn vault_assign_folders_batch(
    store: State<'_, StoreHandle>,
    request: AssignFoldersBatchRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.assign_folders_batch(request.record_ids, request.folder_ids)
    })
    .await
}

/// Opens the file picker. Returns the id of the chosen files, or `None` when
/// the picker was cancelled. The import itself is `vault_import_picked`.
#[tauri::command]
async fn vault_import_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ImportRequest,
    locale: Option<UiLocale>,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let locale = locale.unwrap_or_default();
    vault::validate_folder_assignment_count(request.folder_ids.len()).map_err(PublicError::from)?;
    let session = picks.session();
    // Refuse before the picker opens; `import` still re-checks under its own lock.
    let profile_id = request.profile_id;
    let target = run_blocking(store.arc(), move |store| {
        store.ensure_import_allowed(profile_id)
    })
    .await?;
    let _open = ActivityHold::new(store.idle());
    let pdf_filter = locale.text(MessageId::NativeFilterPdf)?;
    let pictures_filter = locale.text(MessageId::NativeFilterPictures)?;
    let both_filter = locale.text(MessageId::NativeFilterPdfAndPictures)?;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // The combined filter is first because the first filter is what the dialog shows by default
        // (on Windows it is the one selected, and pictures stayed hidden behind a PDF-only list until
        // the patient switched it by hand); PDF documents and pictures alone are one choice away,
        // PDF first. JPEG and PNG pictures only: HEIC is not accepted.
        file_dialog(&app)
            .add_filter(&both_filter, &["pdf", "jpg", "jpeg", "png"])
            .add_filter(&pdf_filter, &["pdf"])
            .add_filter(&pictures_filter, &["jpg", "jpeg", "png"])
            .blocking_pick_files()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    let Some(paths) = picked else {
        return Ok(None);
    };
    vault::validate_import_count(paths.len()).map_err(PublicError::from)?;
    Ok(Some(picks.store_import(session, request, target, paths)))
}

#[tauri::command]
async fn vault_import_picked(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: PickedImportRequest,
) -> CommandResult<vault::ImportOutcome> {
    let store = store.pin();
    vault::validate_folder_assignment_count(request.folder_ids.len()).map_err(PublicError::from)?;
    let picked_for = ImportRequest {
        profile_id: request.profile_id,
        folder_ids: request.folder_ids.clone(),
    };
    let PickedFiles { target, paths, .. } = picks.take_import(request.pick_id, &picked_for)?;
    // The names the providers give (Android), asked before the blocking work: a stored name is a
    // real one even where the id is opaque.
    let provided = provider_display_names(&app, &paths).await;
    // Opening a source can block: a network path, or a content provider that
    // fetches the document first. It belongs on the blocking pool with the import.
    run_blocking(store.arc(), move |store| {
        let mut sources = Vec::with_capacity(paths.len());
        {
            // A provider may download a whole document before the open returns,
            // with no progress to report meanwhile.
            let _opening = Opening::new(store.idle());
            for (path, provided) in paths.into_iter().zip(provided) {
                sources.push(open_import_source(&app, path, provided.as_deref())?);
            }
        }
        store.import_from(
            vault::ImportTarget::Picked(target),
            request.folder_ids,
            sources,
            now_ms(),
            "picked",
        )
    })
    .await
}

/// What "+ New" picked: documents and pictures (added by `vault_import_picked`), one video (added
/// by `vault_import_video_picked`), or a choice no import takes. A refusal is an answer, not an
/// error, and nothing is kept for it: the page says why in a fixed sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum AnyPick {
    Documents {
        pick_id: Uuid,
    },
    Video {
        pick_id: Uuid,
    },
    /// A video is added on its own, with its own progress and Cancel: it was chosen with other
    /// files, or with another video.
    VideoAlone,
}

/// Whether a picked file's name says it is a video (the import checks the bytes, as ever).
fn is_video_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        ["mp4", "m4v", "mov"]
            .iter()
            .any(|video| extension.eq_ignore_ascii_case(video))
    })
}

/// How a pick is routed: no video is documents and pictures; exactly one file that is a video is
/// that video; a video among others, or two videos, is refused (`None`).
fn route_pick(names: &[String]) -> Option<bool> {
    let videos = names.iter().filter(|name| is_video_name(name)).count();
    match (videos, names.len()) {
        (0, _) => Some(false),
        (1, 1) => Some(true),
        _ => None,
    }
}

/// Opens the one picker "+ New" uses: PDF documents, pictures and videos (one combined choice
/// first, then each kind alone). Returns what was picked, or `None` when it was cancelled.
#[tauri::command]
async fn vault_import_any_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ImportRequest,
    locale: Option<UiLocale>,
) -> CommandResult<Option<AnyPick>> {
    let store = store.pin();
    let locale = locale.unwrap_or_default();
    vault::validate_folder_assignment_count(request.folder_ids.len()).map_err(PublicError::from)?;
    let session = picks.session();
    let profile_id = request.profile_id;
    let target = run_blocking(store.arc(), move |store| {
        store.ensure_import_allowed(profile_id)
    })
    .await?;
    let _open = ActivityHold::new(store.idle());
    let all_filter = locale.text(MessageId::NativeFilterPdfPicturesAndVideos)?;
    let pdf_filter = locale.text(MessageId::NativeFilterPdf)?;
    let pictures_filter = locale.text(MessageId::NativeFilterPictures)?;
    let video_filter = locale.text(MessageId::NativeFilterVideo)?;
    // The picker takes `app`; the providers' names are asked afterwards.
    let names_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // Everything first (what the dialog shows by default), each kind one choice away. JPEG and
        // PNG pictures only: HEIC is not accepted.
        file_dialog(&app)
            .add_filter(
                &all_filter,
                &["pdf", "jpg", "jpeg", "png", "mp4", "m4v", "mov"],
            )
            .add_filter(&pdf_filter, &["pdf"])
            .add_filter(&pictures_filter, &["jpg", "jpeg", "png"])
            .add_filter(&video_filter, &["mp4", "m4v", "mov"])
            .blocking_pick_files()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    let Some(paths) = picked else {
        return Ok(None);
    };
    vault::validate_import_count(paths.len()).map_err(PublicError::from)?;
    // The name the provider gave, not the display name: an Android document id that does not end in
    // a known extension is shown as "Imported document.pdf", which would send a video down the
    // document path. An opaque id ("msf:31") is routed by what the provider calls the file.
    let provided = provider_display_names(&names_app, &paths).await;
    let names: Vec<String> = paths
        .iter()
        .zip(&provided)
        .map(|(path, provided)| routing_name(&picked_name_tail(path), provided.as_deref()))
        .collect();
    Ok(Some(match route_pick(&names) {
        None => AnyPick::VideoAlone,
        Some(video) => {
            let pick_id = picks.store_import(session, request, target, paths);
            if video {
                AnyPick::Video { pick_id }
            } else {
                AnyPick::Documents { pick_id }
            }
        }
    }))
}

/// Opens the picker for one video. Returns the id of the chosen file, or `None` when the picker
/// was cancelled. Adding it is `vault_import_video_picked`.
#[tauri::command]
async fn vault_import_video_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ImportRequest,
    locale: Option<UiLocale>,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let locale = locale.unwrap_or_default();
    vault::validate_folder_assignment_count(request.folder_ids.len()).map_err(PublicError::from)?;
    let session = picks.session();
    // Refuse before the picker opens, as for documents.
    let profile_id = request.profile_id;
    let target = run_blocking(store.arc(), move |store| {
        store.ensure_import_allowed(profile_id)
    })
    .await?;
    let _open = ActivityHold::new(store.idle());
    let filter = locale.text(MessageId::NativeFilterVideo)?;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // The owned helper, like every other picker (a bare dialog is a separate window on Windows).
        file_dialog(&app)
            .add_filter(&filter, &["mp4", "m4v", "mov"])
            .blocking_pick_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    let Some(path) = picked else {
        return Ok(None);
    };
    Ok(Some(picks.store_import(
        session,
        request,
        target,
        vec![path],
    )))
}

/// Adds the picked video: checked, cleaned of the places and devices it names, and sealed, or
/// refused with a reason (an answer, not an error). The patient can watch it with
/// `vault_video_import_progress` and stop it with `vault_video_import_cancel`.
#[tauri::command]
async fn vault_import_video_picked(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: PickedImportRequest,
) -> CommandResult<vault::PickedVideoOutcome> {
    let store = store.pin();
    vault::validate_folder_assignment_count(request.folder_ids.len()).map_err(PublicError::from)?;
    let picked_for = ImportRequest {
        profile_id: request.profile_id,
        folder_ids: request.folder_ids.clone(),
    };
    let names_app = app.clone();
    picks
        .run_video_import(
            request.pick_id,
            &picked_for,
            async |path| {
                provider_display_names(&names_app, std::slice::from_ref(path))
                    .await
                    .pop()
                    .flatten()
            },
            async move |path, target, provided, running| {
                run_blocking(store.arc(), move |store| {
                    let name = video_import_display_name(&path, provided.as_deref());
                    let idle = Arc::clone(store.idle());
                    // Opening a source can block (a network path, or a provider that fetches the file first).
                    let open = || -> Result<Box<dyn std::io::Read + Send>, VaultError> {
                        let _opening = Opening::new(&idle);
                        let app = app.clone();
                        let path = path.clone();
                        open_video_reader(&running, move || open_source_reader(&app, path))
                    };
                    store.import_picked_video(
                        vault::PickedVideoRequest {
                            target,
                            folder_ids: request.folder_ids,
                            display_name: name,
                            max_bytes: video_import::max_video_bytes(),
                            now_ms: now_ms(),
                        },
                        &open,
                        &running,
                    )
                })
                .await
            },
        )
        .await
}

/// How far the picked video's import has come: `idle` when none is running.
#[tauri::command]
fn vault_video_import_progress(picks: State<'_, Arc<PendingPicks>>) -> vault::VideoImportProgress {
    picks.video_slot().as_ref().map_or(
        vault::VideoImportProgress {
            stage: vault::VideoImportStage::Idle,
            done_bytes: 0,
            total_bytes: 0,
        },
        |(_, job)| job.progress(),
    )
}

/// The patient's Cancel: stops the running import at its next read, and nothing is stored.
#[tauri::command]
fn vault_video_import_cancel(picks: State<'_, Arc<PendingPicks>>, pick_id: Option<Uuid>) {
    picks.cancel_video_import(pick_id);
}

fn open_import_source(
    app: &tauri::AppHandle,
    path: tauri_plugin_fs::FilePath,
    provided: Option<&str>,
) -> Result<ImportSource, VaultError> {
    let display_name = import_display_name(&path, provided);
    let (kind, reader) = open_supported_file(open_source_reader(app, path)?)?;
    Ok(ImportSource {
        display_name: picture_import_name(display_name, kind),
        reader,
    })
}

/// A received file, opened the way a picked one is. Its name was cleaned when it arrived.
fn open_received_source(
    app: &tauri::AppHandle,
    file: received::ReceivedFile,
) -> Result<ImportSource, VaultError> {
    let (kind, reader) = open_supported_file(open_received_reader(app, &file)?)?;
    Ok(ImportSource {
        reader,
        display_name: picture_import_name(file.name, kind),
    })
}

/// A received source opened to be sealed into the inbox, with its length when the system gave one.
/// The length is only a hint for refusing early: the size limit is enforced on what is read.
fn open_sealing_source(
    app: &tauri::AppHandle,
    source: &ReceivedSource,
) -> Option<(Box<dyn std::io::Read + Send>, Option<u64>)> {
    let declared = match source {
        ReceivedSource::Path(path) => std::fs::symlink_metadata(path).ok().map(|m| m.len()),
        ReceivedSource::ContentUri(_) => None,
        // Already sealed: never sealed again.
        ReceivedSource::Inbox(_) => return None,
    };
    let file = received::ReceivedFile {
        source: source.clone(),
        name: String::new(),
    };
    open_received_reader(app, &file)
        .ok()
        .map(|reader| (reader, declared))
}

fn open_received_reader(
    app: &tauri::AppHandle,
    file: &received::ReceivedFile,
) -> Result<Box<dyn std::io::Read + Send>, VaultError> {
    let path = match &file.source {
        ReceivedSource::Path(path) => tauri_plugin_fs::FilePath::Path(path.clone()),
        ReceivedSource::ContentUri(url) => tauri_plugin_fs::FilePath::Url(url.clone()),
        // A sealed item is opened with the vault's keys, by `open_sealed_source`.
        ReceivedSource::Inbox(_) => return Err(VaultError::Invalid),
    };
    open_source_reader(app, path)
}

/// A filesystem or content provider can block inside open. Only the open runs on
/// the detached worker: it cannot access the vault, and its late handle is dropped.
/// One spare worker permits a retry while a cancelled provider is still returning.
fn open_video_reader<T: Send + 'static>(
    job: &vault::VideoImportJob,
    open: impl FnOnce() -> Result<T, VaultError> + Send + 'static,
) -> Result<T, VaultError> {
    static OPENERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    if job.is_cancelled() {
        return Err(VaultError::Cancelled);
    }
    let permit = OPENERS.try_acquire().map_err(|_| VaultError::Storage)?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let result = open();
            drop(permit);
            let _ = send.send(result);
        })
        .map_err(|_| VaultError::Storage)?;
    loop {
        if job.is_cancelled() {
            return Err(VaultError::Cancelled);
        }
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(_) if job.is_cancelled() => return Err(VaultError::Cancelled),
            Ok(result) => return result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(VaultError::Storage)
            }
        }
    }
}

fn open_source_reader(
    app: &tauri::AppHandle,
    path: tauri_plugin_fs::FilePath,
) -> Result<Box<dyn std::io::Read + Send>, VaultError> {
    #[cfg(desktop)]
    {
        if let Ok(local_path) = path.clone().into_path() {
            // A file in a cloud drive's folder (OneDrive) is downloaded if need be; a link is
            // still refused (#7).
            let file = vault::open_picked_read(&local_path).map_err(picked_source_error)?;
            // A cloud file that cannot be downloaded (offline) fails at its first read, not at
            // the open: that read error is the file's too.
            return Ok(Box::new(vault::PickedReader(file)));
        }
    }
    let mut options = OpenOptions::new();
    options.read(true);
    let file = app
        .fs()
        .open(path, options)
        .map_err(|_| VaultError::Storage)?;
    Ok(Box::new(file))
}

/// Says what an importable file is and gives its bytes: a PDF streams in as it is (it was checked
/// while it was opened, so a refused file stops the import before anything is staged); a JPEG is
/// read whole (at most a photo's size) and **cleaned first** (`photo::clean_picture`): place, time,
/// device, thumbnail and every other block are gone, and only the orientation and a plain colour
/// profile are kept. What is stored is already clean, whatever app made the picture. Anything else
/// is refused (`NotPdf`, worded for both kinds). A JPEG that is damaged, not a baseline or
/// progressive image, or too large is refused as a picture (`NotPhoto`).
#[cfg(test)]
fn require_supported_file(
    reader: Box<dyn std::io::Read + Send>,
) -> Result<Box<dyn std::io::Read + Send>, VaultError> {
    open_supported_file(reader).map(|(_, reader)| reader)
}

/// `require_supported_file`, also saying which picture it was (`None` for a PDF), so that the
/// import can name the picture for what it is (`picture_import_name`).
fn open_supported_file(
    reader: Box<dyn std::io::Read + Send>,
) -> Result<(Option<photo::PictureKind>, Box<dyn std::io::Read + Send>), VaultError> {
    let (kind, reader) = received::classify(reader).map_err(|error| {
        if received::is_not_pdf(&error) {
            VaultError::NotPdf
        } else {
            VaultError::from(error)
        }
    })?;
    match kind {
        received::FileKind::Pdf => Ok((None, reader)),
        received::FileKind::Jpeg | received::FileKind::Png => {
            use std::io::Read as _;
            // Room for the most a picture may be (and one byte over, which is enough to say it is
            // too large) from the start: a buffer that grows leaves outgrown copies of a health
            // picture behind, which nothing wipes.
            let mut bytes = Zeroizing::new(Vec::with_capacity(photo::MAX_PHOTO_BYTES + 1));
            // One byte over the cap is enough to say it is too large.
            reader
                .take(photo::MAX_PHOTO_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(VaultError::from)?;
            let (picture, cleaned) = photo::clean_any(&bytes).map_err(|_| VaultError::NotPhoto)?;
            drop(bytes);
            Ok((Some(picture), Box::new(std::io::Cursor::new(cleaned))))
        }
    }
}

/// A picked file that cannot be opened is a problem with that file, not with
/// the vault, so only an unexplained failure is reported as a storage error. On every platform:
/// a picked file on a computer, and a sealed inbox item (`open_sealed_source`, which phones compile
/// too) both open through it, so it carries no `cfg(desktop)` of its own.
fn import_source_error(error: io::Error) -> VaultError {
    match error.kind() {
        // Moved, renamed or deleted after it was picked.
        io::ErrorKind::NotFound => VaultError::NotFound,
        // Not a regular file, such as a link or a device.
        io::ErrorKind::InvalidData => VaultError::Invalid,
        _ => VaultError::Storage,
    }
}

/// [`import_source_error`] for a file the patient picked on a computer: it is outside the vault,
/// so no failure to open it says anything about the vault's own drive. What is not "gone" or "not
/// a regular file" is that file not being read (a cloud drive's file that could not be downloaded,
/// a permission refused), never a storage error (#7).
#[cfg(any(desktop, test))]
fn picked_source_error(error: io::Error) -> VaultError {
    match import_source_error(error) {
        VaultError::Storage => VaultError::PickedFileNotRead,
        other => other,
    }
}

/// What the renderer may see of the files received from other apps.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReceivedState {
    files: Vec<received::ReceivedSummary>,
    notice: received::ReceiveNotice,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MoveToPersonRequest {
    record_ids: Vec<Uuid>,
    profile_id: Uuid,
    folder_ids: Vec<Uuid>,
}

/// What adding the waiting files to Shared with me did (#61).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReceivedAcceptOutcome {
    imported: Vec<Uuid>,
    skipped_duplicates: Vec<String>,
    /// Files that are not PDF documents: not added, and forgotten.
    not_pdf: Vec<String>,
    /// Files that could not be opened when the vault was open (moved, renamed or deleted while it
    /// was locked, or not a regular file): not added, and forgotten, so one gone file never holds
    /// back the others.
    unreadable: Vec<String>,
}

/// How opening one received file went, for the batch.
enum ReceivedOpen {
    Source(ImportSource),
    NotPdf,
    Unreadable,
}

/// Sorts the opening of one received file. Opening and reading the start of the file is all
/// that has happened to it, so a file that is not a PDF, that is gone or not a regular file, or
/// that cannot be read (a permission refused or an I/O error: on Android 11 and older a
/// `content://` grant ends with the activity that received it, while the process lives on) is a
/// problem with that file alone: it is named and forgotten, and never holds back the others.
/// Anything else (the vault) fails the batch and every file keeps waiting.
fn sort_received_open(
    opened: Result<ImportSource, VaultError>,
) -> Result<ReceivedOpen, VaultError> {
    match opened {
        Ok(source) => Ok(ReceivedOpen::Source(source)),
        Err(VaultError::NotPdf) => Ok(ReceivedOpen::NotPdf),
        Err(
            VaultError::NotFound
            | VaultError::Invalid
            | VaultError::Storage
            | VaultError::PickedFileNotRead,
        ) => Ok(ReceivedOpen::Unreadable),
        Err(error) => Err(error),
    }
}

/// The files waiting for the patient, and what could not be taken since the last call. The
/// renderer asks at start, after an unlock, when notified of an arrival, and whenever the
/// window comes back to the front. Names stay off the lock screen: the renderer shows a count
/// there.
#[tauri::command]
async fn received_list(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    received: State<'_, Arc<ReceivedFiles>>,
) -> CommandResult<ReceivedState> {
    let store = store.pin();
    // The list's mark, read before the reconciliation begins (#420 review): a move to another vault
    // clears the list, so when the screen moves while this vault's inbox is being reconciled, the
    // reconciliation sees the clear and offers nothing in the other vault's session. (A move clears
    // the list before it locks the vault it leaves, so only a reconciliation that begins in that
    // instant is not covered.)
    let clears = received.clears();
    // Once per unlock, the sealed inbox is reconciled and what it holds is offered with the rest
    // (#49 stage 3): the renderer asks right after an unlock, so this is where an unlock's work
    // for the inbox is done. A later ask in the same session does nothing more.
    let files = Arc::clone(received.inner());
    {
        let inner = Arc::clone(store.arc());
        let work = Arc::clone(&inner);
        let files = Arc::clone(&files);
        let joined = tauri::async_runtime::spawn_blocking(move || {
            reconcile_sealed_inbox(&app, &work, &files, clears)
        })
        .await;
        // A panic in the reconciliation has already marked the check done for this unlock: allow
        // the next ask to try again instead of hiding the inbox for the whole session (#420 review).
        if joined.is_err() {
            inner.reopen_inbox_check();
        }
    }
    // Native code, not the screen, keeps names off the lock screen: while the vault is locked (or
    // busy being unlocked or moved) a page is told how many files wait and nothing that names one.
    // The arguments are evaluated in order: the list first, the lock state AFTER it, so a lock
    // between the two hides the names and never shows them.
    Ok(ReceivedState {
        files: received::without_names_unless_unlocked(files.list(), store.arc().is_unlocked_now()),
        notice: files.take_notice(),
    })
}

/// The unlock's reconciliation of the sealed inbox (#49 stage 3), done once per unlocked session:
/// the key file is checked and written, bad and expired items are removed, and the items that
/// opened are offered in the received-files list for the patient to confirm (Shared with me).
/// Nothing is imported here. A failure leaves the inbox as it was and lets the next ask try again.
/// `clears` is the received list's mark from before the reconciliation began
/// (`ReceivedFiles::clears`): when the screen moved to another vault since, the items found are not
/// offered (they stay in the inbox for that vault's next unlock).
fn reconcile_sealed_inbox(
    app: &tauri::AppHandle,
    store: &VaultStore,
    received: &ReceivedFiles,
    clears: u64,
) {
    reconcile_sealed_inbox_at(
        || data_home::local_data_dir(app).ok(),
        store,
        received,
        clears,
    );
}

/// `reconcile_sealed_inbox` with the app's data folder given by `base`.
fn reconcile_sealed_inbox_at(
    base: impl FnOnce() -> Option<std::path::PathBuf>,
    store: &VaultStore,
    received: &ReceivedFiles,
    clears: u64,
) {
    let Ok(Some(unlock)) = store.begin_inbox_check() else {
        return;
    };
    let Some(base) = base() else {
        store.reopen_inbox_check();
        return;
    };
    let folder = inbox_folder::InboxFolder::new(&base, unlock.vault_id);
    match folder.reconcile_at_unlock(&unlock.keys, now_ms() / 1000, &|id| {
        unlock.record_ids.contains(&id)
    }) {
        Ok(report) => {
            // The items and the notice's counts are that vault's: both are given under one check
            // of the session mark, so neither reaches another vault's session.
            received.add_sealed_unless_cleared(
                clears,
                report
                    .pending
                    .iter()
                    .map(|item| (item.item_id, vault::sanitize_basename(&item.name)))
                    .collect(),
                report.expired + report.malformed,
                report.tamper,
            );
        }
        Err(_) => store.reopen_inbox_check(),
    }
}

/// A sealed item's plaintext as an import source: opened with the vault's inbox keys, every chunk
/// checked as it is read, so nothing readable is ever written to disk. An item that fails a check
/// (at the start or part-way) is noted in `bad`, and the import then deletes it: it is the item's
/// own fault, not the vault's. The record gets the id derived from the item, so that an import
/// repeated after a crash is recognised.
struct SealedReader {
    inner: sealed_inbox::OpenedItem<std::fs::File>,
    item: sealed_inbox::ItemId,
    bad: Arc<Mutex<std::collections::HashSet<sealed_inbox::ItemId>>>,
}

impl std::io::Read for SealedReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf);
        if read
            .as_ref()
            .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidData)
        {
            self.bad
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(self.item);
        }
        read
    }
}

fn open_sealed_source(
    base: &std::path::Path,
    vault_id: Uuid,
    keys: &sealed_inbox::InboxKeys,
    item: sealed_inbox::ItemId,
    name: String,
    bad: &Arc<Mutex<std::collections::HashSet<sealed_inbox::ItemId>>>,
) -> Result<ImportSource, VaultError> {
    let folder = inbox_folder::InboxFolder::new(base, vault_id);
    let file = vault::open_regular_read(&folder.item_path(&item)).map_err(import_source_error)?;
    let mark_bad = || {
        bad.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(item);
    };
    let opened = sealed_inbox::open_item(keys, &item, file).map_err(|error| match error {
        sealed_inbox::InboxError::Io(_) => VaultError::Storage,
        _ => {
            mark_bad();
            VaultError::Invalid
        }
    })?;
    // The same check and cleaning as a file received while unlocked (`open_received_source`): a
    // PDF streams in as it is, a JPEG or PNG is cleaned first, anything else is refused.
    let (kind, reader) = open_supported_file(Box::new(SealedReader {
        inner: opened,
        item,
        bad: Arc::clone(bad),
    }))
    .inspect_err(|_| mark_bad())?;
    Ok(ImportSource {
        display_name: picture_import_name(name, kind),
        reader,
    })
}

/// A received file's reader that notes it when a read fails (a sector going bad on a share or a
/// USB drive, an Android provider failing mid-stream), so the import that read it can name that
/// file. The error itself passes through unchanged.
struct NotedRead {
    inner: Box<dyn std::io::Read + Send>,
    failed: Arc<AtomicBool>,
}

impl std::io::Read for NotedRead {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf);
        // An interrupted read is retried by the reader of the import and says nothing about the
        // file, so it is not a failure.
        if read
            .as_ref()
            .is_err_and(|error| error.kind() != std::io::ErrorKind::Interrupted)
        {
            self.failed.store(true, Ordering::SeqCst);
        }
        read
    }
}

/// Adds the received files to Shared with me, each on its own account: a file that is not a PDF,
/// that cannot be opened (see `sort_received_open`), or whose reading fails part-way (a read error
/// inside the import, noted by `NotedRead`) is named and forgotten, and the others are still
/// added. Anything that is not the file's (the vault locked, in recovery mode, out of space) fails
/// the batch and every file keeps waiting. `open` opens one file as an import source.
#[cfg(test)]
fn accept_received_batch(
    store: &VaultStore,
    files: Vec<(Uuid, received::ReceivedFile)>,
    open: impl FnMut(received::ReceivedFile) -> Result<ImportSource, VaultError>,
) -> Result<ReceivedAcceptOutcome, VaultError> {
    accept_received_batch_with(store, files, open, |_| None, |_, _| ())
}

/// How a file of a received batch ended, for `accept_received_batch_with`'s `settled`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Settled {
    /// The manifest commit that added it, or found it already there, has happened: the file's
    /// work is done (a sealed item may be deleted now, and never before).
    Committed,
    /// Named and forgotten: not a PDF, could not be opened or read. Nothing was stored.
    Failed,
}

/// `accept_received_batch`, with two hooks for the sealed inbox (#49): `preset_id` gives the id a
/// file's record is created with (the id derived from a sealed item, so a repeat after a crash is
/// recognised), and `settled` is told how each file ended, once, after the commit for the files
/// that were added or already there.
fn accept_received_batch_with(
    store: &VaultStore,
    files: Vec<(Uuid, received::ReceivedFile)>,
    mut open: impl FnMut(received::ReceivedFile) -> Result<ImportSource, VaultError>,
    preset_id: impl Fn(&received::ReceivedFile) -> Option<Uuid>,
    mut settled: impl FnMut(&received::ReceivedFile, Settled),
) -> Result<ReceivedAcceptOutcome, VaultError> {
    let shared = store.shared_profile()?;
    let mut not_pdf = Vec::new();
    let mut unreadable = Vec::new();
    let mut remaining = files;
    loop {
        let mut sources = Vec::with_capacity(remaining.len());
        let mut notes: Vec<Arc<AtomicBool>> = Vec::with_capacity(remaining.len());
        let mut kept = Vec::with_capacity(remaining.len());
        {
            let _opening = Opening::new(store.idle());
            for (id, file) in remaining {
                let name = file.name.clone();
                let file_for_note = file.clone();
                match sort_received_open(open(file.clone()))? {
                    ReceivedOpen::Source(source) => {
                        let failed = Arc::new(AtomicBool::new(false));
                        sources.push(ImportSource {
                            display_name: source.display_name,
                            reader: Box::new(NotedRead {
                                inner: source.reader,
                                failed: Arc::clone(&failed),
                            }),
                        });
                        notes.push(failed);
                        kept.push((id, file));
                    }
                    ReceivedOpen::NotPdf => {
                        settled(&file_for_note, Settled::Failed);
                        not_pdf.push(name)
                    }
                    ReceivedOpen::Unreadable => {
                        settled(&file_for_note, Settled::Failed);
                        unreadable.push(name)
                    }
                }
            }
        }
        let record_ids: Vec<Option<Uuid>> = kept.iter().map(|(_, file)| preset_id(file)).collect();
        match store.import_from_with_ids(
            shared.into(),
            Vec::new(),
            sources,
            record_ids,
            now_ms(),
            "shared",
        ) {
            Ok(outcome) => {
                for (_, file) in &kept {
                    settled(file, Settled::Committed);
                }
                return Ok(ReceivedAcceptOutcome {
                    imported: outcome.imported,
                    skipped_duplicates: outcome.skipped_duplicates,
                    not_pdf,
                    unreadable,
                });
            }
            // A source that failed to read is that file's fault: name it, forget it, and add the
            // rest (the import added nothing, so they are opened again).
            Err(error) => match notes
                .iter()
                .position(|failed| failed.load(Ordering::SeqCst))
            {
                Some(at) => {
                    let failed = kept.remove(at).1;
                    settled(&failed, Settled::Failed);
                    unreadable.push(failed.name);
                    remaining = kept;
                }
                None => return Err(error),
            },
        }
    }
}

/// Adds the confirmed received files to Shared with me: files from other apps through `open`, and
/// the files sealed in the inbox (#49) through the vault's inbox keys (opened as a stream, so
/// nothing readable touches the disk). A sealed item's record is created with the id derived from
/// the item, and the item is deleted only after the manifest commit that added it (or found it
/// already there), or when it failed its own checks; a failure that is the vault's (locked, no
/// space) deletes nothing, and every item keeps waiting.
fn accept_received_files(
    store: &VaultStore,
    base: Option<&std::path::Path>,
    files: Vec<(Uuid, received::ReceivedFile)>,
    mut open: impl FnMut(received::ReceivedFile) -> Result<ImportSource, VaultError>,
) -> Result<ReceivedAcceptOutcome, VaultError> {
    let keys = match store.inbox_keys() {
        Ok(keys) => Some(keys),
        // A vault in recovery mode is read-only: the import refuses it, and no sealed item may be
        // deleted. Refused here, before anything is opened, so that a sealed item is not taken
        // for an unreadable one (no keys) and forgotten from the list.
        Err(VaultError::RecoveryMode) => return Err(VaultError::RecoveryMode),
        Err(_) => None,
    };
    let bad = Arc::new(Mutex::new(std::collections::HashSet::new()));
    let delete = |item: sealed_inbox::ItemId| {
        if let (Some(base), Some((vault_id, _))) = (base, &keys) {
            let _ = inbox_folder::InboxFolder::new(base, *vault_id).remove_item_by_id(&item);
        }
    };
    accept_received_batch_with(
        store,
        files,
        |file| match (&file.source, base, &keys) {
            (ReceivedSource::Inbox(item), Some(base), Some((vault_id, keys))) => {
                open_sealed_source(base, *vault_id, keys, *item, file.name, &bad)
            }
            (ReceivedSource::Inbox(_), _, _) => Err(VaultError::Storage),
            _ => open(file),
        },
        |file| match (&file.source, &keys) {
            (ReceivedSource::Inbox(item), Some((_, keys))) => Some(keys.record_id(item)),
            _ => None,
        },
        |file, settled| {
            if let ReceivedSource::Inbox(item) = file.source {
                let failed_its_checks = bad
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .contains(&item);
                if settled == Settled::Committed || failed_its_checks {
                    delete(item);
                }
            }
        },
    )
}

/// The files the patient confirmed adding (#133).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReceivedAcceptRequest {
    ids: Vec<Uuid>,
}

/// The files the patient said No to (#133).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReceivedDiscardRequest {
    ids: Vec<Uuid>,
}

/// Forgets the waiting files the patient cancelled: nothing was stored, so nothing is left. A file
/// that arrived since, or one an import has taken, is not touched.
#[tauri::command]
fn received_discard(
    received: State<'_, Arc<ReceivedFiles>>,
    request: ReceivedDiscardRequest,
) -> usize {
    received.forget(&request.ids)
}

/// What the patient chose to Remove (not Not now): the sealed files among those named are deleted
/// from the inbox, and each one that really was deleted is forgotten. Returns how many were removed.
///
/// Refused as `Locked` before anything is touched when the vault is not open: the inbox folder is
/// named by the vault's id, and a lock that came between the question and this answer must not turn
/// into "removed" with nothing deleted (and the waiting files forgotten). A delete that fails is an
/// error (`Storage`), not a count: the files it could not delete keep waiting, so the question comes
/// again, and the others that were deleted are gone and not asked about again.
#[tauri::command]
fn received_remove(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    received: State<'_, Arc<ReceivedFiles>>,
    request: ReceivedDiscardRequest,
) -> CommandResult<usize> {
    let store = store.pin();
    let base =
        data_home::local_data_dir(&app).map_err(|_| PublicError::from(VaultError::Storage))?;
    Ok(remove_sealed_files(
        store.arc(),
        &base,
        &received,
        &request.ids,
    )?)
}

/// `received_remove` without the app handle: the vault must be open, each named sealed item is
/// deleted (one that is already gone counts as removed), and only those are forgotten and counted.
/// A failed delete leaves its file waiting and makes the answer `Storage`, after the rest were done.
fn remove_sealed_files(
    store: &VaultStore,
    base: &std::path::Path,
    received: &ReceivedFiles,
    ids: &[Uuid],
) -> Result<usize, VaultError> {
    // The first thing, before anything is forgotten: a locked vault is refused.
    let (vault_id, _) = store.inbox_keys()?;
    let folder = inbox_folder::InboxFolder::new(base, vault_id);
    let mut deleted = Vec::new();
    let mut failed = false;
    for (id, item) in received.sealed_named(ids) {
        match folder.remove_item_by_id(&item) {
            Ok(()) => deleted.push(id),
            Err(_) => failed = true,
        }
    }
    received.forget(&deleted);
    if failed {
        return Err(VaultError::Storage);
    }
    Ok(deleted.len())
}

/// Adds every waiting file to Shared with me (#61): the renderer asks at unlock, and whenever a
/// file arrives while the vault is open. A file that is not a PDF, or that can no longer be
/// opened (moved or deleted while the vault was locked), is not added and is forgotten, and named
/// in the outcome. When anything else fails, every file keeps waiting for the next ask.
#[tauri::command]
async fn received_accept(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    received: State<'_, Arc<ReceivedFiles>>,
    request: Option<ReceivedAcceptRequest>,
) -> CommandResult<ReceivedAcceptOutcome> {
    let store = store.pin();
    // With `ids`, exactly the files the patient confirmed (a file that arrived since waits for its
    // own question); without, every waiting file, as for files shared from another app.
    let ids: Vec<Uuid> = match request {
        Some(request) => request.ids,
        // Never a file named by a path: those are added only after the patient confirms them.
        None => received.ids_needing_no_question(),
    };
    if ids.is_empty() {
        return Ok(ReceivedAcceptOutcome {
            imported: Vec::new(),
            skipped_duplicates: Vec::new(),
            not_pdf: Vec::new(),
            unreadable: Vec::new(),
        });
    }
    let taken = received
        .take(&ids)
        .ok_or_else(|| PublicError::from(VaultError::NotFound))?;
    let files = taken.clone();
    let base = data_home::local_data_dir(&app).ok();
    let result = run_blocking(store.arc(), move |store| {
        accept_received_files(store, base.as_deref(), files, |file| {
            open_received_source(&app, file)
        })
    })
    .await;
    match result {
        Ok(outcome) => {
            received.finish(&taken);
            Ok(outcome)
        }
        Err(error) => {
            received.restore(taken);
            Err(error)
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ViewPageRequest {
    record_id: Uuid,
    page: u32,
    width: u32,
    /// The document's own password, when it is locked with one. Not the vault passphrase.
    password: Option<String>,
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for ViewPageRequest {
    fn drop(&mut self) {
        if let Some(password) = self.password.as_mut() {
            password.zeroize();
        }
    }
}

/// One page of a stored document, drawn by the PDF helper, and its text.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ViewedPage {
    page_count: u32,
    width: u32,
    height: u32,
    /// A `data:` URL of the PNG picture: the page's CSP allows only those for pictures.
    image: String,
    text: String,
    readable_text: String,
}

impl ViewedPage {
    fn from_rendered(
        shown: pdf_view::Page,
        ticket: &pdf_view::ViewTicket,
    ) -> Result<Self, VaultError> {
        use base64::Engine;
        let page = Self {
            page_count: shown.page_count,
            width: shown.width,
            height: shown.height,
            image: format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&shown.png)
            ),
            text: shown.text,
            readable_text: shown.readable_text,
        };
        // Encoding a large page takes time too. A lock or close during it discards the result.
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        Ok(page)
    }
}

/// Shows one page of a stored document. The record is decrypted into memory only and handed to
/// the PDF helper, which draws the page away from the vault keys (`pdf_view`).
#[tauri::command]
async fn vault_view_page(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    mut request: ViewPageRequest,
) -> CommandResult<ViewedPage> {
    let store = store.pin();
    use pdf_unlock::Refusal;
    if request
        .password
        .as_ref()
        .is_some_and(|password| password.len() > pdf_unlock::MAX_PASSWORD_BYTES)
    {
        return Err(VaultError::Invalid.into());
    }
    let (record_id, page, width) = (request.record_id, request.page, request.width);
    let given = request.password.is_some();
    let password = zeroize::Zeroizing::new(request.password.take().unwrap_or_default());
    drop(request);
    // Taken now: a newer page request, a lock or the reader closing stops this one.
    let ticket = pdf_view::ViewTicket::new();
    let session = picks.session();
    let result = run_blocking(store.arc(), move |store| {
        let snapshot = store.snapshot()?;
        let record = snapshot
            .records
            .iter()
            .find(|record| record.id == record_id)
            .ok_or(VaultError::NotFound)?;
        // A hidden document is not shown, so a view that began before it was hidden cannot note
        // its page afterwards (#240).
        if record.hidden.is_some() {
            return Err(VaultError::NotFound);
        }
        let size = record.plaintext_size;
        if size > pdf_unlock::MAX_LOCKED_PDF_BYTES as u64 {
            return Err(VaultError::PdfTooLarge);
        }
        // Already replaced by a newer request: nothing to decrypt.
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        // Sized up front, so the document is never copied by a growing buffer.
        let mut document = zeroize::Zeroizing::new(Vec::with_capacity(size as usize));
        store.read_for_view(record_id, &mut *document)?;
        match pdf_view::view_in_helper(&document, &password, page, width, &ticket) {
            pdf_view::Outcome::Shown(shown) => ViewedPage::from_rendered(shown, &ticket),
            pdf_view::Outcome::Refused(Refusal::WrongPassword) if given => {
                Err(VaultError::PdfWrongPassword)
            }
            pdf_view::Outcome::Refused(Refusal::WrongPassword) => Err(VaultError::PdfLocked),
            pdf_view::Outcome::Refused(Refusal::TooLarge) => Err(VaultError::PdfTooLarge),
            pdf_view::Outcome::Refused(Refusal::NoSuchPage) => Err(VaultError::Invalid),
            pdf_view::Outcome::Unavailable => Err(VaultError::PdfViewUnavailable),
            pdf_view::Outcome::NoSandbox => Err(VaultError::PdfViewNoSandbox),
            pdf_view::Outcome::Cancelled => Err(VaultError::Cancelled),
            pdf_view::Outcome::Refused(_) | pdf_view::Outcome::Failed => {
                Err(VaultError::PdfViewFailed)
            }
        }
    })
    .await;
    // A lock can also happen after the blocking task finishes, before this command resumes.
    if !ticket.is_current() {
        return Err(VaultError::Cancelled.into());
    }
    // What the reader is shown is what an explanation's sentence is checked against (#240), in
    // the session it was shown in: a lock since makes `session` a stale one.
    if let Ok(shown) = &result {
        picks.note_shown_page(session, record_id, page, shown);
    }
    result
}

/// Stops any page being drawn: the reader closed.
#[tauri::command]
fn vault_view_cancel(app: tauri::AppHandle) {
    pdf_view::cancel_views();
    cancel_native_pdf(&app);
}

/// Cancels both the Android native reader and an older open still waiting to reach it.
fn cancel_native_pdf(_app: &tauri::AppHandle) {
    #[cfg(target_os = "ios")]
    {
        let generation = ios_pdf::GATE.next();
        let app = _app.clone();
        tauri::async_runtime::spawn(async move {
            tauri_plugin_ios_pdf::close(&app, generation).await;
        });
    }
    #[cfg(target_os = "android")]
    {
        let generation = android_pdf::GATE.next();
        let app = _app.clone();
        tauri::async_runtime::spawn(async move {
            tauri_plugin_android_pdf::close(&app, generation).await;
        });
    }
}

/// Called synchronously by the iOS lifecycle observer, including while a
/// native begin is queued or an export is running and no reader exists yet.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn mycarlos_pdf_background() {
    ios_pdf::GATE.next();
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativePdfRequest {
    record_id: Uuid,
    close_label: String,
}

/// iOS uses a separate, bridge-free native WebKit view, never the app webview.
#[tauri::command]
async fn vault_read_native_pdf(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    request: NativePdfRequest,
    activity: tauri::ipc::Channel<()>,
) -> CommandResult<()> {
    let store = store.pin();
    #[cfg(target_os = "ios")]
    {
        if request.close_label.is_empty()
            || request.close_label.len() > 128
            || request.close_label.chars().any(char::is_control)
        {
            return Err(VaultError::Invalid.into());
        }
        let generation = ios_pdf::GATE.next();
        // This native lifecycle epoch changes on backgrounding even when no
        // reader is visible yet. Returning to active cannot revive an old export.
        let epoch = tauri_plugin_ios_pdf::begin(&app)
            .await
            .ok_or_else(|| PublicError::from(VaultError::Cancelled))?;
        let (document, title) = run_blocking(store.arc(), move |store| {
            if !ios_pdf::GATE.current(generation) {
                return Err(VaultError::Cancelled);
            }
            ios_pdf::prepare(store, request.record_id)
        })
        .await?;
        if !ios_pdf::GATE.current(generation) {
            return Err(VaultError::Cancelled.into());
        }
        let encoded = zeroize::Zeroizing::new(BASE64.encode(&*document));
        drop(document);
        let activity_store = Arc::clone(store.arc());
        let activity_app = app.clone();
        let renderer_activity = activity;
        #[derive(Deserialize)]
        struct ReaderInput {
            event: String,
        }
        let reader_activity = ios_pdf::ActivityGate::new(generation);
        let activity = tauri::ipc::Channel::<()>::new(move |message| {
            let Ok(input) = message.deserialize::<ReaderInput>() else {
                return Ok(());
            };
            if reader_activity.accepts(&ios_pdf::GATE, &input.event) {
                if activity_store.idle().touch_before_deadline(Instant::now()) {
                    let _ = renderer_activity.send(());
                } else {
                    cancel_native_pdf(&activity_app);
                }
            }
            Ok(())
        });
        let shown = tauri_plugin_ios_pdf::open(
            &app,
            tauri_plugin_ios_pdf::Document {
                generation,
                epoch,
                data: &encoded,
                title: &title,
                close_label: &request.close_label,
                activity,
            },
        )
        .await;
        if !ios_pdf::GATE.current(generation) {
            return Err(VaultError::Cancelled.into());
        }
        if !shown {
            return Err(VaultError::PdfViewFailed.into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, store, request.record_id, request.close_label, activity);
        Err(VaultError::PdfViewUnavailable.into())
    }
}

/// The words the Android reader shows and speaks, from the page's own translations: the plugin has
/// none of its own. Short, with no control characters.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AndroidPdfLabels {
    close: String,
    previous: String,
    next: String,
    zoom_in: String,
    zoom_out: String,
    /// "Page {page} of {total}, picture of the letter": the placeholders are filled in natively.
    page: String,
    /// "Page {page} of {total}".
    page_status: String,
    /// "Page {page} of {total} could not be shown": said, and set as the page's description, where
    /// a page fails to render (it used to be dropped here, so the reader showed nothing).
    page_failed: String,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl AndroidPdfLabels {
    fn valid(&self) -> bool {
        [
            &self.close,
            &self.previous,
            &self.next,
            &self.zoom_in,
            &self.zoom_out,
            &self.page,
            &self.page_status,
            &self.page_failed,
        ]
        .into_iter()
        .all(|label| {
            !label.is_empty() && label.len() <= 160 && !label.chars().any(char::is_control)
        })
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AndroidPdfRequest {
    record_id: Uuid,
    labels: AndroidPdfLabels,
}

/// Android uses a separate, bridge-free native PdfRenderer view, never the app webview. The bytes
/// go from the vault into a sealed in-memory file and nowhere else (`android_pdf.rs`).
#[tauri::command]
async fn vault_read_android_pdf(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    request: AndroidPdfRequest,
    activity: tauri::ipc::Channel<()>,
) -> CommandResult<()> {
    let store = store.pin();
    #[cfg(target_os = "android")]
    {
        let store = store.pin();
        if !request.labels.valid() {
            return Err(VaultError::Invalid.into());
        }
        let generation = android_pdf::GATE.next();
        // The plugin's lifecycle epoch changes on backgrounding even when no reader is visible
        // yet, so returning to the app cannot revive an export that was already under way.
        let epoch = tauri_plugin_android_pdf::begin(&app)
            .await
            .ok_or_else(|| PublicError::from(VaultError::Cancelled))?;
        let (document, title) = run_blocking(store.arc(), move |store| {
            if !android_pdf::GATE.current(generation) {
                return Err(VaultError::Cancelled);
            }
            android_pdf::prepare(store, request.record_id)
        })
        .await?;
        if !android_pdf::GATE.current(generation) {
            return Err(VaultError::Cancelled.into());
        }
        // The descriptor stays ours until the reader has closed: the plugin duplicates it.
        let memfd = match android_pdf::sealed_memfd(&android_pdf::Linux, &document) {
            Ok(fd) => fd,
            // The system refuses a memfd: no file is made instead. A recoverable message.
            Err(_) => return Err(VaultError::PdfViewUnavailable.into()),
        };
        drop(document);
        let activity_store = Arc::clone(store.arc());
        let activity_app = app.clone();
        let renderer_activity = activity;
        #[derive(Deserialize)]
        struct ReaderInput {
            event: String,
        }
        let reader_activity = android_pdf::ActivityGate::new(generation);
        let activity = tauri::ipc::Channel::<()>::new(move |message| {
            let Ok(input) = message.deserialize::<ReaderInput>() else {
                return Ok(());
            };
            if reader_activity.accepts(&android_pdf::GATE, &input.event) {
                if activity_store.idle().touch_before_deadline(Instant::now()) {
                    let _ = renderer_activity.send(());
                } else {
                    cancel_native_pdf(&activity_app);
                }
            }
            Ok(())
        });
        use std::os::fd::AsRawFd;
        let shown = tauri_plugin_android_pdf::open(
            &app,
            tauri_plugin_android_pdf::Document {
                generation,
                epoch,
                fd: memfd.as_raw_fd(),
                size: memfd_size(&memfd),
                title: &title,
                labels: tauri_plugin_android_pdf::Labels {
                    close: &request.labels.close,
                    previous: &request.labels.previous,
                    next: &request.labels.next,
                    zoom_in: &request.labels.zoom_in,
                    zoom_out: &request.labels.zoom_out,
                    page: &request.labels.page,
                    page_status: &request.labels.page_status,
                    page_failed: &request.labels.page_failed,
                },
                activity,
            },
        )
        .await;
        drop(memfd);
        if !android_pdf::GATE.current(generation) {
            return Err(VaultError::Cancelled.into());
        }
        if !shown {
            return Err(VaultError::PdfViewFailed.into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, store, request.record_id, request.labels, activity);
        Err(VaultError::PdfViewUnavailable.into())
    }
}

#[cfg(target_os = "android")]
fn memfd_size(fd: &std::os::fd::OwnedFd) -> u64 {
    use std::os::fd::AsRawFd;
    // SAFETY: fstat on a descriptor this function borrows for the call.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(fd.as_raw_fd(), &mut stat) } == 0 {
        stat.st_size as u64
    } else {
        0
    }
}

/// Where a quoted span of a page's text is on the page picture (#292).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PageBoxesRequest {
    record_id: Uuid,
    page: u32,
    /// The span, in UTF-16 units of the page's readable text.
    start: u32,
    end: u32,
    /// The text the span holds, as the reader read it: the helper checks it is the same.
    quoted: String,
    /// The document's own password, when it is locked with one. Not the vault passphrase.
    password: Option<String>,
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for PageBoxesRequest {
    fn drop(&mut self) {
        if let Some(password) = self.password.as_mut() {
            password.zeroize();
        }
    }
}

/// The quote's rectangles on the page picture, one per line run, as fractions of its width
/// and height from the top left ([left, top, right, bottom]); none, and why, when the helper
/// cannot place every word of it exactly.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct PageBoxesAnswer {
    rects: Vec<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    absent: Option<&'static str>,
}

impl PageBoxesAnswer {
    fn from_outcome(outcome: pdf_view::BoxesOutcome, given: bool) -> Result<Self, VaultError> {
        use pdf_unlock::Refusal;
        use pdf_view::BoxesOutcome;
        match outcome {
            BoxesOutcome::Found(rects) => Ok(Self {
                rects: rects
                    .into_iter()
                    .map(|rect| rect.map(|side| f64::from(side) / page_boxes::UNIT))
                    .collect(),
                absent: None,
            }),
            BoxesOutcome::Absent(absent) => Ok(Self {
                rects: Vec::new(),
                absent: Some(absent.name()),
            }),
            BoxesOutcome::Refused(Refusal::WrongPassword) if given => {
                Err(VaultError::PdfWrongPassword)
            }
            BoxesOutcome::Refused(Refusal::WrongPassword) => Err(VaultError::PdfLocked),
            BoxesOutcome::Refused(Refusal::TooLarge) => Err(VaultError::PdfTooLarge),
            BoxesOutcome::Refused(Refusal::NoSuchPage) => Err(VaultError::Invalid),
            BoxesOutcome::Unavailable => Err(VaultError::PdfViewUnavailable),
            BoxesOutcome::NoSandbox => Err(VaultError::PdfViewNoSandbox),
            BoxesOutcome::Cancelled => Err(VaultError::Cancelled),
            BoxesOutcome::Refused(_) | BoxesOutcome::Failed => Err(VaultError::PdfViewFailed),
        }
    }
}

/// Where a quote from a page's text is on the page picture, for Show me in the document (#292). The
/// record is decrypted into memory only and handed to the PDF helper, as for a page view
/// (`pdf_view::boxes_in_helper`). A newer such request, a lock or the reader closing stops it;
/// a page request does not.
#[tauri::command]
async fn vault_page_boxes(
    store: State<'_, StoreHandle>,
    mut request: PageBoxesRequest,
) -> CommandResult<PageBoxesAnswer> {
    let store = store.pin();
    if request
        .password
        .as_ref()
        .is_some_and(|password| password.len() > pdf_unlock::MAX_PASSWORD_BYTES)
        || request.quoted.len() > page_boxes::MAX_SPAN_TEXT_BYTES
    {
        return Err(VaultError::Invalid.into());
    }
    let (record_id, page) = (request.record_id, request.page);
    let span = (request.start, request.end);
    let quoted = std::mem::take(&mut request.quoted);
    let given = request.password.is_some();
    let password = zeroize::Zeroizing::new(request.password.take().unwrap_or_default());
    drop(request);
    let ticket = pdf_view::ViewTicket::boxes();
    let result = run_blocking(store.arc(), move |store| {
        let size = store
            .snapshot()?
            .records
            .iter()
            .find(|record| record.id == record_id)
            .ok_or(VaultError::NotFound)?
            .plaintext_size;
        if size > pdf_unlock::MAX_LOCKED_PDF_BYTES as u64 {
            return Err(VaultError::PdfTooLarge);
        }
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        let mut document = zeroize::Zeroizing::new(Vec::with_capacity(size as usize));
        store.read_for_view(record_id, &mut *document)?;
        PageBoxesAnswer::from_outcome(
            pdf_view::boxes_in_helper(&document, &password, page, span, &quoted, &ticket),
            given,
        )
    })
    .await;
    if !ticket.is_current() {
        return Err(VaultError::Cancelled.into());
    }
    result
}

/// A document's whole text for the AI helper (#72 part B, AI-10).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DocumentTextRequest {
    record_id: Uuid,
    /// Who asks: the screen's own id, so that its cancel ends only this read.
    read_id: Uuid,
    /// The document's own password, when it is locked with one. Not the vault passphrase.
    password: Option<String>,
}

impl Drop for DocumentTextRequest {
    fn drop(&mut self) {
        if let Some(password) = self.password.as_mut() {
            password.zeroize();
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentPageText {
    index: u32,
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentText {
    page_count: u32,
    pages: Vec<DocumentPageText>,
    joined: String,
    /// In UTF-16 units, which page code counts in.
    page_starts: Vec<u32>,
    empty_pages: Vec<u32>,
    cut_pages: Vec<u32>,
    failed_pages: Vec<u32>,
    truncated: bool,
    /// The preview ticket that lets this text be saved once (AI-02).
    ticket: Uuid,
}

/// The most pages, and the most text joined, a text read returns.
const MAX_TEXT_PAGES: u32 = 50;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// The width the pages are drawn at: tiny, and never 0 pixels high.
const TEXT_READ_WIDTH: u32 = 64;
/// The whole read, all pages, is bounded in time.
const TEXT_READ_TIME_LIMIT: Duration = Duration::from_secs(180);
/// A page this close to the helper's page limit was cut by it, silently.
const PAGE_CUT_MARGIN: usize = 3;

/// Reads the whole text of a stored PDF for the AI helper's preview (#72
/// part B, AI-10): decrypts it once into memory and asks the sandboxed PDF
/// helper for each page's readable text, at a tiny width, discarding the
/// pictures. Computers only. Capped at 50 pages and 1 MiB, whole pages;
/// pages cut, failed or empty are listed, never dropped silently. Issues
/// the preview ticket the save needs.
#[tauri::command]
async fn vault_document_text(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    mut request: DocumentTextRequest,
) -> CommandResult<DocumentText> {
    let store = store.pin();
    use pdf_unlock::Refusal;
    if !cfg!(desktop) {
        return Err(VaultError::PdfViewUnavailable.into());
    }
    if request
        .password
        .as_ref()
        .is_some_and(|password| password.len() > pdf_unlock::MAX_PASSWORD_BYTES)
    {
        return Err(VaultError::Invalid.into());
    }
    let record_id = request.record_id;
    let read_id = request.read_id;
    let given = request.password.is_some();
    let password = zeroize::Zeroizing::new(request.password.take().unwrap_or_default());
    drop(request);
    let ticket = pdf_view::ViewTicket::text_for(read_id);
    let session = picks.session();
    let result = run_blocking(store.arc(), move |store| {
        let snapshot = store.snapshot()?;
        let record = snapshot
            .records
            .iter()
            .find(|record| record.id == record_id)
            .ok_or(VaultError::NotFound)?;
        // Refused before anything is decrypted.
        if !record.available || record.hidden.is_some() {
            return Err(VaultError::NotFound);
        }
        if !(record.media_type == "application/pdf"
            || record.display_name.to_ascii_lowercase().ends_with(".pdf"))
        {
            return Err(VaultError::NotPdf);
        }
        if record.plaintext_size > pdf_unlock::MAX_LOCKED_PDF_BYTES as u64 {
            return Err(VaultError::PdfTooLarge);
        }
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        let started = Instant::now();
        let mut document =
            zeroize::Zeroizing::new(Vec::with_capacity(record.plaintext_size as usize));
        store.read_for_view(record_id, &mut *document)?;
        let mut text = DocumentText {
            page_count: 0,
            pages: Vec::new(),
            joined: String::new(),
            page_starts: Vec::new(),
            empty_pages: Vec::new(),
            cut_pages: Vec::new(),
            failed_pages: Vec::new(),
            truncated: false,
            ticket: Uuid::nil(),
        };
        let mut joined_units = 0u32;
        let mut index = 0u32;
        loop {
            if !ticket.is_current() {
                return Err(VaultError::Cancelled);
            }
            if started.elapsed() > TEXT_READ_TIME_LIMIT {
                text.truncated = true;
                break;
            }
            let outcome =
                pdf_view::view_in_helper(&document, &password, index, TEXT_READ_WIDTH, &ticket);
            let page = match outcome {
                pdf_view::Outcome::Shown(page) => page,
                pdf_view::Outcome::Cancelled => return Err(VaultError::Cancelled),
                pdf_view::Outcome::Refused(Refusal::WrongPassword) if index == 0 && given => {
                    return Err(VaultError::PdfWrongPassword)
                }
                pdf_view::Outcome::Refused(Refusal::WrongPassword) if index == 0 => {
                    return Err(VaultError::PdfLocked)
                }
                pdf_view::Outcome::Refused(Refusal::TooLarge) => {
                    return Err(VaultError::PdfTooLarge)
                }
                pdf_view::Outcome::Unavailable => return Err(VaultError::PdfViewUnavailable),
                pdf_view::Outcome::NoSandbox => return Err(VaultError::PdfViewNoSandbox),
                _ if index == 0 => return Err(VaultError::PdfViewFailed),
                _ => {
                    // One page the helper refused: named, and the rest read.
                    text.failed_pages.push(index);
                    index += 1;
                    if index >= text.page_count || index >= MAX_TEXT_PAGES {
                        break;
                    }
                    continue;
                }
            };
            if index == 0 {
                text.page_count = page.page_count;
                if page.page_count > MAX_TEXT_PAGES {
                    text.truncated = true;
                }
            }
            let page_text = page.readable_text;
            // Whole pages only: a page past the cap is left out, and said so.
            let separator = if text.pages.is_empty() { 0 } else { 2 };
            if text.joined.len() + separator + page_text.len() > MAX_TEXT_BYTES {
                text.truncated = true;
                break;
            }
            if page_text.len() + PAGE_CUT_MARGIN >= pdf_view::MAX_PAGE_TEXT_BYTES {
                text.cut_pages.push(index);
            }
            if page_text.trim().is_empty() {
                text.empty_pages.push(index);
            }
            if separator > 0 {
                text.joined.push_str("\n\n");
                joined_units += 2;
            }
            text.page_starts.push(joined_units);
            joined_units += page_text.encode_utf16().count() as u32;
            text.joined.push_str(&page_text);
            text.pages.push(DocumentPageText {
                index,
                text: page_text,
            });
            index += 1;
            if index >= text.page_count || index >= MAX_TEXT_PAGES {
                break;
            }
        }
        if !ticket.is_current() {
            return Err(VaultError::Cancelled);
        }
        Ok(text)
    })
    .await;
    // A lock can also happen after the blocking task finishes, before this command resumes.
    if !ticket.is_current() {
        return Err(VaultError::Cancelled.into());
    }
    let mut text = result?;
    let cut_after_page = text
        .truncated
        .then(|| text.pages.last().map(|page| page.index + 1))
        .flatten();
    text.ticket = picks.store_text(
        session,
        TextTicket {
            record_id,
            cut_after_page,
            truncated: text.truncated,
            pages_missing: !(text.empty_pages.is_empty()
                && text.cut_pages.is_empty()
                && text.failed_pages.is_empty()),
            last_index: text.pages.last().map(|page| page.index),
            page_count: text.page_count,
            pages_digest: pages_digest(
                text.pages
                    .iter()
                    .map(|page| (page.index, page.text.as_str())),
            ),
        },
    );
    Ok(text)
}

/// Which text read to stop: the id the screen gave when it asked.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TextReadCancelRequest {
    read_id: Uuid,
}

/// Stops a text still being read when the screen that asked for it closes:
/// the preview, or the reader's Summary. Another screen's read goes on, and
/// the reader's pages are not touched.
#[tauri::command]
fn vault_document_text_cancel(request: TextReadCancelRequest) {
    pdf_view::cancel_text_read(request.read_id);
}

/// What the vault knows about a document's patient, for the remover in page
/// code (#72 part B): names and birth dates from the profiles, and the
/// patient, provider and clinic from the document's delivery manifest.
#[tauri::command]
async fn vault_record_known_details(
    store: State<'_, StoreHandle>,
    request: RecordIdRequest,
) -> CommandResult<vault::KnownIdentifiers> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.known_identifiers(request.record_id)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TextExportPickRequest {
    record_id: Uuid,
    ticket: Uuid,
}

/// Opens the save picker for an anonymized text (#72 part B, AI-02), with a
/// generic name in the app's language, never the document's title. Needs
/// a valid preview ticket. Returns the pick id, or `None` when cancelled.
#[tauri::command]
async fn vault_export_text_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: TextExportPickRequest,
    locale: Option<UiLocale>,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let record_id = request.record_id;
    picks.peek_text(request.ticket, record_id)?;
    let session = picks.session();
    let suggested_name = locale
        .unwrap_or_default()
        .text(MessageId::AiHelperExportFileName)?;
    let _open = ActivityHold::new(store.idle());
    let destination = tauri::async_runtime::spawn_blocking(move || {
        save_dialog(&app)
            .set_file_name(suggested_name)
            .blocking_save_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    Ok(destination.map(|destination| picks.store_text_export(session, record_id, destination)))
}

/// The most text a save takes, in UTF-8 bytes.
const MAX_EXPORT_TEXT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TextExportPickedRequest {
    pick_id: Uuid,
    record_id: Uuid,
    ticket: Uuid,
    text: String,
    /// Ranges (UTF-16) of medical terms the patient kept (#366). A claim, not a fact: the native
    /// re-check spares a hit only inside a range that is an allow-listed phrase in its own list.
    #[serde(default)]
    kept: Vec<text_recheck::Hit>,
}

/// How a text save ended: written, or refused with the ranges that still
/// hold a vault identifier or a code point the cleaning drops, for the
/// preview to mark. Nothing is written when refused.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TextSaveOutcome {
    saved: bool,
    hits: Vec<text_recheck::Hit>,
}

/// The native re-check every text that leaves the preview goes through, whether it is saved or
/// copied (#72 part B, AI-02): too large, a code point the cleaning drops or a vault identifier
/// still standing, or a date that page code skipped. `Ok(hits)` with hits is a refusal; nothing may
/// be written or copied then. One function for both, so that Copy is never weaker than Save.
async fn recheck_export_text(
    store: &Arc<VaultStore>,
    record_id: Uuid,
    text: &str,
    kept: &[text_recheck::Hit],
) -> CommandResult<Vec<text_recheck::Hit>> {
    // Refused before anything else looks at the text.
    if text.len() > MAX_EXPORT_TEXT_BYTES {
        return Err(VaultError::Invalid.into());
    }
    let hits = text_recheck::forbidden_ranges(text);
    if !hits.is_empty() {
        return Ok(hits);
    }
    let known = run_blocking(store, move |store| store.known_identifiers(record_id)).await?;
    // A medical term the patient kept ("Graves' disease") is not an identifier, but only as the
    // native allow-list reads it (#366): never on the page's word.
    let hits = text_recheck::without_kept_terms(
        text,
        text_recheck::identifier_hits(text, &known.names, &known.birth_dates),
        kept,
    );
    if !hits.is_empty() {
        return Ok(hits);
    }
    // The remover sends no date: each is a placeholder. One still standing
    // means page code skipped it (AI-01, AI-02).
    Ok(text_recheck::date_hits(text))
}

/// The file a save writes, and exactly what a copy returns: the fixed first line (and the cut
/// line) from the app's language, written here, never by page code.
fn compose_export_text(
    locale: UiLocale,
    text: &str,
    cut_after_page: Option<u32>,
) -> CommandResult<String> {
    let mut content = locale.text(MessageId::AiHelperExportHeader)?;
    content.push_str("\n\n");
    content.push_str(text);
    if let Some(page) = cut_after_page {
        content.push_str("\n\n");
        content.push_str(
            &locale.render(MessageId::AiHelperExportCut, &[("page", &page.to_string())])?,
        );
    }
    content.push('\n');
    Ok(content)
}

/// Writes an anonymized text where the picker chose (#72 part B, AI-02):
/// after the native re-check, with the fixed first line (and the cut line)
/// from the app's language written here, never by page code. One save ends
/// the ticket.
#[tauri::command]
async fn vault_export_text_picked(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: TextExportPickedRequest,
    locale: Option<UiLocale>,
) -> CommandResult<TextSaveOutcome> {
    let store = store.pin();
    let record_id = request.record_id;
    // The size check comes first, before the ticket is looked at.
    if request.text.len() > MAX_EXPORT_TEXT_BYTES {
        return Err(VaultError::Invalid.into());
    }
    let ticket = picks.peek_text(request.ticket, record_id)?;
    let hits = recheck_export_text(store.arc(), record_id, &request.text, &request.kept).await?;
    if !hits.is_empty() {
        return Ok(TextSaveOutcome { saved: false, hits });
    }
    let content = compose_export_text(
        locale.unwrap_or_default(),
        &request.text,
        ticket.cut_after_page,
    )?;
    let destination = picks.take_text_export(request.pick_id, record_id)?;
    let Ok(destination_path) = destination.into_path() else {
        // Only computers read a document's text, and they pick paths.
        return Err(VaultError::Invalid.into());
    };
    run_blocking(store.arc(), move |store| {
        store.export_text_atomic(record_id, &destination_path, content.as_bytes())
    })
    .await?;
    // One save per ticket: it ends with the write, so a failed write (disk
    // full, say) leaves the preview able to try another place.
    picks.take_text(request.ticket, record_id)?;
    Ok(TextSaveOutcome {
        saved: true,
        hits: Vec::new(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TextExportCopyRequest {
    record_id: Uuid,
    ticket: Uuid,
    text: String,
    /// See `TextExportPickedRequest::kept`.
    #[serde(default)]
    kept: Vec<text_recheck::Hit>,
}

/// How a copy ended: the approved file text, to be put on the clipboard as it is, or a refusal
/// with the same ranges a save would give. Never both.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TextCopyOutcome {
    approved: Option<String>,
    hits: Vec<text_recheck::Hit>,
}

/// The text a copy may put on the clipboard (#72 part B): the same native re-check as a save, on
/// the same text, and the same file content a save would write, first line and cut line included.
/// Copy is never weaker than Save: the page writes to the clipboard only what this returns. It
/// leaves the ticket alone (a copy is not a save), so a save may still follow.
#[tauri::command]
async fn vault_export_text_copy(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: TextExportCopyRequest,
    locale: Option<UiLocale>,
) -> CommandResult<TextCopyOutcome> {
    let store = store.pin();
    if request.text.len() > MAX_EXPORT_TEXT_BYTES {
        return Err(VaultError::Invalid.into());
    }
    let record_id = request.record_id;
    let ticket = picks.peek_text(request.ticket, record_id)?;
    let hits = recheck_export_text(store.arc(), record_id, &request.text, &request.kept).await?;
    if !hits.is_empty() {
        return Ok(TextCopyOutcome {
            approved: None,
            hits,
        });
    }
    let content = compose_export_text(
        locale.unwrap_or_default(),
        &request.text,
        ticket.cut_after_page,
    )?;
    Ok(TextCopyOutcome {
        approved: Some(content),
        hits: Vec::new(),
    })
}

/// Moves files to another person, into the folders chosen. A file the
/// person already has stays where it is and is named in the outcome.
#[tauri::command]
async fn vault_move_to_person(
    store: State<'_, StoreHandle>,
    request: MoveToPersonRequest,
) -> CommandResult<vault::MoveOutcome> {
    let store = store.pin();
    vault::validate_folder_assignment_count(request.folder_ids.len()).map_err(PublicError::from)?;
    run_blocking(store.arc(), move |store| {
        store.move_to_profile(request.record_ids, request.profile_id, request.folder_ids)
    })
    .await
}

/// Files another app opened with myCarlos, on the Mac, iPhone and Android.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
fn receive_opened(app: &tauri::AppHandle, urls: &[Url]) {
    let Some(received) = app.try_state::<Arc<ReceivedFiles>>() else {
        return;
    };
    #[cfg(target_os = "android")]
    let own_authority = format!("{}.fileprovider", app.config().identifier);
    #[cfg(target_os = "android")]
    let platform = received::OpenedPlatform::Android {
        own_authority: &own_authority,
    };
    #[cfg(not(target_os = "android"))]
    let platform = received::OpenedPlatform::Apple;
    let sources = urls
        .iter()
        .filter_map(|url| received::accept_opened_url(url, platform))
        .collect();
    // Sealing a share into the inbox streams whole files to disk: never on the event loop, and on
    // ONE worker, so a flood of share events costs no thread each and the shares are handled in the
    // order they arrived (#420 review).
    let offered = urls.len();
    let received = received.inner().clone();
    share_worker(Box::new(move || received.receive(offered, sources)));
}

/// Hands a share's work to the app's one share worker, started on first use. A job that panics is
/// caught, so the worker lives on for the next share.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
fn share_worker(job: Box<dyn FnOnce() + Send>) {
    static WORKER: std::sync::OnceLock<std::sync::mpsc::Sender<Box<dyn FnOnce() + Send>>> =
        std::sync::OnceLock::new();
    let sender = WORKER.get_or_init(|| {
        let (sender, jobs) = std::sync::mpsc::channel::<Box<dyn FnOnce() + Send>>();
        std::thread::Builder::new()
            .name("share-receipt".into())
            .spawn(move || {
                for job in jobs {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            })
            .expect("the share worker thread starts");
        sender
    });
    let _ = sender.send(job);
}

/// Opens the save picker with a neutral suggested name (see `export_suggested_name`). Returns the
/// id of the chosen destination, or `None` when the picker was cancelled. The copy itself is
/// written by `vault_export_picked`.
#[tauri::command]
async fn vault_export_pick(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ExportRequest,
) -> CommandResult<Option<Uuid>> {
    let store = store.pin();
    let record_id = request.record_id;
    let local_date = request.local_date;
    let session = picks.session();
    // `export_name` still refuses a lost or hidden record before a picker opens; only its answer
    // (the document's own name) is not what the dialog is given.
    let suggested_name = export_suggested_name(
        &run_blocking(store.arc(), move |store| store.export_name(record_id)).await?,
        local_date.as_deref(),
        now_ms(),
    );
    let _open = ActivityHold::new(store.idle());
    let destination = tauri::async_runtime::spawn_blocking(move || {
        save_dialog(&app)
            .set_file_name(suggested_name)
            .blocking_save_file()
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?;
    Ok(destination.map(|destination| picks.store_export(session, record_id, destination)))
}

#[tauri::command]
async fn vault_export_picked(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: PickedExportRequest,
) -> CommandResult<()> {
    let store = store.pin();
    let record_id = request.record_id;
    let destination = picks.take_export(request.pick_id, record_id)?;

    if let Ok(destination_path) = destination.clone().into_path() {
        return run_blocking(store.arc(), move |store| {
            store.export_atomic(record_id, &destination_path)
        })
        .await;
    }

    // Android content providers can return a content URI rather than a filesystem path, so an
    // atomic rename is unavailable. Authenticate the complete object before opening/truncating
    // the selected URI; the second pass streams the verified plaintext to the provider.
    run_blocking(store.arc(), move |store| {
        store.export(record_id, std::io::sink())
    })
    .await?;

    // Opening the provider's document can block too, so it shares the blocking
    // task with the write. Only a failure after the open, which truncates the
    // destination, can leave a partial copy; a failed open changed nothing.
    run_blocking(store.arc(), move |store| {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        let opening = Opening::new(store.idle());
        let place = destination.to_string();
        let output = app
            .fs()
            .open(destination, options)
            .map_err(|_| VaultError::Storage)?;
        drop(opening);
        Ok(store.export_to_provider(record_id, &place, output, std::fs::File::sync_all))
    })
    .await?
    .map_err(|_| PublicError::partial_export())
}

/// Hides the documents shown as damaged (#71: they used to be removed).
#[tauri::command]
async fn vault_hide_unavailable_records(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: HideUnavailableRequest,
) -> CommandResult<Vec<Uuid>> {
    let store = store.pin();
    // As when one document is hidden: its tickets, kept answers and shown pages end, and a page
    // being drawn for it stops.
    for record_id in &request.confirmed {
        picks.forget_texts_for(*record_id);
    }
    pdf_view::cancel_views();
    let hidden = run_blocking(store.arc(), move |store| {
        store.hide_unavailable_records_covering(
            &request.confirmed,
            request.hidden_people_documents,
            request.hidden_folder_documents,
            now_ms(),
        )
    })
    .await
    .map_err(|error| match error.code {
        "recovery_mode" => PublicError::removal_not_possible(),
        _ => error,
    })?;
    // Pages drawn while it ran were of documents that are hidden now.
    for record_id in &hidden {
        picks.forget_texts_for(*record_id);
    }
    Ok(hidden)
}

/// Saves a photo taken with the camera dialog. The request's body is its
/// target and the JPEG (see `photo_request`).
#[tauri::command]
async fn vault_save_photo(
    store: State<'_, StoreHandle>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<vault::ImportOutcome> {
    let store = store.pin();
    // The IPC layer's own copy is freed when the call ends, but not
    // overwritten (THREAT_MODEL.md); these are.
    let (target, photo) = photo_request(request.body())?;
    run_blocking(store.arc(), move |store| save_photo(store, target, photo)).await
}

#[tauri::command]
async fn vault_is_photo(
    store: State<'_, StoreHandle>,
    request: PhotoRequest,
) -> CommandResult<bool> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| is_photo(store, request.record_id)).await
}

#[tauri::command]
async fn vault_view_photo(
    store: State<'_, StoreHandle>,
    request: PhotoRequest,
) -> CommandResult<String> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        view_photo(store, request.record_id)
    })
    .await
}

// ---- video recording and playback (#359) ------------------------------------
//
// The page records with the webview's own MediaRecorder and sends each piece
// (about one a second) here as base64 in the ordinary JSON arguments: a byte
// body would arrive on Android as a JSON array of numbers several times its
// size. Each piece carries a sequence number the vault checks. Playback goes
// by a token for the `mycarlos-video` address (video_scheme.rs); no path, id or
// name of a file ever reaches the page.

/// The most base64 text one piece may be: `MAX_RECORDING_PIECE` bytes, 4/3
/// larger, with room for padding. Checked before anything is decoded.
const MAX_VIDEO_PIECE_BASE64: usize = vault::MAX_RECORDING_PIECE / 3 * 4 + 8;
/// The most folders a recording may be filed in at once, as an import's.
const MAX_VIDEO_FOLDERS: usize = 64;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VideoStartRequest {
    profile_id: Uuid,
    folder_ids: Vec<Uuid>,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoStarted {
    recording_id: Uuid,
}

#[tauri::command]
async fn vault_video_start(
    store: State<'_, StoreHandle>,
    request: VideoStartRequest,
) -> CommandResult<VideoStarted> {
    let store = store.pin();
    if request.folder_ids.len() > MAX_VIDEO_FOLDERS {
        return Err(VaultError::Invalid.into());
    }
    run_blocking(store.arc(), move |store| {
        store
            .recording_start(
                request.profile_id,
                request.folder_ids,
                &request.name,
                now_ms(),
            )
            .map(|recording_id| VideoStarted { recording_id })
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VideoAppendRequest {
    recording_id: Uuid,
    sequence: u64,
    data: String,
}

// The piece's text is wiped however the command ends.
impl Drop for VideoAppendRequest {
    fn drop(&mut self) {
        self.data.zeroize();
    }
}

/// A piece's bytes from its base64 text: refused, before it is decoded, if the
/// text is longer than a piece may be.
fn decode_video_piece(data: &str) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    // The length of the text is checked, not of the bytes it would decode to:
    // decoding allocates a piece's size, and a hostile page could otherwise send
    // text for a far larger one before anything bounded it. The limit is the
    // base64 length of `MAX_RECORDING_PIECE` bytes (4/3 of it) plus padding.
    if data.len() > MAX_VIDEO_PIECE_BASE64 {
        return Err(VaultError::Invalid);
    }
    BASE64
        .decode(data)
        .map(Zeroizing::new)
        .map_err(|_| VaultError::Invalid)
}

#[tauri::command]
async fn vault_video_append(
    store: State<'_, StoreHandle>,
    request: VideoAppendRequest,
) -> CommandResult<vault::RecordingProgress> {
    let store = store.pin();
    let piece = decode_video_piece(&request.data)?;
    let (id, sequence) = (request.recording_id, request.sequence);
    drop(request);
    run_blocking(store.arc(), move |store| {
        store.recording_append_numbered(id, Some(sequence), &piece)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VideoRecordingRequest {
    recording_id: Uuid,
}

#[tauri::command]
async fn vault_video_pause(
    store: State<'_, StoreHandle>,
    request: VideoRecordingRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.recording_pause(request.recording_id)
    })
    .await
}

#[tauri::command]
async fn vault_video_resume(
    store: State<'_, StoreHandle>,
    request: VideoRecordingRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.recording_resume(request.recording_id)
    })
    .await
}

/// What ended a recording: the video that was added to the library, or nothing
/// (nothing complete had been recorded).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoSaved {
    record_id: Option<Uuid>,
}

#[tauri::command]
async fn vault_video_stop(
    store: State<'_, StoreHandle>,
    request: VideoRecordingRequest,
) -> CommandResult<VideoSaved> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store
            .recording_stop(request.recording_id, now_ms())
            .map(|record_id| VideoSaved { record_id })
    })
    .await
}

/// How much room there is to record: asked before the camera and microphone are
/// turned on, and again on every resume.
#[tauri::command]
async fn vault_video_space(store: State<'_, StoreHandle>) -> CommandResult<vault::RecordingSpace> {
    let store = store.pin();
    run_blocking(store.arc(), VaultStore::recording_space).await
}

/// The recordings a crash or a lock left unfinished, for the question at unlock.
#[tauri::command]
async fn vault_video_pending(
    store: State<'_, StoreHandle>,
) -> CommandResult<vault::PendingRecordings> {
    let store = store.pin();
    run_blocking(store.arc(), VaultStore::recordings_pending).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VideoRecoverRequest {
    recording_id: Uuid,
    keep: bool,
}

/// Answers the question at unlock: keep what was saved (it becomes a video) or
/// delete it.
#[tauri::command]
async fn vault_video_recover(
    store: State<'_, StoreHandle>,
    request: VideoRecoverRequest,
) -> CommandResult<VideoSaved> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store
            .recording_recover(request.recording_id, request.keep, now_ms())
            .map(|record_id| VideoSaved { record_id })
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VideoRecordRequest {
    record_id: Uuid,
}

/// Whether a record is a video myCarlos recorded: the history says it was added
/// with the camera, and its file starts as an MP4 does (`ftyp` at byte 4). The
/// origin decides, never the bytes alone: an iPhone's HEIC photo, an M4A voice
/// memo and a camera raw file also carry `ftyp`, and are not videos. The
/// details ask this before offering Play video.
fn is_video(store: &VaultStore, record_id: Uuid) -> Result<bool, VaultError> {
    if !store.added_with_camera(record_id)? {
        return Ok(false);
    }
    let mut start = FileStartN::<8>::default();
    let exported = store.read_for_view(record_id, &mut start);
    if start.complete() {
        return Ok(&start.bytes[4..8] == b"ftyp");
    }
    exported.map(|()| false)
}

#[tauri::command]
async fn vault_is_video(
    store: State<'_, StoreHandle>,
    request: VideoRecordRequest,
) -> CommandResult<bool> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| is_video(store, request.record_id)).await
}

/// Opens a stored video for playback: the token the page puts in a `<video>`'s
/// address, and the length of the file a player sees.
#[tauri::command]
async fn vault_video_open(
    store: State<'_, StoreHandle>,
    request: VideoRecordRequest,
) -> CommandResult<vault::PlaybackOpened> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.playback_open(request.record_id)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VideoCloseRequest {
    token: String,
}

/// Ends one video's playback (the player closed). Locking ends every one.
#[tauri::command]
async fn vault_video_close(
    store: State<'_, StoreHandle>,
    request: VideoCloseRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.playback_close(&request.token);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn vault_is_locked_pdf(
    store: State<'_, StoreHandle>,
    request: PhotoRequest,
) -> CommandResult<bool> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        is_locked_pdf(store, request.record_id)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UnlockPdfRequest {
    record_id: Uuid,
    password: String,
}

// Wiped however the command ends, including a try refused before it runs.
impl Drop for UnlockPdfRequest {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

/// Unlocks a stored PDF with the password the patient typed (#54); see
/// `unlock_pdf`. The password is used once and wiped.
/// Unlock by name (#357, PR 4b). A name and a passphrase choose the vault: the vaults the name
/// matched are tried with the passphrase, decoys fill the rest to a fixed number of derivations, and
/// the one that opens becomes the vault the screen is on (the old one locked, the app's work for it
/// stopped). **One counted try per attempt, taken BEFORE the name is looked up**, on the one
/// device-wide counter: an unknown name, a name whose vault was never made and a wrong passphrase
/// are all `wrong_passphrase`, count the same and take the same derivations. An empty name is the
/// default vault, as `vault_unlock`. The opened vault gets the same follow-up as `vault_unlock`.
#[tauri::command]
async fn vault_unlock_named(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    received: State<'_, Arc<ReceivedFiles>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: NamedPassphraseRequest,
) -> CommandResult<VaultSnapshot> {
    let store = store.pin();
    supplied_vault_name(&request.name)?;
    // As `vault_unlock`, which the lock screen no longer calls for a sign-in: iOS opens no vault
    // while the data folder cannot be kept out of device backups (backup_exclusion.rs), and an
    // unlock that finishes after the window was closed to the tray is closed again and refused
    // (#206), or the vault would stay open in a window nobody sees (#562 review).
    backup_exclusion::ensure().map_err(PublicError::from)?;
    let started = desktop_background::opening_epoch();
    let relock = Arc::clone(picks.inner());
    let picks = Arc::clone(picks.inner());
    let received = Arc::clone(received.inner());
    let back_received = Arc::clone(&received);
    let vaults = store.clone();
    let opened = tried(
        throttle.inner(),
        Attempt::Unlock,
        Holds::of(&store),
        async move {
            let name = zeroize::Zeroizing::new(std::mem::take(&mut request.name));
            let passphrase = zeroize::Zeroizing::new(std::mem::take(&mut request.passphrase));
            drop(request);
            tauri::async_runtime::spawn_blocking(move || {
                vaults
                    .unlock_named(&name, &passphrase, || {
                        cancel_native_pdf(&app);
                        stop_work_for_switch(&picks, &received)
                    })
                    // As `vault_unlock`: a pick that read the old session passes no check in the new one.
                    .inspect(|_| picks.clear())
            })
            .await
            .map_err(|_| PublicError::from(VaultError::Storage))?
            .map_err(Into::into)
        },
    )
    .await?;
    refuse_moved_unlock_closed_meanwhile(&opened, &store, &relock, &back_received, started).await?;
    after_open(&opened, &store.all());
    run_blocking(&opened, VaultStore::snapshot).await
}

/// `refuse_unlock_closed_meanwhile` for a command that moved the screen to another vault (a
/// named unlock, an add): when it refuses, the vault it locked again is not left on the lock
/// screen as the vault "Forgot your passphrase?" would act on, so the screen goes back to the
/// default vault, as every other lock does (#562 review).
async fn refuse_moved_unlock_closed_meanwhile(
    opened: &Arc<VaultStore>,
    vaults: &StoreHandle,
    picks: &Arc<PendingPicks>,
    received: &Arc<ReceivedFiles>,
    started: desktop_background::OpeningEpoch,
) -> CommandResult<()> {
    let vaults = vaults.pin();
    let refused = refuse_unlock_closed_meanwhile(opened, picks, started).await;
    if refused.is_err() {
        send_screen_to_default(&vaults, picks, received).await;
    }
    refused
}

/// Moves the screen back to the default vault if it is on a locked one (a vault that is open is
/// never left: the move is refused), on the blocking pool. Safe to call whenever a command that
/// may have locked the screen's vault ends without opening another (#562 review).
async fn send_screen_to_default(
    vaults: &StoreHandle,
    picks: &Arc<PendingPicks>,
    received: &Arc<ReceivedFiles>,
) {
    let vaults = vaults.pin();
    let picks = Arc::clone(picks);
    let received = Arc::clone(received);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        vaults.return_to_default(|| stop_work_for_switch(&picks, &received))
    })
    .await;
}

/// When the last vault add began (milliseconds, 0 when none has since the app started): the one add
/// per [`ADD_INTERVAL_MS`] rule of `vault_add_vault` (#562 review F2).
static LAST_ADD_MS: AtomicU64 = AtomicU64::new(0);
/// The least time between two adds of a vault. Far longer than a person needs for a second vault,
/// and long enough that adding vaults is not a way to wear the device down (there is no limit on
/// how many a device holds, Ben 30 Nov: this rate limit is the limit).
const ADD_INTERVAL_MS: u64 = 5 * 60 * 1000;

/// Takes the one place for an add at `now_ms`, atomically: `Ok` with what was there before (for
/// [`release_add`]), or `Err` with the milliseconds left before another add may begin. A clock set
/// back behind the last add is not a wait that never ends: it lets the add through.
fn reserve_add(last: &AtomicU64, now_ms: u64) -> Result<u64, u64> {
    let mut seen = last.load(Ordering::Acquire);
    loop {
        if seen != 0 && now_ms >= seen && now_ms < seen.saturating_add(ADD_INTERVAL_MS) {
            return Err(seen.saturating_add(ADD_INTERVAL_MS) - now_ms);
        }
        match last.compare_exchange(seen, now_ms, Ordering::AcqRel, Ordering::Acquire) {
            Ok(before) => return Ok(before),
            Err(changed) => seen = changed,
        }
    }
}

/// Gives the place back when the add made no vault, unless another add has taken it since.
fn release_add(last: &AtomicU64, taken_at_ms: u64, before: u64) {
    let _ = last.compare_exchange(taken_at_ms, before, Ordering::AcqRel, Ordering::Acquire);
}

/// How long after a DECLINED confirmation dialog the next add must wait (#562 re-review F-A).
/// A declined dialog made no vault, so it gives the five-minute place back; but then nothing would
/// meter the dialogs themselves, and a page on the lock screen could put up one operating-system
/// message box after another (and each one holds the name-attempt slot, so every unlock by name
/// answers "busy" while it is open). A minute is long enough to stop that loop and short enough
/// that a person who clicked the wrong button is not made to wait long.
const DECLINE_COOLDOWN_MS: u64 = 60 * 1000;

/// After the dialog was declined at `declined_at_ms`: instead of giving the place back whole, keeps
/// it taken until [`DECLINE_COOLDOWN_MS`] after the decline (the next add answers a wait of that
/// time, with no dialog), unless another add has taken the place since. The place is moved back so
/// that its interval ends at the cooldown's end, never later than the full interval would.
fn hold_add_after_decline(last: &AtomicU64, taken_at_ms: u64, declined_at_ms: u64) {
    let held_from = declined_at_ms
        .saturating_add(DECLINE_COOLDOWN_MS)
        .saturating_sub(ADD_INTERVAL_MS)
        .max(1);
    let _ = last.compare_exchange(taken_at_ms, held_from, Ordering::AcqRel, Ordering::Acquire);
}

/// Add a vault (#357 4c). The name is what the owner will type to find it, the passphrase opens it
/// and the profile name is its first person; the vault is created first and its name written second
/// (`VaultSlots::add_vault_confirmed`), and the new vault becomes the one the screen is on, opened
/// empty, only after it exists. An add is not a guess, so it is not counted on the device-wide
/// counter, but it is refused while a wait is running: a screen the device has locked out must not
/// be a way to make vaults. Adding never clears the counter (the counts are about the device).
///
/// **The authority is a trusted native confirmation** (SLOT-02, Ben's decision on #562): an OS
/// message box the page can neither draw nor click, shown before anything is created, with the
/// screen's vault LOCKED (a new person can set a vault up from the lock screen; an existing vault is
/// never opened, switched to or changed by it) or OPEN (then the vault is locked first, natively, as
/// before, and the dialog is asked too, so a page in an open vault cannot add one without a human
/// click). A refused dialog is `cancelled` and nothing was written. Besides the dialog: at most one
/// add every five minutes, locked adds included, and no cap on the number of vaults. A taken name
/// keeps its words (`already_exists`) before the dialog, locked screen or open vault alike, and
/// keeps the add's place taken, so names can be tested once every five minutes. A refusal after the vault was
/// made (the window was closed to the tray meanwhile, or the old vault began something while the
/// new one was made) leaves the new vault registered and locked: the screen must say it was already
/// added, not offer to add it again.
#[tauri::command]
async fn vault_add_vault(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    received: State<'_, Arc<ReceivedFiles>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: AddVaultRequest,
    locale: Option<UiLocale>,
) -> CommandResult<VaultSnapshot> {
    let store = store.pin();
    // iOS: no vault is created while the data folder cannot be kept out of device backups
    // (backup_exclusion.rs), as for `vault_create` (#562 review).
    backup_exclusion::ensure().map_err(PublicError::from)?;
    // The trusted native confirmation (an OS message box the page can neither draw nor click),
    // asked by `add_vault_confirmed` before anything is created, with the screen's vault locked or
    // open: a new person can set a vault up from the lock screen, and a page in an open vault
    // cannot add one without a human click. Its words come before anything is taken or written.
    let locale = locale.unwrap_or_default();
    let title = locale.text(MessageId::NativeAddVaultTitle)?;
    let message = locale.text(MessageId::NativeAddVaultMessage)?;
    let decline = locale.text(MessageId::NativeAddVaultDecline)?;
    let go_ahead = locale.text(MessageId::NativeAddVaultConfirm)?;
    let cancel = locale.text(MessageId::NativeCancel)?;
    let dialog_app = app.clone();
    let reader_app = app.clone();
    // As `vault_create` and `vault_unlock`: an add that finishes after the window was closed to the
    // tray is closed again and refused (#206), or the new vault would open in a window nobody sees.
    let started = desktop_background::opening_epoch();
    let relock = Arc::clone(picks.inner());
    let picks = Arc::clone(picks.inner());
    let received = Arc::clone(received.inner());
    let back_received = Arc::clone(&received);
    let now = now_ms();
    if let Some(left) = on_throttle(throttle.inner(), move |throttle| {
        throttle.wait(Attempt::Unlock, now)
    })
    .await?
    {
        return Err(PublicError::wait(left));
    }
    let vaults = store.clone();
    let name = zeroize::Zeroizing::new(std::mem::take(&mut request.name));
    let passphrase = zeroize::Zeroizing::new(std::mem::take(&mut request.passphrase));
    let profile = std::mem::take(&mut request.initial_profile_name);
    drop(request);
    // At most one add every `ADD_INTERVAL_MS`, whoever asks (#562 review F2): a page in an unlocked
    // vault could otherwise add vaults one after another, each opening the next. The place is taken
    // before the add and given back if it did not make a vault, so a mistyped form costs nothing.
    let reserved = reserve_add(&LAST_ADD_MS, now).map_err(PublicError::wait)?;
    // A refused add that still made a vault (its name could not be written, and the new vault was
    // removed again) keeps its place taken: such failures stay metered.
    let made_before = store.vaults_made();
    let added = tauri::async_runtime::spawn_blocking(move || {
        vaults
            .add_vault_confirmed(
                || {
                    confirmed_natively(
                        &dialog_app,
                        &title,
                        message.clone(),
                        &decline,
                        &go_ahead,
                        &cancel,
                    )
                },
                &name,
                &passphrase,
                &profile,
                now_ms(),
                || {
                    cancel_native_pdf(&app);
                    stop_work_for_switch(&picks, &received)
                },
            )
            // As `vault_create`: a pick that read the old session passes no check in the new one.
            .inspect(|_| picks.clear())
    })
    .await;
    // Again once the add has locked the open vault, as `vault_lock` does: the cancel above runs
    // before that lock, so a native reader still being opened meanwhile stops here. It also runs
    // when the add was refused before any lock (a name taken, the dialog declined): at worst a
    // reader the patient had open closes, as the add is asked for over the library.
    cancel_native_pdf(&reader_app);
    let opened = match added {
        Ok(Ok(opened)) => opened,
        Ok(Err(error)) => {
            // An add from an open vault locks it first (natively): whatever then refused, the lock
            // screen must not stay on that vault while the name field says Main, with "Forgot your
            // passphrase?" acting on it (#562 review).
            send_screen_to_default(&store, &relock, &back_received).await;
            if store.vaults_made() == made_before {
                if matches!(error, VaultError::Cancelled) {
                    // The dialog was shown and declined: a short cooldown, not the whole place
                    // back, so the dialogs themselves are metered (#562 re-review F-A).
                    hold_add_after_decline(&LAST_ADD_MS, now, now_ms());
                } else if matches!(error, VaultError::AlreadyExists) {
                    // "That name is taken" is answered before the dialog, with every vault locked
                    // too, so it is a way to test whether a name exists. The place stays taken:
                    // one such answer every five minutes (#562 review), and no wrong-try is
                    // counted.
                } else {
                    release_add(&LAST_ADD_MS, now, reserved);
                }
            }
            return Err(PublicError::from(error));
        }
        Err(_) => {
            send_screen_to_default(&store, &relock, &back_received).await;
            if store.vaults_made() == made_before {
                release_add(&LAST_ADD_MS, now, reserved);
            }
            return Err(PublicError::from(VaultError::Storage));
        }
    };
    // The vault is made and stays registered; it is locked again and the screen is told no.
    refuse_moved_unlock_closed_meanwhile(&opened, &store, &relock, &back_received, started).await?;
    after_open(&opened, &store.all());
    run_blocking(&opened, VaultStore::snapshot).await
}

/// "Find my other vaults" (#357 4c-2): tries the passphrase on each folder the registry does not
/// list, one derivation each, every one counted on the device-wide counter (it is a guess at
/// those vaults). Writes nothing and opens nothing for good. Not granted to the renderer until
/// the several-vaults screen exists.
#[tauri::command]
async fn vault_find_other_vaults(
    store: State<'_, StoreHandle>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    mut request: FindVaultsRequest,
) -> CommandResult<FoundVaultsReply> {
    let store = store.pin();
    let throttle = Arc::clone(throttle.inner());
    let passphrase = zeroize::Zeroizing::new(std::mem::take(&mut request.passphrase));
    drop(request);
    let found = tauri::async_runtime::spawn_blocking(move || {
        let started = std::cell::Cell::new(None);
        store.find_unlisted_vaults(
            &passphrase,
            || {
                let begun = throttle.begin(Attempt::Unlock, now_ms())?;
                started.set(Some(begun));
                Ok(())
            },
            |outcome| {
                if let Some(begun) = started.take() {
                    // A vault the search opens is one of several (the registry's, and this one the
                    // registry does not list): it says nothing of guesses at the others, so it
                    // never clears the counts, in the middle of a search least of all (#562
                    // review F1).
                    let outcome = if outcome == Outcome::Right {
                        Outcome::RightWithOthers
                    } else {
                        outcome
                    };
                    throttle.settle(Attempt::Unlock, begun, outcome, now_ms());
                }
            },
        )
    })
    .await
    .map_err(|_| PublicError::from(VaultError::Storage))?
    .map_err(|error| match error {
        vault_slots::FindError::Wait { left, .. } => PublicError::wait(left),
        vault_slots::FindError::Vault(error) => PublicError::from(error),
    })?;
    Ok(FoundVaultsReply {
        found: found.found.iter().map(|slot| slot.text()).collect(),
        not_opened: found.not_opened,
        empty: found.empty,
    })
}

/// Gives the vaults a search found the names their owner chose, so they are found by name again
/// (#357 4c-2). All or none. Not granted to the renderer yet.
#[tauri::command]
async fn vault_name_found_vaults(
    store: State<'_, StoreHandle>,
    mut request: NameFoundRequest,
) -> CommandResult<()> {
    let store = store.pin();
    // A list longer than anyone has vaults to name is refused before any of it is read (#562 review
    // F3). Each name's own length is refused, before it is normalised, by the registry.
    const MOST_NAMES_AT_ONCE: usize = 64;
    if request.vaults.len() > MOST_NAMES_AT_ONCE {
        return Err(VaultError::Invalid.into());
    }
    let mut named = Vec::new();
    for vault in &mut request.vaults {
        let slot = vault_registry::SlotId::parse(&vault.id)
            .ok_or_else(|| PublicError::from(VaultError::Invalid))?;
        named.push((slot, std::mem::take(&mut vault.name)));
    }
    drop(request);
    tauri::async_runtime::spawn_blocking(move || store.register_found(&named))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
        .map_err(Into::into)
}

#[tauri::command]
async fn vault_unlock_pdf(
    store: State<'_, StoreHandle>,
    mut request: UnlockPdfRequest,
) -> CommandResult<UnlockedPdf> {
    let store = store.pin();
    let record_id = request.record_id;
    let password = zeroize::Zeroizing::new(std::mem::take(&mut request.password));
    drop(request);
    run_blocking(store.arc(), move |store| {
        // The helper's time counts as activity: the vault does not lock under it.
        let _opening = Opening::new(store.idle());
        unlock_pdf(store, record_id, &password, pdf_unlock::unlock_in_helper)
    })
    .await
}

/// The patient opened these documents, so they stop being "new" on this device (the New marker,
/// `new_marker.rs`). Writes the small local seen file only, never the vault.
#[tauri::command]
async fn vault_mark_seen(
    store: State<'_, StoreHandle>,
    request: MarkSeenRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.mark_seen(&request.record_ids)
    })
    .await
}

/// "Mark all as seen": every clinic document the patient can see now stops being new.
#[tauri::command]
async fn vault_mark_all_seen(store: State<'_, StoreHandle>) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| store.mark_all_seen()).await
}

/// Hides a document (#71). There is no command that deletes one.
#[tauri::command]
async fn vault_hide_record(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: RecordIdRequest,
) -> CommandResult<()> {
    let store = store.pin();
    // A hidden document's text can no longer be saved (#72, AI-02), and a page being drawn for
    // it stops.
    picks.forget_texts_for(request.record_id);
    pdf_view::cancel_views();
    let record_id = request.record_id;
    let hidden = run_blocking(store.arc(), move |store| {
        store.hide_record(request.record_id, now_ms())
    })
    .await;
    // A page drawn while it ran was of a document that is hidden now.
    picks.forget_texts_for(record_id);
    hidden
}

/// Keeps the AI helper's answer with its document, encrypted (#72 part D).
#[tauri::command]
async fn vault_ai_result_save(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: SaveAiResultRequest,
) -> CommandResult<vault::AiResultInfo> {
    let store = store.pin();
    // The answer is the runtime's own, kept when it was given (#212): page code
    // only names it and adds a summary's source places.
    let answer = picks
        .kept_ai_answer(request.kept_id, request.record_id)
        .ok_or(vault::VaultError::Invalid)?;
    let (input, content) = answer
        .checked_content(request.sources.as_deref())
        .map_err(summary_error)?
        .ok_or(vault::VaultError::Invalid)?;
    // Still checked as the reader's answers are: the caps, and the model that
    // last answered here.
    let answered = model_runtime::app().answered_model();
    vault::check_ai_answer(
        &input,
        content.as_bytes(),
        answered
            .as_ref()
            .map(|model| (model.name.as_str(), model.sha256.as_str())),
    )?;
    let record_id = request.record_id;
    let saved = run_blocking(store.arc(), move |store| {
        store.save_ai_result(record_id, input, content.as_bytes(), now_ms())
    })
    .await?;
    picks.forget_ai_answer(request.kept_id);
    Ok(saved)
}

/// The AI helper's answers kept with a document, newest first (#72).
#[tauri::command]
async fn vault_ai_results(
    store: State<'_, StoreHandle>,
    request: RecordIdRequest,
) -> CommandResult<Vec<vault::AiResultInfo>> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.ai_results(request.record_id)
    })
    .await
}

/// One kept answer's text (#72).
#[tauri::command]
async fn vault_ai_result_read(
    store: State<'_, StoreHandle>,
    request: AiResultRequest,
) -> CommandResult<String> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        let bytes = store.read_ai_result(request.record_id, request.result_id)?;
        String::from_utf8(bytes).map_err(|_| vault::VaultError::Corrupt)
    })
    .await
}

/// Puts a hidden document back (#71).
#[tauri::command]
async fn vault_unhide_record(
    store: State<'_, StoreHandle>,
    request: RecordIdRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.unhide_record(request.record_id)
    })
    .await
}

/// Hides a whole person (#360): one flag, one history entry, nothing deleted. Whatever the
/// AI helper holds for their documents is forgotten, as for one hidden document.
#[tauri::command]
async fn vault_hide_profile(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: ProfileIdRequest,
) -> CommandResult<()> {
    let store = store.pin();
    let picks = Arc::clone(picks.inner());
    run_blocking(store.arc(), move |store| {
        // Forgotten only once the person is hidden: a refused hide changes nothing.
        let ids = store.profile_record_ids(request.profile_id);
        store.hide_profile(request.profile_id, now_ms())?;
        for record_id in ids {
            picks.forget_texts_for(record_id);
        }
        Ok(())
    })
    .await
}

/// Brings a hidden person back (#360), and says which documents arrived for them while they
/// were hidden and wait in Shared with me, so the screen can offer to move them back.
#[tauri::command]
async fn vault_restore_profile(
    store: State<'_, StoreHandle>,
    request: ProfileIdRequest,
) -> CommandResult<Vec<vault::ArrivedWhileHidden>> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.restore_profile(request.profile_id)
    })
    .await
}

/// Hides a whole folder as one thing (#574): one flag, one history entry, nothing deleted. The
/// folder and its descendants leave the library. A document that loses its last visible placement
/// leaves with them, and the AI helper forgets its pending work.
#[tauri::command]
async fn vault_hide_folder(
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    request: FolderIdRequest,
) -> CommandResult<()> {
    let store = store.pin();
    let picks = Arc::clone(picks.inner());
    run_blocking(store.arc(), move |store| {
        // Forgotten only once the folder is hidden: a refused hide changes nothing.
        let ids = store.hide_folder(request.folder_id, now_ms())?;
        for record_id in ids {
            picks.forget_texts_for(record_id);
        }
        Ok(())
    })
    .await
}

/// Brings a hidden folder back (#574): exactly what was visible before is visible again.
#[tauri::command]
async fn vault_restore_folder(
    store: State<'_, StoreHandle>,
    request: FolderIdRequest,
) -> CommandResult<()> {
    let store = store.pin();
    run_blocking(store.arc(), move |store| {
        store.restore_folder(request.folder_id)
    })
    .await
}

/// What a vault set aside (#71) keeps, said wherever one is set aside.
#[cfg(test)]
const SET_ASIDE_KEPT: &str = "The vault set aside stays on this device, encrypted, with everything in it, and its passphrase or recovery key still opens it, but myCarlos cannot open it again for you yet.";

/// What starting again does (#71), who can still open the vault set aside,
/// and how to remove it on this platform: on a computer, by deleting its
/// folder, named here (the dialog is native, never the screen); on a phone,
/// where the folder is private to the app, only by clearing the app's data
/// or uninstalling it, which removes every vault.
#[cfg(test)]
fn set_aside_vault_warning(folder: &std::path::Path) -> String {
    set_aside_vault_warning_in(folder, UiLocale::En).unwrap()
}

#[cfg(test)]
fn set_aside_vault_warning_in(
    folder: &std::path::Path,
    locale: UiLocale,
) -> Result<String, ui_text::UiTextError> {
    let removal = if cfg!(any(target_os = "android", target_os = "ios")) {
        locale.text(MessageId::NativeSetAsideMobile)?
    } else {
        locale.render(
            MessageId::NativeSetAsideDesktop,
            &[("folder", &folder.display().to_string())],
        )?
    };
    locale.render(
        MessageId::NativeSetAsideWarning,
        &[
            ("kept", &locale.text(MessageId::NativeSetAsideKept)?),
            ("removal", &removal),
        ],
    )
}

/// The set-aside warning of an erase by username (#489): the vault named as typed, and on a
/// desktop the folder that holds every vault ([`StoreHandle::vaults_folder`]), never the vault's
/// own, so the dialog is the same whether the username is a vault's or not.
fn set_aside_named_warning_in(
    folder: &std::path::Path,
    name: &str,
    locale: UiLocale,
) -> Result<String, ui_text::UiTextError> {
    let removal = if cfg!(any(target_os = "android", target_os = "ios")) {
        locale.text(MessageId::NativeSetAsideMobile)?
    } else {
        locale.render(
            MessageId::NativeSetAsideDesktop,
            &[("folder", &folder.display().to_string())],
        )?
    };
    locale.render(
        MessageId::NativeSetAsideNamedWarning,
        &[
            ("name", name),
            ("kept", &locale.text(MessageId::NativeSetAsideKept)?),
            ("removal", &removal),
        ],
    )
}

/// When the last erase by username began (milliseconds, 0 when none has since the app started):
/// at most one every [`ADD_INTERVAL_MS`] (#489). After its dialog is confirmed, an erase by a
/// username no vault has says so, which tells whether a username exists; this limit makes that a
/// visible act at most once every five minutes. A declined dialog keeps the place for
/// [`DECLINE_COOLDOWN_MS`], as an add does, so the dialogs themselves are metered.
static LAST_NAMED_ERASE_MS: AtomicU64 = AtomicU64::new(0);

/// Sets a vault aside ("erase") from the unlock screen, after the typed phrase and a trusted
/// native confirmation. Returns false when the dialog was declined.
///
/// It acts on the vault whose username is given (#489), never on "the screen's vault": a username
/// is required, the default vault's included, and an empty one is refused before any dialog
/// (#722, [`reset_vault_name`]). The dialog names the vault as typed, and is the same for a
/// username no vault has, which is refused only after it (`not_found`). A vault other than the
/// default is then taken off the device's list, so its username is free again
/// (`VaultSlots::set_aside_named`); the default keeps its entry, and the screen sets up a new
/// vault in its place. At most one erase every five minutes ([`LAST_NAMED_ERASE_MS`]).
#[tauri::command]
async fn vault_reset(
    app: tauri::AppHandle,
    store: State<'_, StoreHandle>,
    picks: State<'_, Arc<PendingPicks>>,
    received: State<'_, Arc<ReceivedFiles>>,
    throttle: State<'_, Arc<AttemptThrottle>>,
    request: ResetRequest,
    locale: Option<UiLocale>,
) -> CommandResult<bool> {
    let store = store.pin();
    // The screen's own handle: `store` is the named vault's from the confirmation on.
    let vaults = store.clone();
    let locale = locale.unwrap_or_default();
    if !locale.reset_phrase_matches(&request.confirmation)? {
        return Err(PublicError::from(VaultError::Invalid));
    }
    // Refused here, before the meter and any dialog (#722): no username, nothing to set aside.
    let name = reset_vault_name(&request.name)?;
    let folder = store.vaults_folder().ok_or(VaultError::Storage)?;
    let title = locale.render(MessageId::NativeSetAsideNamedTitle, &[("name", name)])?;
    let warning = set_aside_named_warning_in(&folder, name, locale)?;
    let keep = locale.text(MessageId::NativeVaultKeep)?;
    let confirm = locale.text(MessageId::NativeSetAsideConfirm)?;
    let cancel = locale.text(MessageId::NativeCancel)?;
    // The place is taken before the username is looked up, so the lookup is metered too.
    let started = now_ms();
    let reserved = reserve_add(&LAST_NAMED_ERASE_MS, started).map_err(PublicError::wait)?;
    let target = match store.named(name) {
        Some((_, target)) => {
            let checked = run_blocking(target.arc(), VaultStore::reset_target).await;
            Some((target, checked))
        }
        None => None,
    };
    let dialog_app = app.clone();
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        confirmed_natively(&dialog_app, &title, warning, &keep, &confirm, &cancel)
    })
    .await;
    let confirmed = match confirmed {
        Ok(confirmed) => confirmed,
        Err(_) => {
            release_add(&LAST_NAMED_ERASE_MS, started, reserved);
            return Err(VaultError::Storage.into());
        }
    };
    if !confirmed {
        hold_add_after_decline(&LAST_NAMED_ERASE_MS, started, now_ms());
        return Ok(false);
    }
    // After the dialog, never before: the place stays taken (one such answer every five minutes).
    let Some((store, checked)) = target else {
        return Err(VaultError::NotFound.into());
    };
    let (expected, reset_id) = checked?;
    // Whether the vault to set aside is the one the screen is on: the files waiting to be filed
    // were offered to that one, not to another vault named from its lock screen. Asked of the
    // screen as it is now, after the dialog, not of the vault this command began on: the screen
    // may have moved to the named vault meanwhile. If it moves after this line, the move itself
    // clears the queue, so what is left of the window can only clear too much, never too little.
    let on_screen = Arc::ptr_eq(vaults.following().arc(), store.arc());
    // Capture the known Keychain entries before the operation, but only erase them after the
    // vault we confirmed was actually set aside.
    #[cfg(target_os = "ios")]
    let ids = store.iphone_destination_ids().unwrap_or_default();
    #[cfg(target_os = "ios")]
    let open_vault = store.open_vault_id();
    // A set-aside ends the session if one is open, so it stops what a lock stops (#683): the
    // screen only offers it while locked, and the native side does not rely on that. Before the
    // session goes, and again once it has, for what began meanwhile.
    cancel_native_pdf(&app);
    stop_work_for_lock(&picks);
    {
        let target = store.clone();
        let name = zeroize::Zeroizing::new(name.to_owned());
        tauri::async_runtime::spawn_blocking(move || target.set_aside_named(&name, expected))
            .await
            .unwrap_or(Err(VaultError::Storage))?;
    }
    stop_work_for_lock(&picks);
    // The files the operating system offered the app wait for the vault the screen is on (#683):
    // when that is the vault set aside, they go, and do not follow the owner into the vault opened
    // or set up next. Setting aside another vault, named from this one's lock screen, leaves them.
    // Then the screen starts on the default vault, as it does after a lock (#357); if that moves
    // it, the waiting files go as on any move.
    {
        let picks = Arc::clone(picks.inner());
        let received = Arc::clone(received.inner());
        let _ = tauri::async_runtime::spawn_blocking(move || {
            if on_screen {
                received.clear();
            }
            vaults.return_to_default(|| stop_work_for_switch(&picks, &received));
        })
        .await;
    }
    cancel_native_pdf(&app);
    #[cfg(target_os = "ios")]
    {
        let memory = ios_push_native::KeychainMemory(app.clone());
        let _ = tauri::async_runtime::spawn_blocking(move || {
            use ios_push_handles::HandleMemory as _;
            for id in ids {
                memory.forget(id);
            }
            if let Some(vault) = open_vault {
                memory.set_attention(vault, false);
            }
        })
        .await;
    }
    // Its notice keys go with it (#230); another vault's stay (#357).
    wipe_notice_keys_of_reset_vault(store.arc(), store.all(), reset_id).await;
    // The vault the counts were about is gone.
    forget_vault(throttle.inner(), &store).await;
    Ok(true)
}

/// The scheme and host the bundled pages are served from.
type Origin = (&'static str, &'static str);

/// Where this platform serves the bundled pages from. Windows and Android
/// cannot use the app's own scheme and use a host name instead.
///
/// The app has one window, so its setting is every webview's.
fn bundled_origin(config: &tauri::Config) -> Origin {
    let https = config
        .app
        .windows
        .first()
        .is_some_and(|window| window.use_https_scheme);
    origin_for(cfg!(windows) || cfg!(target_os = "android"), https)
}

fn origin_for(uses_host_name: bool, https: bool) -> Origin {
    match (uses_host_name, https) {
        (false, _) => ("tauri", "localhost"),
        (true, false) => ("http", "tauri.localhost"),
        (true, true) => ("https", "tauri.localhost"),
    }
}

/// Whether the app's window may load `url`: only the app's own bundled
/// pages, and in a development build the development server's.
///
/// The content security policy keeps page code from sending anything over
/// the network, but it does not govern where the window itself goes. Page
/// code that went to another site could take what it holds along in the
/// address, and that site could then imitate the unlock screen.
///
/// Only this platform's own origin counts as bundled. Another platform's
/// would be an address on the network here: `http://tauri.localhost` is
/// whatever listens on this machine's port 80.
fn navigation_allowed(url: &Url, bundled: Origin, dev_url: Option<&Url>) -> bool {
    let (scheme, host) = bundled;
    let is_bundled = url.scheme() == scheme
        && url.host_str() == Some(host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    is_bundled || dev_url.is_some_and(|dev| url.origin() == dev.origin())
}

/// `navigation_allowed` for this build: the development server counts only
/// in a development build, though every build's configuration names it.
fn may_navigate(config: &tauri::Config, url: &Url) -> bool {
    let dev_url = tauri::is_dev()
        .then_some(config.build.dev_url.as_ref())
        .flatten();
    navigation_allowed(url, bundled_origin(config), dev_url)
}

// Keep app code from running until Windows request interception is installed.
#[cfg(any(windows, test))]
#[derive(Default)]
struct NavigationStartup {
    armed: bool,
    pending: Option<Url>,
}

#[cfg(any(windows, test))]
impl NavigationStartup {
    fn permit(&mut self, url: &Url, allowed: bool) -> bool {
        if !allowed {
            return false;
        }
        if !self.armed {
            self.pending = Some(url.clone());
            return false;
        }
        true
    }

    fn arm(&mut self) -> Option<Url> {
        self.armed = true;
        self.pending.take()
    }
}

/// Applies the rule to every webview the app creates.
fn navigation_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|webview, url| may_navigate(webview.config(), url))
        .build()
}

// Fixed, payload-free notification: paths, names and even counts stay out of this channel.
#[cfg(windows)]
const RECEIVED_CHANGED_SCRIPT: &str =
    "window.dispatchEvent(new Event('mycarlos-received-changed'));";

#[cfg(windows)]
fn notify_received(app: &tauri::AppHandle) {
    let app = app.clone();
    // Wry can execute UI dispatch inline on the window thread. Post UI work
    // from an async worker instead; never wait for JavaScript or open files in that callback.
    let _notification = tauri::async_runtime::spawn(async move {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.eval(RECEIVED_CHANGED_SCRIPT);
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        // Missing/destroying windows leave the queue intact. Mount/focus/unlock also refresh.
    });
}

/// What a second launch on Windows says when it cannot hand what was opened to
/// the myCarlos already running (#133): fixed text, never a path or file name,
/// in the Windows display language when myCarlos has it, else English.
/// `language` is a Windows LANGID: the primary language in the low 10 bits and
/// the sublanguage above it, which tells Traditional from Simplified Chinese.
#[cfg(any(windows, test))]
fn handoff_failed_text(language: u16) -> (&'static str, &'static str) {
    let text = match (language & 0x3ff, language >> 10) {
        // LANG_FRENCH, LANG_SPANISH, LANG_POLISH, LANG_PORTUGUESE.
        (0x0c, _) => "myCarlos est déjà ouvert, mais il n’a pas pu être joint. Rien n’a été ajouté. Fermez myCarlos, puis réessayez.",
        (0x0a, _) => "myCarlos ya está abierto, pero no se pudo contactar con él. No se añadió nada. Cierre myCarlos y vuelva a intentarlo.",
        (0x15, _) => "myCarlos jest już uruchomiony, ale nie udało się z nim połączyć. Nic nie zostało dodane. Proszę zamknąć myCarlos i spróbować ponownie.",
        (0x16, _) => "O myCarlos já está aberto, mas não foi possível se comunicar com ele. Nada foi adicionado. Feche o myCarlos e tente novamente.",
        // LANG_CHINESE: Traditional for Taiwan, Hong Kong, Macau and zh-Hant;
        // Simplified for the rest (China, Singapore, zh-Hans).
        (0x04, 0x01 | 0x03 | 0x05 | 0x1f) => "myCarlos 已開啟，但無法與其連線。未新增任何內容。請關閉 myCarlos，然後重試。",
        (0x04, _) => "myCarlos 已打开，但无法与其连接。未添加任何内容。请关闭 myCarlos，然后重试。",
        _ => "myCarlos is already open, but it couldn't be reached. Nothing was added. Close myCarlos, then try again.",
    };
    ("myCarlos", text)
}

/// The Windows display language, as a LANGID.
#[cfg(windows)]
fn windows_display_language() -> u16 {
    unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() }
}

// Keep one generated context for every runtime. On macOS the macro also
// embeds the application Info.plist, whose process-wide symbol must be unique.
// Tests use this same production configuration and capability authority.
fn production_context<R: tauri::Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Queue before plugins or any webview exist. A callback during startup keeps its
    // files in this same Arc, after initial argv and before ordinary vault setup.
    let received = Arc::new(ReceivedFiles::default());
    #[cfg(any(windows, target_os = "linux"))]
    received.receive_command_line(std::env::args_os());
    let builder = tauri::Builder::default().manage(Arc::clone(&received));
    #[cfg(windows)]
    let builder = {
        let (title, text) = handoff_failed_text(windows_display_language());
        builder.plugin(
            tauri_plugin_single_instance::Builder::new()
                .callback(move |app, args, _cwd| {
                    // A start from the login entry (`--background`) that finds myCarlos already
                    // running changes nothing on screen (#206); any files it carries are still taken.
                    let shows = second_launch_shows_window(&args);
                    received.receive_command_line(args.into_iter().map(std::ffi::OsString::from));
                    if shows {
                        notify_received(app);
                        // From the tray: the window comes back as the tray's Open brings it, and a
                        // screen that did not take the lock while hidden is told first (#206).
                        desktop_background::desktop::show_main(app);
                    }
                })
                .handoff_failed_message(title, text)
                .build(),
        )
    };
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_android_pdf::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(tauri_plugin_ios_pdf::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_android_trust::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_android_scanner::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(tauri_plugin_ios_push::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(tauri_plugin_ios_audio_route::init());
    #[cfg(all(target_os = "android", feature = "android-push"))]
    let builder = builder.plugin(android_push::init());
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(navigation_guard())
        // The address a stored video plays from (#359): only a token made at this
        // unlock is answered, and nothing else is served.
        // Only the main window may ask, and the answer (a range of ciphertext
        // decrypted) is made off the UI thread.
        .register_asynchronous_uri_scheme_protocol(
            video_scheme::SCHEME,
            |context, request, responder| {
                let store = video_scheme::webview_allowed(context.webview_label())
                    .then(|| context.app_handle().try_state::<StoreHandle>())
                    .flatten()
                    .map(|store| Arc::clone(store.arc()));
                match store {
                    Some(store) => {
                        tauri::async_runtime::spawn_blocking(move || {
                            responder.respond(video_scheme::respond(&store, &request));
                        });
                    }
                    None => responder.respond(video_scheme::refused()),
                }
            },
        )
        .setup(|app| {
            #[cfg(target_os = "ios")]
            let _ = IPHONE_APP.set(app.handle().clone());
            // The window is made here, not by the configuration, so that it
            // can refuse to open others: nothing in the app opens a window,
            // and one opened by page code would load whatever it was given.
            // (Desktop only: a phone's webview opens no windows.) It also
            // carries the navigation rule itself, which the library asks
            // before it looks for plugins, and even if it cannot find the
            // webview to ask them about.
            let config = app.config().clone();
            let window = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("the main window is not configured")?;
            #[cfg(windows)]
            let startup = Arc::new(Mutex::new(NavigationStartup::default()));
            #[cfg(windows)]
            let navigation_startup = Arc::clone(&startup);
            let _webview = tauri::WebviewWindowBuilder::from_config(app.handle(), &window)?
                .on_navigation(move |url| {
                    let allowed = may_navigate(&config, url);
                    #[cfg(windows)]
                    return navigation_startup
                        .lock()
                        .expect("navigation startup mutex poisoned")
                        .permit(url, allowed);
                    #[cfg(not(windows))]
                    allowed
                })
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            #[cfg(windows)]
            {
                windows_navigation::install(&_webview, app.config().clone())?;
                // The initial navigation may happen during build or be queued.
                // Replay it only if the startup gate already refused it.
                let pending = startup
                    .lock()
                    .expect("navigation startup mutex poisoned")
                    .arm();
                if let Some(url) = pending {
                    _webview.navigate(url)?;
                }
            }
            // The camera dialog's request is answered here, not by a webview
            // prompt (camera_permission.rs).
            #[cfg(any(target_os = "linux", windows))]
            camera_permission::install(&_webview, app.config().clone())?;
            // `vault-home` holds the vault and only what the vault manages beside
            // it (lock file, pending reset, create stage, export journal). Back
            // up or restore the whole directory. Machine-local data, because the
            // Windows roaming profile would copy it between machines, where each
            // would lock its own copy of the lock file. Earlier evaluation builds
            // kept the vault at `<data>/vault-v1`; that is left untouched and
            // never read.
            // The device's vaults (#357): Main at `vault-home/vault-v1` as it has always been, plus
            // any the registry lists. A device with no `vaults.v1` has the Main vault alone and
            // nothing is written, so this is what it was. Each slot has its own notification ledger
            // beside it (Main's is still `vault-home/document-notifications-v1.json`).
            // iOS: the whole data folder stays out of iCloud and computer backups (#422, guideline
            // 5.1.3(ii)). Ben decided the exclusion is kept, so a failure refuses vault work.
            let data_dir = data_home::local_data_dir(&*app)?;
            if let Err(error) = backup_exclusion::configure(data_dir.clone()) {
                // Not fatal to start: creating, unlocking and recovering a vault refuse until it
                // can be set (and try again each time), so no health data is ever written first.
                #[cfg(debug_assertions)]
                eprintln!("could not exclude the data folder from backups: {error}");
                #[cfg(not(debug_assertions))]
                let _ = error;
            }
            let slots = Arc::new(vault_slots::VaultSlots::open(
                data_dir.clone(),
                app.config().identifier.clone(),
            ));
            // One worker for the app, ticking whichever vault the screen is on.
            #[cfg(desktop)]
            slots.start_document_collection()?;
            let store = StoreHandle::from_source(slots);
            // Wrong tries at a secret are counted for the DEVICE (#357), in `attempts.json` beside
            // the vault registry and not inside Main's `vault-home`, and read only when needed,
            // not here. The old file is copied over once and left where it was.
            throttle::migrate_counts(&data_dir);
            app.manage(Arc::new(AttemptThrottle::new(Some(throttle::counts_path(
                &data_dir,
            )))));
            // Notice keys (#230) live beside `vault-home` too, so no vault
            // backup holds them.
            notice_key::install(&data_dir);
            // The Android notices setting (#643): the phone's side of "tell me when a document is
            // waiting", given the same folder the periodic worker opens `notice-keys.v1` in.
            #[cfg(target_os = "android")]
            android_notices::connect(&data_dir);
            // A file shared while the vault is locked is sealed into the inbox beside it (#49),
            // once an unlock has made that inbox a key; until then it is held in memory as before.
            {
                let screen = store.clone();
                let open_app = app.handle().clone();
                app.state::<Arc<ReceivedFiles>>().set_sealer(Arc::new(
                    inbox_receipt::LockedSealer::new(
                        data_dir.clone(),
                        // Read together from one pinned handle: sealing happens only when the
                        // vault is known locked AND is the only vault the device holds (with
                        // several, whose share it is cannot be told; #357), and the inbox is that
                        // vault's own, named by its header.
                        Box::new(move || inbox_receipt::lock_screen_of(&screen)),
                        Box::new(move |source| open_sealing_source(&open_app, source)),
                    ),
                ));
            }
            // Finish the initial receipts while the vault is still locked, before a command
            // can unlock it or change which vault owns an incoming share.
            // Commands ask the handle for "the" vault.
            app.manage::<StoreHandle>(store);
            #[cfg(all(target_os = "android", feature = "android-push"))]
            android_push::listen(app.handle())?;
            // Models live in `models/` beside `vault-home`, never inside it,
            // so a backup of the vault folder never holds one. A half-copied
            // file from an earlier run is removed now.
            let models = Arc::new(local_model::Store::new(
                data_dir.join("models"),
                local_model::CATALOG,
            ));
            models.clean_leftovers();
            // The helper holds the model file: it is ended, under the store's lock, before the
            // file is replaced or removed (a new run is refused meanwhile).
            models.set_before_replace(Box::new(model_runtime::stop));
            // Windows: an existing folder gets the helper's read access too.
            #[cfg(windows)]
            if models.dir().exists() {
                let _ = models.prepare_dir();
            }
            // The AI runtime takes its model from this store, and reads free
            // memory the way this computer allows.
            model_runtime::init(
                Box::new(local_model::RuntimeSource(Arc::clone(&models))),
                Box::new(local_model::SystemMemory),
            );
            // Each checked card the helper makes is saved beside the models (#305), so the
            // settings know a model's confirmed context after a restart.
            {
                let saver = Arc::clone(&models);
                // Readable at once; written on a thread of its own, so a start does not wait for
                // the disk.
                model_runtime::app()
                    .runner()
                    .set_card_saver(Box::new(move |sha256, card| {
                        saver.remember_card(sha256, card);
                        let (saver, sha256, card) =
                            (Arc::clone(&saver), sha256.to_owned(), card.clone());
                        let _ = std::thread::Builder::new()
                            .name("model-card-save".into())
                            .spawn(move || saver.save_card(&sha256, &card));
                    }));
            }
            app.manage(models);
            app.manage(Arc::new(ModelAddActive::default()));
            app.manage(Arc::new(PendingPicks::default()));
            #[cfg(feature = "cloud-ai")]
            {
                let session = Arc::new(cloud_ai::commands::CloudSession::default());
                cloud_ai::install(Arc::clone(&session));
                app.manage(session);
            }
            // The startup receipt of files named on the command line, and a second launch's, belong
            // to `run` (#133): the received files are managed there, before any plugin.
            let vaults = app.state::<StoreHandle>().inner().clone();
            let picks = Arc::clone(app.state::<Arc<PendingPicks>>().inner());
            let idle_app = app.handle().clone();
            let received = Arc::clone(app.state::<Arc<ReceivedFiles>>().inner());
            std::thread::Builder::new()
                .name("vault-idle-lock".into())
                .spawn(move || loop {
                    std::thread::sleep(IDLE_CHECK_INTERVAL);
                    // Every vault the device has, at this tick, not the one at start-up; the screen
                    // is told when any of them locked.
                    if idle_step(&idle_app, &vaults.all(), &picks, Instant::now()) {
                        cancel_native_pdf(&idle_app);
                        // A lock returns the screen to the default vault (a no-op with one).
                        vaults.return_to_default(|| stop_work_for_switch(&picks, &received));
                    }
                })?;
            // The background mode (M2): the tray icon, the quiet start and the lock on close.
            #[cfg(desktop)]
            {
                let background = desktop_background::desktop::install(
                    app,
                    data_dir.join("vault-home").join("background-v1.json"),
                    close_lock(app.handle()),
                );
                // Tray notices (#230) need this switch: the poller and the notice keys read it.
                tray_notices::set_keep_running(background.status().keep_running);
                // The check that runs while locked in the tray: it waits until the tray, a locked
                // vault and a notice key are all there.
                let poll_vaults = app.state::<StoreHandle>().inner().clone();
                tray_poller::driver::start(
                    app.handle().clone(),
                    Arc::new(move || poll_vaults.arc().open_vault_id().is_none()),
                    Arc::clone(&background),
                );
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(desktop)]
            desktop_background::desktop::on_window_event(window, event);
            #[cfg(windows)]
            windows_minimize_event(window, event);
            #[cfg(not(desktop))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            runtime_info,
            audio_outputs,
            audio_play_clip,
            audio_stop_clip,
            backup_time_machine_status,
            backup_set_time_machine,
            background_status,
            background_set_keep_running,
            background_set_start_at_login,
            background_report_locale,
            tray_waiting_status,
            ai_model_catalog,
            ai_model_status,
            ai_models,
            ai_model_limits,
            ai_model_check,
            ai_model_use,
            ai_model_add_picked,
            ai_model_add_cancel,
            ai_model_add_active,
            ai_model_download,
            ai_model_remove,
            ai_summarize,
            ai_speed_check,
            ai_model_speed,
            ai_explain,
            ai_cancel,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_ai_enabled,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_ai_set_enabled,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_key_list,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_key_add,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_key_remove,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_key_test,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_send_prepare,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_send,
            #[cfg(feature = "cloud-ai")]
            cloud_ai::commands::cloud_send_cancel,
            #[cfg(debug_assertions)]
            kdf_benchmark,
            vault_status,
            vault_passphrase_rules,
            vault_create,
            vault_unlock,
            vault_unlock_named,
            vault_add_vault,
            vault_find_other_vaults,
            vault_name_found_vaults,
            vault_lock,
            vault_minimize_lock_state,
            #[cfg(windows)]
            vault_minimize_lock_ack,
            vault_touch,
            vault_set_auto_lock,
            vault_snapshot,
            vault_history,
            vault_portal_link,
            vault_portal_parse_link_qr,
            vault_scan_link_qr,
            vault_portal_connect,
            vault_check_documents,
            vault_portal_remove_link,
            vault_portal_stop_checking_link,
            vault_portal_remove_incomplete_links,
            vault_send_clinics,
            vault_sendable_pdfs,
            vault_send_to_clinic,
            vault_resume_send,
            vault_sent_messages,
            vault_forget_refused_deliveries,
            vault_notification_status,
            vault_set_notifications,
            vault_iphone_push_status,
            vault_iphone_push_set,
            android_notices_status,
            android_notices_set,
            #[cfg(debug_assertions)]
            android_notices_check_now,
            iphone_route_picker_probe,
            iphone_route_picker_show,
            vault_send_test_notice,
            vault_set_automatic_document_checks,
            vault_request_device_approval,
            vault_restart_device_approval,
            vault_refresh_device_approval,
            vault_submit_approval_code,
            vault_change_passphrase,
            vault_recovery_key_begin,
            vault_recovery_key_confirm,
            vault_recovery_kit_save,
            vault_recovery_key_label,
            vault_recovery_key_cancel,
            vault_recover,
            vault_backup_pick,
            vault_backup_size,
            vault_backup_reminder_snooze,
            vault_left_out_records,
            vault_backup_picked,
            vault_profile_export_prepare,
            vault_profile_export_pick,
            vault_profile_export_picked,
            vault_profile_import_pick,
            vault_profile_import_key_kind,
            vault_profile_import_inspect,
            vault_profile_import,
            vault_restore_pick,
            vault_restore_inspect,
            vault_restore,
            vault_create_profile,
            vault_update_profile_details,
            vault_shared_identity,
            vault_rename_profile,
            vault_create_folder,
            vault_update_folder,
            vault_rename_record,
            vault_assign_folders,
            vault_assign_folders_batch,
            vault_import_pick,
            vault_import_picked,
            vault_import_any_pick,
            vault_import_video_pick,
            vault_import_video_picked,
            vault_video_import_progress,
            vault_video_import_cancel,
            received_list,
            received_accept,
            received_discard,
            received_remove,
            vault_move_to_person,
            vault_view_page,
            vault_view_cancel,
            vault_read_android_pdf,
            vault_read_native_pdf,
            vault_page_boxes,
            vault_document_text,
            vault_document_text_cancel,
            vault_record_known_details,
            vault_export_text_pick,
            vault_export_text_picked,
            vault_export_text_copy,
            vault_export_pick,
            vault_export_picked,
            vault_save_photo,
            vault_is_photo,
            vault_view_photo,
            vault_video_start,
            vault_video_append,
            vault_video_pause,
            vault_video_resume,
            vault_video_stop,
            vault_video_space,
            vault_video_pending,
            vault_video_recover,
            vault_is_video,
            vault_video_open,
            vault_video_close,
            vault_is_locked_pdf,
            vault_unlock_pdf,
            vault_mark_seen,
            vault_mark_all_seen,
            vault_hide_record,
            vault_unhide_record,
            vault_hide_profile,
            vault_restore_profile,
            vault_hide_folder,
            vault_restore_folder,
            vault_ai_result_save,
            vault_ai_results,
            vault_ai_result_read,
            vault_hide_unavailable_records,
            vault_reset
        ])
        .build(production_context())
        .expect("error while building myCarlos")
        .run(|_app, _event| {
            if matches!(
                _event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                // Every store the device has made, not only the current one.
                for store in _app.state::<StoreHandle>().all() {
                    store.stop_document_collection();
                }
            }
            // macOS: a click on the Dock icon, or opening myCarlos again, while its window is
            // hidden in the tray brings it back as the tray's Open does, the screen told first
            // that the vault is locked (#206). macOS itself keeps one copy of an app running.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = &_event
            {
                desktop_background::desktop::show_main(_app);
            }
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
            if let tauri::RunEvent::Opened { urls } = _event {
                receive_opened(_app, &urls);
            }
        });
}

#[cfg(test)]
fn public_error_text(error: &PublicError) -> String {
    UiLocale::En.text_key(error.message_key).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    use proptest::prelude::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_name_is_a_video_by_its_extension_in_any_case() {
        for name in ["a.mp4", "A.MP4", "clip.M4V", "x.y.mov", "Scan 10:30.MoV"] {
            assert!(is_video_name(name), "{name}");
        }
        for name in [
            "a.pdf",
            "mp4",
            ".mp4x",
            "a.mp4.pdf",
            "movie",
            "a.jpeg",
            "",
            "a.",
        ] {
            // ".mp4x" and "mp4" are not videos; "a.mp4.pdf" ends in pdf
            assert!(!is_video_name(name), "{name}");
        }
    }

    #[test]
    fn a_pick_goes_to_documents_to_one_video_or_is_refused() {
        // No video: documents and pictures, as before.
        assert_eq!(
            route_pick(&names(&["a.pdf", "b.png", "c.jpg"])),
            Some(false)
        );
        assert_eq!(route_pick(&names(&[])), Some(false));
        // Exactly one file, and it is a video.
        assert_eq!(route_pick(&names(&["Clip.MP4"])), Some(true));
        // A video among others, or two videos, is one the video import does not take.
        assert_eq!(route_pick(&names(&["a.pdf", "b.mp4"])), None);
        assert_eq!(route_pick(&names(&["b.mov", "a.png"])), None);
        assert_eq!(route_pick(&names(&["a.mp4", "b.m4v"])), None);
    }

    #[test]
    fn a_pick_answer_names_its_kind_and_carries_no_path() {
        let pick_id = Uuid::nil();
        let documents = serde_json::to_value(AnyPick::Documents { pick_id }).unwrap();
        assert_eq!(
            documents,
            serde_json::json!({"kind": "documents", "pickId": pick_id})
        );
        let video = serde_json::to_value(AnyPick::Video { pick_id }).unwrap();
        assert_eq!(
            video,
            serde_json::json!({"kind": "video", "pickId": pick_id})
        );
        let refused = serde_json::to_value(AnyPick::VideoAlone).unwrap();
        assert_eq!(refused, serde_json::json!({"kind": "videoAlone"}));
    }

    #[test]
    fn a_failed_second_launch_handoff_says_so_in_the_windows_display_language() {
        let (title, english) = handoff_failed_text(0x09);
        assert_eq!(title, "myCarlos");
        assert!(english.starts_with("myCarlos is already open, but it couldn't be reached."));
        // A language myCarlos does not have (German) falls back to English.
        assert_eq!(handoff_failed_text(0x07), (title, english));
        for (language, start) in [
            (0x0c, "myCarlos est déjà ouvert"),
            (0x0a, "myCarlos ya está abierto"),
            (0x15, "myCarlos jest już uruchomiony"),
            (0x16, "O myCarlos já está aberto"),
            // Full LANGIDs: the sublanguage picks the Chinese script.
            (0x040c, "myCarlos est déjà ouvert"),
            (0x0804, "myCarlos 已打开"),
            (0x1004, "myCarlos 已打开"),
            (0x0004, "myCarlos 已打开"),
            (0x0404, "myCarlos 已開啟"),
            (0x0c04, "myCarlos 已開啟"),
            (0x1404, "myCarlos 已開啟"),
            (0x7c04, "myCarlos 已開啟"),
        ] {
            let (title, text) = handoff_failed_text(language);
            assert_eq!(title, "myCarlos");
            assert!(text.starts_with(start), "{language:#x}");
        }
        // Fixed text only: never a path or a file name.
        for language in [0x09, 0x0c, 0x0a, 0x15, 0x16, 0x0804, 0x0404] {
            let text = handoff_failed_text(language).1;
            assert!(!text.contains('\\') && !text.contains('/') && !text.contains(':'));
        }
    }

    #[test]
    fn does_not_return_a_page_for_a_cancelled_view_ticket() {
        let ticket = pdf_view::ViewTicket::new();
        pdf_view::cancel_views();
        let shown = pdf_view::Page {
            page_count: 1,
            width: 1,
            height: 1,
            png: vec![],
            text: "FAKE page text".into(),
            readable_text: "FAKE page text".into(),
        };
        assert!(matches!(
            ViewedPage::from_rendered(shown, &ticket),
            Err(VaultError::Cancelled)
        ));
    }
    const APP_SCHEME: Origin = ("tauri", "localhost");
    const HOST_NAME: Origin = ("http", "tauri.localhost");
    const SECURE_HOST_NAME: Origin = ("https", "tauri.localhost");

    #[test]
    fn the_window_may_only_load_the_apps_own_pages() {
        let url = |text: &str| Url::parse(text).unwrap();
        for (origin, pages) in [
            (
                APP_SCHEME,
                ["tauri://localhost", "tauri://localhost/index.html"],
            ),
            (
                HOST_NAME,
                ["http://tauri.localhost/", "http://tauri.localhost/a.js"],
            ),
            (
                SECURE_HOST_NAME,
                ["https://tauri.localhost/", "https://tauri.localhost/a.js"],
            ),
        ] {
            for page in pages {
                assert!(navigation_allowed(&url(page), origin, None), "{page}");
            }
        }
        for origin in [APP_SCHEME, HOST_NAME, SECURE_HOST_NAME] {
            for outside in [
                "https://example.com/?secret=1",
                "http://localhost:1420/",
                "http://localhost/",
                "https://tauri.localhost.example.com/",
                "https://tauri.localhost./",
                "https://tauri.localhost:8443/",
                "http://tauri.localhost:8080/",
                "http://someone@tauri.localhost/",
                "tauri://someone@localhost/",
                "https://user@example.com/tauri.localhost",
                "tauri://example.com/",
                "tauri://localhost.example.com/",
                "file:///etc/passwd",
                "data:text/html,<p>x</p>",
                "blob:https://tauri.localhost/0",
                "about:blank",
                "javascript:void(0)",
                "mailto:someone@example.com",
                "intent://example.com/#Intent;scheme=https;end",
            ] {
                assert!(
                    !navigation_allowed(&url(outside), origin, None),
                    "{outside} with {origin:?}"
                );
            }
        }
    }

    #[test]
    fn another_platforms_origin_is_an_outside_address_here() {
        let url = |text: &str| Url::parse(text).unwrap();
        for (origin, elsewhere) in [
            (
                APP_SCHEME,
                ["http://tauri.localhost/", "https://tauri.localhost/"],
            ),
            (HOST_NAME, ["tauri://localhost", "https://tauri.localhost/"]),
            (
                SECURE_HOST_NAME,
                ["tauri://localhost", "http://tauri.localhost/"],
            ),
        ] {
            for page in elsewhere {
                assert!(
                    !navigation_allowed(&url(page), origin, None),
                    "{page} with {origin:?}"
                );
            }
        }
    }

    #[test]
    fn this_platform_serves_its_pages_where_the_library_says() {
        let config: tauri::Config =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let expected = if cfg!(windows) || cfg!(target_os = "android") {
            HOST_NAME
        } else {
            APP_SCHEME
        };
        assert_eq!(bundled_origin(&config), expected);
        // The library's own rule, for each kind of platform.
        assert_eq!(origin_for(false, false), APP_SCHEME);
        assert_eq!(origin_for(false, true), APP_SCHEME);
        assert_eq!(origin_for(true, false), HOST_NAME);
        assert_eq!(origin_for(true, true), SECURE_HOST_NAME);
    }

    #[test]
    fn the_main_window_opens_maximized_and_keeps_its_size_to_come_back_to() {
        let config: tauri::Config =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let window = config.app.windows.first().unwrap();
        // Maximized, not fullscreen: the title bar, the close button and the taskbar stay.
        assert!(window.maximized, "the window starts maximized");
        assert!(!window.fullscreen, "and is not fullscreen");
        // Un-maximizing comes back to this size, which must stay a usable one.
        assert_eq!((window.width, window.height), (1100.0, 760.0));
        assert!(window.resizable && window.decorations);
        assert!(window.min_width.is_some_and(|width| width <= window.width));
        assert!(window
            .min_height
            .is_some_and(|height| height <= window.height));
    }

    /// Nothing sets, moves, centres or changes the main window after it is built, so showing it
    /// again from the tray (`unminimize`, `show`, `set_focus`) brings it back as the patient left
    /// it: maximized unless they restored it. A hide and a show keep the window's state.
    #[test]
    fn no_source_file_resizes_moves_or_changes_the_state_of_the_main_window() {
        fn sources(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        // Spelled in two parts so that this test does not find itself.
        let calls: Vec<String> = [
            ("set_", "fullscreen("),
            ("set_", "size("),
            ("set_", "position("),
            ("set_", "maximized("),
            ("set_", "min_size("),
            ("set_", "max_size("),
            (".", "center()"),
            (".", "maximize()"),
            (".", "unmaximize()"),
            (".", "fullscreen("),
        ]
        .iter()
        .map(|(head, tail)| format!("{head}{tail}"))
        .collect();
        let mut files = Vec::new();
        sources(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        assert!(files.len() > 40, "the scan found the source files");
        let mut found = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for call in &calls {
                if text.contains(call.as_str()) {
                    found.push(format!("{} has {call}", file.display()));
                }
            }
        }
        assert!(
            found.is_empty(),
            "these change the main window after it opens; the window is made maximized by \
             tauri.conf.json and must stay as the patient leaves it: {found:?}"
        );
    }

    #[test]
    fn a_development_build_may_also_load_its_development_server() {
        let url = |text: &str| Url::parse(text).unwrap();
        let dev = url("http://localhost:1420");
        assert!(navigation_allowed(
            &url("http://localhost:1420/src/main.tsx"),
            APP_SCHEME,
            Some(&dev)
        ));
        assert!(navigation_allowed(
            &url("tauri://localhost"),
            APP_SCHEME,
            Some(&dev)
        ));
        for outside in [
            "http://localhost:1421/",
            "https://localhost:1420/",
            "http://example.com:1420/",
        ] {
            assert!(
                !navigation_allowed(&url(outside), APP_SCHEME, Some(&dev)),
                "{outside}"
            );
        }
    }

    #[test]
    fn the_configuration_leaves_the_window_to_the_app() {
        // A window the configuration made would have no guard against
        // opening others.
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = config["app"]["windows"].as_array().unwrap();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0]["create"], false);
    }

    #[test]
    fn a_speed_test_report_says_the_platform_and_nothing_else_about_the_device() {
        let report = SpeedTestReport {
            measured: vault::KdfBenchmark {
                memory_kib: 65_536,
                iterations: 3,
                lanes: 4,
                samples_ms: vec![1, 2, 3, 4, 5],
                median_ms: 3,
                max_ms: 5,
                release: false,
                simulator: false,
            },
            platform: "android".to_owned(),
            architecture: "aarch64".to_owned(),
            app_version: "0.1.0".to_owned(),
        };
        let json = serde_json::to_value(&report).unwrap();
        let mut keys: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "appVersion",
                "architecture",
                "iterations",
                "lanes",
                "maxMs",
                "medianMs",
                "memoryKib",
                "platform",
                "release",
                "samplesMs",
                "simulator"
            ]
        );
    }

    #[test]
    fn runtime_info_contains_only_non_sensitive_build_data() {
        let info = current_runtime_info();
        assert_eq!(info.platform, std::env::consts::OS);
        assert_eq!(info.architecture, std::env::consts::ARCH);
        assert_eq!(info.app_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.message, "Hello from the Tauri Rust boundary");
        // Whether the speed test is in this build: only a build with debug assertions has it (#579).
        assert_eq!(info.speed_test, cfg!(debug_assertions));
        let json = serde_json::to_value(current_runtime_info()).unwrap();
        assert_eq!(json["speedTest"], serde_json::json!(cfg!(debug_assertions)));
    }

    /// #105 review: a native PDF reader (iPhone, Android) still being opened when the vault locks
    /// must stop. `vault_lock` cancels it before the lock and again after it; an add from an open
    /// vault locks that vault too (inside `add_vault_confirmed`), so it also cancels again once the
    /// add has run. The cancel does nothing on a computer, so this reads this file's code (not its
    /// tests or comments): in each command, a `cancel_native_pdf` call follows the awaited step
    /// that locks.
    #[test]
    fn every_command_that_locks_the_open_vault_cancels_the_native_reader_after_the_lock() {
        let source = include_str!("lib.rs");
        let production = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let code: String = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .map(|line| format!("{line}\n"))
            .collect();
        for (command, locking_step) in [
            ("vault_lock", "run_blocking(store.arc(), move |store| {"),
            (
                "vault_add_vault",
                "tauri::async_runtime::spawn_blocking(move || {",
            ),
            // A set-aside ends an open session too (#683).
            ("vault_reset", "target.set_aside_named(&name, expected)"),
        ] {
            let start = code
                .find(&format!("\nasync fn {command}("))
                .unwrap_or_else(|| panic!("{command} is defined"));
            let rest = &code[start + 1..];
            let body = &rest[..rest.find("\n}\n").expect("the end of the command")];
            let step = body
                .find(locking_step)
                .unwrap_or_else(|| panic!("{command}: the step that locks"));
            let after_step = &body[step..];
            let awaited = after_step
                .find(".await")
                .unwrap_or_else(|| panic!("{command}: the step is awaited"));
            assert!(
                after_step[awaited..].contains("cancel_native_pdf(&"),
                "{command} must cancel the native reader again once the lock has run"
            );
        }
    }

    /// The body of command `name` in this file's code, without its tests and comment lines.
    fn command_body(name: &str) -> String {
        let source = include_str!("lib.rs");
        let production = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let code: String = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .map(|line| format!("{line}\n"))
            .collect();
        let start = code
            .find(&format!("\nasync fn {name}("))
            .unwrap_or_else(|| panic!("{name} is defined"));
        let rest = &code[start + 1..];
        rest[..rest.find("\n}\n").expect("the end of the command")].to_owned()
    }

    /// #683: setting a vault aside ends its session if one is open, so it stops what a lock
    /// stops (the model helper with its text, a page being drawn, a text being read), before the
    /// session goes and again after. `stop_work_for_lock` is that one list.
    #[test]
    fn a_set_aside_stops_the_work_a_lock_stops_before_and_after_the_session_goes() {
        let body = command_body("vault_reset");
        let erase = body
            .find("target.set_aside_named(&name, expected)")
            .expect("the step that ends the session");
        assert!(body[..erase].contains("stop_work_for_lock(&picks);"));
        assert!(body[..erase].contains("cancel_native_pdf(&app);"));
        assert!(body[erase..].contains("stop_work_for_lock(&picks);"));
    }

    /// #683: the files shared to the app and waiting to be filed wait for the vault on screen. They
    /// are dropped when that vault is set aside, once it is gone and never before (a declined or
    /// failed set-aside keeps them), and not when another vault is. The screen goes back to the
    /// default vault as after a lock.
    #[test]
    fn a_set_aside_drops_the_files_waiting_to_be_filed_once_the_vault_is_gone() {
        let body = command_body("vault_reset");
        let erase = body
            .find("target.set_aside_named(&name, expected)")
            .expect("the step that ends the session");
        assert!(!body[..erase].contains("received.clear()"));
        assert!(!body[..erase].contains("return_to_default("));
        // Only when the vault set aside is the one the screen is on: the files waiting were offered
        // to that vault, and setting aside another one from its lock screen must not lose them.
        let dropped = body[erase..]
            .find("if on_screen {\n                received.clear();\n            }")
            .expect("the waiting files are dropped with the vault on screen only");
        assert_eq!(body.matches("received.clear()").count(), 1);
        let which = body
            .find("let on_screen = Arc::ptr_eq(vaults.following().arc(), store.arc());")
            .expect("which vault is on screen is read, of the screen as it is then");
        assert!(which < erase, "read before the vault goes");
        // After the dialog: the screen may have moved to the named vault while it was open.
        assert!(body.find("confirmed_natively(").expect("the dialog") < which);
        let moved = body[erase..]
            .find("vaults.return_to_default(|| stop_work_for_switch(&picks, &received));")
            .expect("the screen returns to the default vault");
        assert!(dropped < moved);
        // The handle that moves the screen is the screen's own, taken before `store` is the
        // named vault's.
        let own = body.find("let vaults = store.clone();").expect("vaults");
        assert!(own < body.find("let Some((store, checked)) = target").unwrap());
    }

    /// #679: a command that changes a setting of this device asks for an unlocked vault before
    /// anything else, though it touches nothing in the vault. The screens that offer these exist
    /// only while unlocked; the native side holds them to it (THREAT_MODEL.md IPC-01). A new
    /// command of this kind belongs in this list.
    #[test]
    fn every_device_setting_command_asks_for_an_unlocked_vault_first() {
        for command in [
            "ai_model_use",
            "ai_model_download",
            "ai_model_remove",
            "android_notices_set",
            "background_set_keep_running",
            "background_set_start_at_login",
            "vault_set_notifications",
            "vault_set_automatic_document_checks",
        ] {
            let body = command_body(command);
            let check = body
                .find("require_unlocked(store.")
                .unwrap_or_else(|| panic!("{command} asks for an unlocked vault"));
            assert!(
                body[check..].starts_with("require_unlocked(store.arc()).await?;")
                    || body[check..].starts_with("require_unlocked(store.pin().arc()).await?;"),
                "{command}: a refusal ends the command"
            );
            // Nothing is started, changed or reserved before it.
            for early in [
                "spawn_blocking",
                "ActivityHold",
                "background_state(",
                "active.run(",
            ] {
                assert!(
                    !body[..check].contains(early),
                    "{command}: {early} comes before the check"
                );
            }
        }
    }

    /// #579: the passphrase speed test is in development and evaluation builds (made with `--debug`)
    /// only. A release build must neither contain the command nor register it, and must tell the
    /// renderer so, so that the Security row is hidden. This reads this file's code (not its tests):
    /// the command and its entry in the handler list are behind `cfg(debug_assertions)`, nothing else
    /// names the command, and `runtime_info` reports `speedTest` from the same condition.
    #[test]
    fn the_passphrase_speed_test_is_not_in_a_release_build() {
        let source = include_str!("lib.rs");
        let production = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let code: Vec<&str> = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        // The command: the attributes just above its `async fn` include the cfg.
        let definition = code
            .iter()
            .position(|line| line.starts_with("async fn kdf_benchmark("))
            .expect("kdf_benchmark is defined");
        let attributes: Vec<&str> = code[..definition]
            .iter()
            .rev()
            .take_while(|line| line.trim_start().starts_with("#["))
            .copied()
            .collect();
        assert!(
            attributes
                .iter()
                .any(|line| line.trim() == "#[cfg(debug_assertions)]"),
            "kdf_benchmark must be #[cfg(debug_assertions)]: {attributes:?}"
        );
        // Its entry in the handler list.
        let list_start = code
            .iter()
            .position(|line| line.contains("tauri::generate_handler!["))
            .expect("the handler list");
        let entry = code[list_start..]
            .iter()
            .position(|line| line.trim() == "kdf_benchmark,")
            .expect("kdf_benchmark is registered")
            + list_start;
        assert_eq!(
            code[entry - 1].trim(),
            "#[cfg(debug_assertions)]",
            "the handler entry must be behind the same cfg"
        );
        // Nothing else names the command (a second registration, a helper that calls it).
        let mentions = code
            .iter()
            .filter(|line| line.contains("kdf_benchmark"))
            .count();
        assert_eq!(mentions, 2, "only the definition and its handler entry");
        // And the renderer is told from the same condition.
        assert!(
            production.contains("speed_test: cfg!(debug_assertions),"),
            "runtime_info reports speedTest from debug assertions"
        );
    }
    /// The Android "Check now" button is for test builds (#643). Like the speed test above: the command
    /// and its handler entry are behind `cfg(debug_assertions)`, nothing else names it, and the
    /// setting's `checkNow` flag comes from the same condition.
    #[test]
    fn the_android_check_now_is_not_in_a_release_build() {
        let source = include_str!("lib.rs");
        let production = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let code: Vec<&str> = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        let definition = code
            .iter()
            .position(|line| line.starts_with("async fn android_notices_check_now("))
            .expect("android_notices_check_now is defined");
        let attributes: Vec<&str> = code[..definition]
            .iter()
            .rev()
            .take_while(|line| line.trim_start().starts_with("#["))
            .copied()
            .collect();
        assert!(
            attributes
                .iter()
                .any(|line| line.trim() == "#[cfg(debug_assertions)]"),
            "android_notices_check_now must be #[cfg(debug_assertions)]: {attributes:?}"
        );
        let list_start = code
            .iter()
            .position(|line| line.contains("tauri::generate_handler!["))
            .expect("the handler list");
        let entry = code[list_start..]
            .iter()
            .position(|line| line.trim() == "android_notices_check_now,")
            .expect("android_notices_check_now is registered")
            + list_start;
        assert_eq!(
            code[entry - 1].trim(),
            "#[cfg(debug_assertions)]",
            "the handler entry must be behind the same cfg"
        );
        let mentions = code
            .iter()
            .filter(|line| line.contains("android_notices_check_now"))
            .count();
        assert_eq!(mentions, 2, "only the definition and its handler entry");
        assert!(
            include_str!("android_notices.rs").contains("check_now: cfg!(debug_assertions),"),
            "the setting reports checkNow from debug assertions"
        );
    }
    #[test]
    fn a_picked_file_that_is_gone_is_not_a_storage_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = vault::open_picked_read(&dir.path().join("moved.pdf")).unwrap_err();
        assert!(matches!(import_source_error(missing), VaultError::NotFound));
        let directory = vault::open_picked_read(dir.path()).unwrap_err();
        assert!(matches!(
            import_source_error(directory),
            VaultError::Invalid
        ));
        assert!(matches!(
            import_source_error(io::Error::other("device error")),
            VaultError::Storage
        ));
    }
    /// #7: a picked file is outside the vault, so a failure to open or read it (a OneDrive file
    /// that cannot be downloaded while offline) is said of that file, never of the vault's drive.
    /// The handover file is read through the same reader as a picked document (the follow-up to
    /// #747): its package error is the file's, not the vault's storage.
    #[test]
    fn a_handover_file_that_cannot_be_read_is_not_a_storage_error() {
        use std::io::{BufReader, Seek, SeekFrom};
        // Opens, and fails at the first read or seek: a cloud folder's file while offline.
        struct Offline;
        impl std::io::Read for Offline {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("the cloud operation was unsuccessful"))
            }
        }
        impl Seek for Offline {
            fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
                Err(io::Error::other("the cloud operation was unsuccessful"))
            }
        }
        let Err(refused) = vault::package_key_kind(BufReader::new(vault::PickedReader(Offline)))
        else {
            panic!("a file that cannot be read has no key kind");
        };
        assert!(matches!(
            VaultError::from(refused),
            VaultError::PickedFileNotRead
        ));
        // A seek that fails is the file's too: a handover file is read out of order.
        let sought = vault::PickedReader(Offline)
            .seek(SeekFrom::Start(0))
            .unwrap_err();
        assert!(matches!(
            VaultError::from(sought),
            VaultError::PickedFileNotRead
        ));
        // Without the picked-file reader the same failure is still called the vault's storage.
        let Err(plain) = vault::package_key_kind(BufReader::new(Offline)) else {
            panic!("a file that cannot be read has no key kind");
        };
        assert!(matches!(VaultError::from(plain), VaultError::Storage));
        // The two openers that read a handover file and a backup use that reader.
        let code = include_str!("lib.rs");
        let body = |name: &str| {
            let start = code.find(&format!("fn {name}(")).unwrap();
            let end = start + code[start..].find("\n}\n").unwrap();
            &code[start..end]
        };
        assert!(body("open_profile_import_source").contains("vault::PickedReader(file)"));
        assert!(!body("open_profile_import_source").contains(".map(std::io::BufReader::new)"));
        assert!(
            body("open_restore_source").contains("std::io::BufReader::new(vault::PickedReader(\n")
        );
    }

    #[test]
    fn a_picked_file_that_cannot_be_read_is_not_a_storage_error() {
        use std::io::Read as _;
        let dir = tempfile::tempdir().unwrap();
        let missing = vault::open_picked_read(&dir.path().join("moved.pdf")).unwrap_err();
        assert!(matches!(picked_source_error(missing), VaultError::NotFound));
        let directory = vault::open_picked_read(dir.path()).unwrap_err();
        assert!(matches!(
            picked_source_error(directory),
            VaultError::Invalid
        ));
        // The open itself failed for another reason.
        assert!(matches!(
            picked_source_error(io::Error::other("the cloud file provider is not running")),
            VaultError::PickedFileNotRead
        ));
        // The open worked and the first read failed, as for a cloud file while offline.
        struct Offline;
        impl std::io::Read for Offline {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("the cloud operation was unsuccessful"))
            }
        }
        let failed = vault::PickedReader(Offline)
            .read(&mut [0_u8; 8])
            .unwrap_err();
        assert!(matches!(
            VaultError::from(failed),
            VaultError::PickedFileNotRead
        ));
        let shown = PublicError::from(VaultError::PickedFileNotRead);
        assert_eq!(shown.code, "picked_file_not_read");
        assert_eq!(shown.message_key, "native.error.56");
        // The same failure without the picked-file reader is still the vault's.
        assert!(matches!(
            VaultError::from(io::Error::other("the cloud operation was unsuccessful")),
            VaultError::Storage
        ));
        // A read that was only interrupted is passed on for the caller to retry.
        struct Interrupted;
        impl std::io::Read for Interrupted {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::Interrupted.into())
            }
        }
        let again = vault::PickedReader(Interrupted)
            .read(&mut [0_u8; 8])
            .unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::Interrupted);
    }
    #[test]
    fn a_backup_that_could_not_read_the_vault_asks_nothing_to_be_checked() {
        let backup = PublicError::from(VaultError::Unreadable).of_backup(BackupDestination::Path);
        assert_eq!(backup.code, "unreadable");
        assert!(public_error_text(&backup).contains("no backup was saved"));
        assert!(!public_error_text(&backup).contains("typed"));
        let other = PublicError::from(VaultError::Corrupt).of_backup(BackupDestination::Path);
        assert_eq!(
            other.message_key,
            PublicError::from(VaultError::Corrupt).message_key
        );
    }

    #[test]
    fn a_backup_that_failed_says_to_keep_the_older_ones() {
        let failures: [fn() -> VaultError; 5] = [
            || VaultError::Unreadable,
            || VaultError::NoSpace,
            || VaultError::Storage,
            || VaultError::Cancelled,
            || VaultError::Corrupt,
        ];
        for failure in failures {
            for destination in [
                BackupDestination::Path,
                BackupDestination::ProviderUntouched,
                BackupDestination::ProviderEmptied,
            ] {
                let plain = PublicError::from(failure());
                let failed = PublicError::from(failure()).of_backup(destination);
                assert_eq!(failed.code, plain.code);
                if plain.code != "corrupt" {
                    assert!(public_error_text(&failed)
                        .to_lowercase()
                        .contains("no backup was saved"));
                    assert!(public_error_text(&failed).contains("Keep your older backups."));
                }
                // Whatever the failure, what may be left where it was saved
                // is said: a document not yet opened is whole or empty, and
                // only an empty one goes; one opened may be emptied.
                assert_eq!(
                    failed.note_key.is_some_and(|key| {
                        UiLocale::En
                            .text_key(key)
                            .unwrap()
                            .contains("Keep any backup that is not empty.")
                    }),
                    destination == BackupDestination::ProviderUntouched,
                    "{} {destination:?}",
                    plain.code
                );
                assert_eq!(
                    failed.note_key.is_some_and(|key| {
                        UiLocale::En
                            .text_key(key)
                            .unwrap()
                            .contains("Delete that one, not your other backups")
                    }),
                    destination == BackupDestination::ProviderEmptied,
                    "{} {destination:?}",
                    plain.code
                );
            }
        }
    }

    #[test]
    fn a_backup_counts_what_reaches_its_file_not_what_waits_in_a_buffer() {
        use std::io::Write as _;
        let bytes = Arc::new(AtomicU64::new(0));
        let mut file = Vec::new();
        {
            let mut writer = std::io::BufWriter::new(Counted {
                inner: &mut file,
                bytes: Arc::clone(&bytes),
            });
            writer.write_all(&[7; 10_000]).unwrap();
            writer.flush().unwrap();
        }
        assert_eq!(bytes.load(Ordering::Relaxed), 10_000);
        assert_eq!(file.len(), 10_000);
    }

    #[test]
    fn only_a_plain_date_names_a_backup() {
        assert!(is_plain_date("2026-09-30"));
        for text in [
            "2026-9-30",
            "2026/09/30",
            "2026-09-30 ",
            "../x/09-30",
            "２０２６-09-30",
            "",
        ] {
            assert!(!is_plain_date(text), "{text}");
        }
    }

    #[test]
    fn a_single_document_export_suggests_a_neutral_name_with_the_documents_own_extension() {
        let utc = 1_790_553_600_000; // 2026-09-28 UTC
                                     // The document's name never reaches the dialog, whoever it names.
        for (own, expected) in [
            ("FAKE Ana Lopez referral.pdf", "Document 2026-11-26.pdf"),
            ("Photo.jpg", "Document 2026-11-26.jpg"),
            ("Holiday.JPEG", "Document 2026-11-26.JPEG"),
            ("scan.final.png", "Document 2026-11-26.png"),
            (".jpg", "Document 2026-11-26.jpg"),
            ("no extension at all", "Document 2026-11-26"),
            ("ends with a dot.", "Document 2026-11-26"),
            ("odd.é", "Document 2026-11-26"),
            ("long.extensions9", "Document 2026-11-26"),
            ("slash.p/f", "Document 2026-11-26"),
            ("clip.MP4", "Document 2026-11-26.MP4"),
            ("Letter.Pdf", "Document 2026-11-26.Pdf"),
            // A dotted end that is part of a name is not a kind of file: nothing of it is kept.
            ("dots.p.d.f", "Document 2026-11-26"),
            ("Dr.Smith", "Document 2026-11-26"),
            ("J.Lopez", "Document 2026-11-26"),
            ("Lab results 14.30", "Document 2026-11-26"),
            ("Dr.Smith referral.pdf", "Document 2026-11-26.pdf"),
        ] {
            let name = export_suggested_name(own, Some("2026-11-26"), utc);
            assert_eq!(name, expected, "{own}");
            assert!(!name.to_lowercase().contains("ana"), "{own}");
            assert!(!name.contains("Smith") && !name.contains("Lopez"), "{own}");
        }
    }

    #[test]
    fn a_single_document_export_names_the_patients_own_day_or_else_the_utc_day() {
        let utc = 1_790_553_600_000; // 2026-09-28 UTC
        assert_eq!(
            export_suggested_name("a.pdf", Some("2026-09-27"), utc),
            "Document 2026-09-27.pdf"
        );
        // A date that does not read as a date is never put in a file name.
        for text in ["../2026-09-27", "2026-9-27", "2026-09-27\\x", ""] {
            assert_eq!(
                export_suggested_name("a.pdf", Some(text), utc),
                "Document 2026-09-28.pdf",
                "{text}"
            );
        }
        assert_eq!(
            export_suggested_name("a.pdf", None, utc),
            "Document 2026-09-28.pdf"
        );
    }

    #[test]
    fn an_export_request_without_a_date_still_reads() {
        let id = "00000000-0000-4000-8000-000000000001";
        let without: ExportRequest =
            serde_json::from_str(&format!(r#"{{"recordId":"{id}"}}"#)).unwrap();
        assert!(without.local_date.is_none());
        let with: ExportRequest = serde_json::from_str(&format!(
            r#"{{"recordId":"{id}","localDate":"2026-11-26"}}"#
        ))
        .unwrap();
        assert_eq!(with.local_date.as_deref(), Some("2026-11-26"));
    }

    #[test]
    fn a_clinic_portal_asking_to_wait_says_how_long_and_is_not_a_connection_failure() {
        use portal_link::LinkError;
        let waited = PublicError::from(VaultError::Portal(LinkError::RateLimited(Some(30))));
        assert_eq!(waited.code, "portal_rate_limited");
        assert_eq!(waited.retry_after_ms, Some(30_000));
        let value = serde_json::to_value(&waited).unwrap();
        assert_eq!(value["retryAfterMs"], 30_000);
        let unsaid = PublicError::from(VaultError::Portal(LinkError::RateLimited(None)));
        assert_eq!(unsaid.code, "portal_rate_limited");
        assert!(serde_json::to_value(&unsaid).unwrap()["retryAfterMs"].is_null());
        for other in [
            LinkError::Network,
            LinkError::InvalidResponse,
            LinkError::Busy,
        ] {
            let error = PublicError::from(VaultError::Portal(other));
            assert_ne!(error.code, "portal_rate_limited");
            assert_eq!(error.retry_after_ms, None);
        }
    }

    #[test]
    fn a_status_check_tells_a_reply_that_did_not_verify_apart_from_no_connection() {
        use portal_link::LinkError;
        let invalid = approval_check_issue(VaultError::Portal(LinkError::InvalidResponse));
        assert_eq!(invalid.code, "approval_reply_invalid");
        assert_eq!(invalid.message_key, "portal.approvalReplyInvalid");
        assert!(public_error_text(&invalid).contains("Contact your clinic"));
        let offline = approval_check_issue(VaultError::Portal(LinkError::Network));
        assert_eq!(offline.code, "portal_link_incomplete");
        let waiting = approval_check_issue(VaultError::Portal(LinkError::RateLimited(Some(9))));
        assert_eq!(
            (waiting.code, waiting.retry_after_ms),
            ("portal_rate_limited", Some(9_000))
        );
        assert_eq!(
            approval_check_issue(VaultError::Portal(LinkError::DeviceRemoved)).code,
            "portal_device_removed"
        );
        let maintenance =
            approval_check_issue(VaultError::Portal(LinkError::HttpRefused(503, Some(300))));
        assert_eq!(
            (maintenance.code, maintenance.retry_after_ms),
            ("portal_refused", Some(300_000))
        );
        // Every other clinic operation keeps its existing code.
        for kept in [
            LinkError::InvalidResponse,
            LinkError::DeviceRemoved,
            LinkError::HttpRefused(404, None),
        ] {
            assert_eq!(
                PublicError::from(VaultError::Portal(kept)).code,
                "portal_link_incomplete"
            );
        }
    }

    const PASSPHRASE_A: &str = "river-azimuth-cobalt-sparrow-934";
    const PASSPHRASE_B: &str = "lantern-orbit-willow-cascade-572";

    /// A device of two real vaults, Main (passphrase A) and "Second" (passphrase B), both locked,
    /// opened through the same handle the commands use.
    fn two_real_vaults(dir: &std::path::Path) -> StoreHandle {
        let mut registry =
            vault_registry::Registry::with_main(vault_registry::HashCost::TEST).unwrap();
        let second = registry.add_extra("Second").unwrap();
        registry.save(dir).unwrap();
        let slots = vault_slots::VaultSlots::open(dir.to_path_buf(), "FAKE.app".into());
        for (slot, passphrase) in [
            (vault_registry::SlotId::Main, PASSPHRASE_A),
            (second, PASSPHRASE_B),
        ] {
            let store = slots.store_of(slot).unwrap();
            store.create(passphrase, "FAKE Person", 1).unwrap();
            store.lock();
        }
        StoreHandle::from_source(Arc::new(slots))
    }

    /// One counted try at an unlock by name, as `vault_unlock_named` makes it.
    fn try_named(
        throttle: &Arc<AttemptThrottle>,
        vaults: &StoreHandle,
        name: &str,
        passphrase: &str,
    ) -> &'static str {
        let vaults = vaults.pin();
        let (name, passphrase) = (name.to_owned(), passphrase.to_owned());
        let (opened, vaults_for_command) = (vaults.clone(), vaults.clone());
        let result = tauri::async_runtime::block_on(tried(
            throttle,
            Attempt::Unlock,
            Holds::of(&opened),
            async move {
                vaults_for_command
                    .unlock_named(&name, &passphrase, || {})
                    .map(|_| ())
                    .map_err(PublicError::from)
            },
        ));
        // "ok" for a vault that opened, else the refusal's code (`PublicError` has no `Debug`).
        result.map_or_else(|error| error.code, |()| "ok")
    }

    /// The review's blocker (F1): guesses at one vault, and a right passphrase for the other vault
    /// in between. The count must stand, so the wait that guessing earns is not given back.
    #[test]
    fn a_right_passphrase_for_one_vault_does_not_give_back_the_guesses_made_at_another() {
        let temp = tempfile::tempdir().unwrap();
        let vaults = two_real_vaults(temp.path());
        let throttle = Arc::new(AttemptThrottle::new(None));
        // Four wrong tries (the first five are free) ...
        for _ in 0..throttle::FREE_TRIES - 1 {
            assert_eq!(
                try_named(
                    &throttle,
                    &vaults,
                    "Second",
                    "wrong-passphrase-for-nobody-1"
                ),
                "wrong_passphrase"
            );
        }
        // ... then the right passphrase of the vault named Second opens it. Before the fix this
        // cleared the count: here it does not, and it is not counted as a wrong try either.
        assert_eq!(try_named(&throttle, &vaults, "Second", PASSPHRASE_B), "ok");
        // Lock it again and make the fifth wrong try: the count stands at five, not at one.
        vaults.arc().lock();
        assert_eq!(
            try_named(
                &throttle,
                &vaults,
                "Second",
                "wrong-passphrase-for-nobody-2"
            ),
            "wrong_passphrase"
        );
        // The sixth is held off by the wait the five earned (with the count cleared by the right
        // one it would have been the second try, and let through).
        assert_eq!(
            try_named(&throttle, &vaults, "Second", PASSPHRASE_B),
            "too_many_attempts"
        );
        assert!(vaults.arc().open_vault_id().is_none());
    }

    /// The attack as the review states it: guesses at vault B, a right passphrase for vault A in
    /// between (A is Main, reached by the empty name). The count stands, in memory and on disk.
    #[test]
    fn a_right_passphrase_for_vault_a_does_not_give_back_the_guesses_at_vault_b_and_the_count_is_on_disk(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let vaults = two_real_vaults(temp.path());
        let counts_file = temp.path().join("attempts.json");
        let throttle = Arc::new(AttemptThrottle::new(Some(counts_file.clone())));
        for _ in 0..throttle::FREE_TRIES - 1 {
            assert_eq!(
                try_named(
                    &throttle,
                    &vaults,
                    "Second",
                    "wrong-passphrase-for-nobody-6"
                ),
                "wrong_passphrase"
            );
            // Vault A (the default, by the empty name) opens with its own passphrase, and is locked.
            assert_eq!(try_named(&throttle, &vaults, "", PASSPHRASE_A), "ok");
            vaults.arc().lock();
        }
        // The fifth guess at B is the last free one, and now both vaults wait.
        assert_eq!(
            try_named(
                &throttle,
                &vaults,
                "Second",
                "wrong-passphrase-for-nobody-7"
            ),
            "wrong_passphrase"
        );
        assert_eq!(
            try_named(&throttle, &vaults, "Second", PASSPHRASE_B),
            "too_many_attempts"
        );
        assert_eq!(
            try_named(&throttle, &vaults, "", PASSPHRASE_A),
            "too_many_attempts"
        );
        // A copy of the app started now reads the same wait from the file.
        let reloaded = AttemptThrottle::new(Some(counts_file));
        assert!(reloaded.wait(Attempt::Unlock, now_ms()).is_some());
    }

    /// A vault the registry does not list (an add whose name was not written, or a lost registry)
    /// is another vault: a right passphrase for the one listed vault must not clear the counts that
    /// guesses at it ran up.
    #[test]
    fn an_unlisted_vault_on_the_device_keeps_a_right_passphrase_from_clearing_the_counts() {
        let temp = tempfile::tempdir().unwrap();
        // One listed vault (Main, with no registry file) and an unlisted one beside it.
        let slots = vault_slots::VaultSlots::open(temp.path().to_path_buf(), "FAKE.app".into());
        let main = slots.store_of(vault_registry::SlotId::Main).unwrap();
        main.create(PASSPHRASE_A, "FAKE Person", 1).unwrap();
        main.lock();
        let orphan = VaultStore::new(vault_registry::slot_store_root(
            temp.path(),
            vault_registry::SlotId::new_extra(),
        ));
        orphan.create(PASSPHRASE_B, "FAKE Person", 1).unwrap();
        orphan.lock();
        let vaults = StoreHandle::from_source(Arc::new(slots));
        let throttle = Arc::new(AttemptThrottle::new(None));
        for _ in 0..throttle::FREE_TRIES - 1 {
            assert_eq!(
                try_named(&throttle, &vaults, "", "wrong-passphrase-for-nobody-8"),
                "wrong_passphrase"
            );
        }
        assert_eq!(try_named(&throttle, &vaults, "", PASSPHRASE_A), "ok");
        vaults.arc().lock();
        // Not cleared: this is the fifth wrong try, and the next one waits.
        assert_eq!(
            try_named(&throttle, &vaults, "", "wrong-passphrase-for-nobody-9"),
            "wrong_passphrase"
        );
        assert_eq!(
            try_named(&throttle, &vaults, "", PASSPHRASE_A),
            "too_many_attempts"
        );
    }

    /// And again and again: ten rounds of a guess and a right passphrase for the other vault never
    /// bring back the free tries.
    #[test]
    fn guessing_with_a_right_passphrase_in_between_never_gets_free_tries_back() {
        let temp = tempfile::tempdir().unwrap();
        let vaults = two_real_vaults(temp.path());
        let throttle = Arc::new(AttemptThrottle::new(None));
        let mut let_through = 0;
        for _ in 0..10 {
            // A wrong guess; once the wait runs it is refused without being tried.
            if try_named(
                &throttle,
                &vaults,
                "Second",
                "wrong-passphrase-for-nobody-3",
            ) == "wrong_passphrase"
            {
                let_through += 1;
            }
            // The right passphrase of Second, when it is let through: it opens, and is locked again.
            if try_named(&throttle, &vaults, "Second", PASSPHRASE_B) == "ok" {
                vaults.arc().lock();
            }
        }
        // Only the first five wrong tries are free; every later one is stopped by the wait.
        assert_eq!(let_through, throttle::FREE_TRIES as usize);
    }

    /// With one vault on the device a right passphrase still starts the count again (nothing else
    /// is there to guess at).
    #[test]
    fn a_right_passphrase_on_a_device_with_one_vault_still_clears_the_guesses() {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("vault-home")));
        store.create(PASSPHRASE_A, "FAKE Person", 1).unwrap();
        store.lock();
        let vaults = StoreHandle::single(Arc::clone(&store));
        let throttle = Arc::new(AttemptThrottle::new(None));
        let check = |passphrase: &'static str| -> &'static str {
            let (pinned, opened) = (vaults.pin(), Arc::clone(&store));
            let result = tauri::async_runtime::block_on(tried(
                &throttle,
                Attempt::Unlock,
                Holds::of(&pinned),
                async move { opened.unlock(passphrase).map_err(PublicError::from) },
            ));
            result.map_or_else(|error| error.code, |()| "ok")
        };
        for _ in 0..throttle::FREE_TRIES - 1 {
            assert_eq!(check("wrong-passphrase-for-nobody-4"), "wrong_passphrase");
        }
        assert_eq!(check(PASSPHRASE_A), "ok");
        store.lock();
        // Cleared: five more wrong tries are all let through.
        for _ in 0..throttle::FREE_TRIES {
            assert_eq!(check("wrong-passphrase-for-nobody-5"), "wrong_passphrase");
        }
    }

    #[test]
    fn a_vault_is_added_at_most_once_every_interval_and_a_failed_add_gives_its_place_back() {
        let last = AtomicU64::new(0);
        let start = 10_000_000;
        // The first add goes ahead, and takes the place.
        assert_eq!(reserve_add(&last, start), Ok(0));
        // A second one, at once or almost the whole interval later, is refused with the time left.
        assert_eq!(reserve_add(&last, start), Err(ADD_INTERVAL_MS));
        assert_eq!(reserve_add(&last, start + ADD_INTERVAL_MS - 1), Err(1));
        // A failed add gives the place back, so a mistyped form costs nothing.
        release_add(&last, start, 0);
        assert_eq!(reserve_add(&last, start + 1_000), Ok(0));
        // An add that went through (its place kept) is not given back by a later release that
        // belongs to another try.
        release_add(&last, start, 0);
        assert_eq!(last.load(Ordering::Acquire), start + 1_000);
        // The interval ends exactly at its length, and a clock set back is no wait without end.
        assert_eq!(
            reserve_add(&last, start + 1_000 + ADD_INTERVAL_MS),
            Ok(start + 1_000)
        );
        assert_eq!(
            reserve_add(&last, 5_000),
            Ok(start + 1_000 + ADD_INTERVAL_MS)
        );
    }

    #[test]
    fn a_declined_dialog_keeps_a_short_cooldown_so_the_dialogs_are_metered_too() {
        let last = AtomicU64::new(0);
        let start = 10_000_000;
        assert_eq!(reserve_add(&last, start), Ok(0));
        // The dialog stayed open twenty seconds and was declined: the next add waits a minute
        // from the decline (not five from the start, and not nothing), and shows no dialog.
        let declined = start + 20_000;
        hold_add_after_decline(&last, start, declined);
        assert_eq!(reserve_add(&last, declined), Err(DECLINE_COOLDOWN_MS));
        assert_eq!(
            reserve_add(&last, declined + DECLINE_COOLDOWN_MS - 1),
            Err(1)
        );
        // After the cooldown the add is asked again.
        assert!(reserve_add(&last, declined + DECLINE_COOLDOWN_MS).is_ok());
        // A decline that belongs to an older try does not touch a place another add has taken
        // since, and the cooldown never outlasts the full interval.
        let taken_by_another = last.load(Ordering::Acquire);
        hold_add_after_decline(&last, start, declined + 5_000);
        assert_eq!(last.load(Ordering::Acquire), taken_by_another);
        const _: () = assert!(DECLINE_COOLDOWN_MS < ADD_INTERVAL_MS);
        // Early in the clock's life the place is still taken (never recorded as "no add yet").
        let early = AtomicU64::new(0);
        assert_eq!(reserve_add(&early, 1_000), Ok(0));
        hold_add_after_decline(&early, 1_000, 2_000);
        assert_ne!(early.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_declined_dialog_holds_the_place_and_every_other_refusal_gives_it_back() {
        let source = include_str!("lib.rs");
        let body = source.split("async fn vault_add_vault(").nth(1).unwrap();
        let body = body.split("/// \"Find my other vaults\"").next().unwrap();
        let code: String = body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let decline = code.find("VaultError::Cancelled").unwrap();
        let hold = code
            .find("hold_add_after_decline(&LAST_ADD_MS, now, now_ms())")
            .unwrap();
        let release = code
            .find("release_add(&LAST_ADD_MS, now, reserved)")
            .unwrap();
        assert!(
            decline < hold && hold < release,
            "the decline holds, then the rest give back"
        );
    }

    #[test]
    fn a_taken_name_keeps_the_add_place_taken_like_a_decline() {
        // "That name is taken" is answered before the dialog, with every vault locked too: if it
        // gave the place back, a page on the lock screen could test names one after another
        // (#562 review). Its branch sits between the decline's hold and the give-back.
        let source = include_str!("lib.rs");
        let body = source.split("async fn vault_add_vault(").nth(1).unwrap();
        let body = body.split("/// \"Find my other vaults\"").next().unwrap();
        let code: String = body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let hold = code
            .find("hold_add_after_decline(&LAST_ADD_MS, now, now_ms())")
            .unwrap();
        let taken = code
            .find("matches!(error, VaultError::AlreadyExists)")
            .expect("a taken name has a branch of its own");
        let release = code
            .find("release_add(&LAST_ADD_MS, now, reserved)")
            .unwrap();
        assert!(
            hold < taken && taken < release,
            "the taken-name branch comes before the give-back"
        );
        let branch = &code[taken..release];
        assert!(
            !branch.contains("release_add("),
            "a taken name does not give the place back"
        );
    }

    #[test]
    fn a_restore_by_username_is_metered_before_the_username_is_looked_up() {
        // With a backup whose secret they know, a wrong-secret answer tells a person that no
        // vault has the username typed (#489 review): the place is taken before the lookup, and
        // given back only if the failure is independent of the username.
        let source = include_str!("lib.rs");
        let body = source
            .split("async fn vault_restore_inspect(")
            .nth(1)
            .unwrap();
        let body = body.split("\n}\n").next().unwrap();
        let code: String = body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let reserve = code
            .find("reserve_add(&LAST_NAMED_RESTORE_MS, started)")
            .expect("a restore by username takes the place");
        let lookup = code.find("restore_target(&store").unwrap();
        assert!(code.find("request.check_credential_format()").unwrap() < reserve);
        assert!(reserve < lookup, "the place is taken before the lookup");
        let credential_failure = code
            .find("VaultError::WrongPassphrase")
            .expect("wrong backup credentials refund after the store is selected");
        let unknown = code.find("if unknown {").unwrap();
        assert!(
            credential_failure < unknown,
            "the unknown-username answer does not count as a wrong backup credential"
        );
        let release = code
            .rfind("release_add(&LAST_NAMED_RESTORE_MS, started, before)")
            .expect("the place can be given back");
        assert!(
            code[..release].contains("refundable.load("),
            "the place is given back only for name-independent failures"
        );
        let noted = code
            .find("*INSPECTED_NAMED.lock()")
            .expect("an opened inspection is noted for the restore");
        assert!(noted < release, "noted on the opened branch");

        // The restore itself does not rely on the page asking for the inspection first: unless
        // this pick under this username was inspected (and metered) there, it takes the place.
        let body = source.split("async fn vault_restore(").nth(1).unwrap();
        let body = body.split("\n}\n").next().unwrap();
        let code: String = body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let inspected = code
            .find("INSPECTED_NAMED")
            .expect("the restore checks for a metered inspection");
        let reserve = code
            .find("reserve_add(&LAST_NAMED_RESTORE_MS, started)")
            .expect("an uninspected restore by username takes the place");
        let lookup = code.find("restore_target(&store").unwrap();
        assert!(code.find("request.check_credential_format()").unwrap() < reserve);
        assert!(
            inspected < reserve && reserve < lookup,
            "checked and metered before the lookup"
        );
        let release = code.find("release_add(&LAST_NAMED_RESTORE_MS").unwrap();
        let open = code.find("open_restore_source(").unwrap();
        assert!(lookup < release && release < open);
        assert_eq!(
            code.matches("release_add(&LAST_NAMED_RESTORE_MS").count(),
            1
        );
    }

    #[test]
    fn a_named_inspection_grants_one_commit_for_the_same_pick_name_and_reservation() {
        let pick = Uuid::new_v4();
        let started = 100;
        let entry = || {
            Some(InspectedNamed {
                pick,
                name: zeroize::Zeroizing::new("personal".to_owned()),
                started,
            })
        };
        let mut inspected = entry();
        assert!(!claim_named_inspection(
            &mut inspected,
            Uuid::new_v4(),
            "personal",
            started,
            started + 1
        ));
        assert!(!claim_named_inspection(
            &mut inspected,
            pick,
            "another",
            started,
            started + 1
        ));
        assert!(claim_named_inspection(
            &mut inspected,
            pick,
            "personal",
            started,
            started + 1
        ));
        assert!(!claim_named_inspection(
            &mut inspected,
            pick,
            "personal",
            started,
            started + 2
        ));
        assert!(!claim_named_inspection(
            &mut entry(),
            pick,
            "personal",
            started + 1,
            started + 1
        ));
        assert!(!claim_named_inspection(
            &mut entry(),
            pick,
            "personal",
            started,
            started + ADD_INTERVAL_MS
        ));
    }

    #[test]
    fn an_explicit_username_that_normalises_to_nothing_is_not_the_screen_vault() {
        assert!(!supplied_vault_name("").unwrap());
        for name in [" ", "\u{0085}", "\u{200b}", "\u{3000}\u{00ad}"] {
            assert!(matches!(
                supplied_vault_name(name),
                Err(VaultError::Invalid)
            ));
        }
        assert!(supplied_vault_name("  Ｍain  ").unwrap());
    }

    #[test]
    fn a_restore_names_one_secret_and_an_unknown_username_answers_as_a_wrong_one() {
        let request = |passphrase: Option<&str>, recovery_key: Option<&str>| RestoreRequest {
            pick_id: Uuid::new_v4(),
            passphrase: passphrase.map(str::to_owned),
            recovery_key: recovery_key.map(str::to_owned),
            replace: false,
            local_date: None,
            name: "FAKE Personal".to_owned(),
        };
        // Both secrets, or neither, is refused before anything is opened.
        for both_or_none in [request(None, None), request(Some("FAKE"), Some("FAKE"))] {
            assert!(matches!(
                both_or_none.credential(),
                Err(VaultError::Invalid)
            ));
            assert!(matches!(
                both_or_none.check_credential_format(),
                Err(VaultError::Invalid)
            ));
        }
        // A backup opened for a username no vault has answers as a wrong secret of the kind typed
        // (#489): the answer never tells which usernames this device holds.
        let by_passphrase = request(Some("FAKE river-azimuth"), None);
        assert!(by_passphrase.check_credential_format().is_ok());
        let credential = by_passphrase.credential().unwrap();
        assert!(matches!(credential, RestoreCredential::Passphrase(_)));
        assert!(matches!(
            wrong_backup_secret(&credential),
            VaultError::WrongPassphrase
        ));
        let by_key = request(None, Some("FAKE recovery key"));
        let credential = by_key.credential().unwrap();
        assert!(matches!(credential, RestoreCredential::RecoveryKey(_)));
        assert!(matches!(
            wrong_backup_secret(&credential),
            VaultError::WrongRecoveryKey
        ));
    }

    #[test]
    fn named_restore_preflight_reports_a_recovery_key_typo() {
        let request = RestoreRequest {
            pick_id: Uuid::new_v4(),
            passphrase: None,
            recovery_key: Some("FAKE recovery key with a typo".to_owned()),
            replace: false,
            local_date: None,
            name: "FAKE Personal".to_owned(),
        };
        assert!(matches!(
            request.check_credential_format(),
            Err(VaultError::RecoveryKeyTypo)
        ));
    }

    #[test]
    fn named_erase_refunds_the_meter_only_if_the_dialog_task_fails() {
        let source = include_str!("lib.rs");
        let body = source
            .split("async fn vault_reset(")
            .nth(1)
            .unwrap()
            .split("\n}\n")
            .next()
            .unwrap();
        let reserve = body.find("reserve_add(&LAST_NAMED_ERASE_MS").unwrap();
        let dialog = body.find("match confirmed {").unwrap();
        let failure = body[dialog..].find("Err(_) =>").unwrap() + dialog;
        let refund = body.find("release_add(&LAST_NAMED_ERASE_MS").unwrap();
        let decline = body.find("if !confirmed {").unwrap();
        let resolve = body.find("let Some((store, checked)) = target").unwrap();
        let erase = body.find("target.set_aside_named(").unwrap();
        assert!(reserve < dialog && failure < refund && refund < decline);
        assert!(decline < resolve && resolve < erase);
        assert_eq!(body.matches("release_add(&LAST_NAMED_ERASE_MS").count(), 1);
    }

    #[test]
    fn a_set_aside_needs_a_username_even_for_the_default_vault() {
        // No username: refused like an invalid one, so "the screen's vault" is not a target.
        for name in ["", " ", "\u{200b}", "\u{3000}\u{00ad}"] {
            assert!(
                matches!(reset_vault_name(name), Err(VaultError::Invalid)),
                "{name:?}"
            );
        }
        // The default vault's own username is one like any other.
        assert_eq!(reset_vault_name("  Main ").unwrap(), "Main");
        assert_eq!(reset_vault_name("FAKE Personal").unwrap(), "FAKE Personal");
    }

    #[test]
    fn a_set_aside_without_a_username_is_refused_before_the_meter_and_the_dialog() {
        let source = include_str!("lib.rs");
        let body = source
            .split("async fn vault_reset(")
            .nth(1)
            .unwrap()
            .split("\n}\n")
            .next()
            .unwrap();
        let refusal = body.find("reset_vault_name(&request.name)?").unwrap();
        let meter = body.find("reserve_add(&LAST_NAMED_ERASE_MS").unwrap();
        let dialog = body.find("confirmed_natively(").unwrap();
        assert!(refusal < meter && meter < dialog);
        // One way to set a vault aside, by its username: nothing acts on the screen's vault.
        assert!(body.contains("target.set_aside_named(&name, expected)"));
        for unnamed in [
            "VaultStore::reset)",
            ".set_aside_folder()",
            "NativeSetAsideTitle",
        ] {
            assert!(!body.contains(unnamed), "{unnamed}");
        }
    }

    #[test]
    fn the_default_vault_is_set_aside_by_its_own_username_and_a_new_one_starts_in_its_place() {
        let temp = tempfile::tempdir().unwrap();
        let slots = vault_slots::VaultSlots::open(temp.path().to_path_buf(), "FAKE.app".into());
        let store = StoreHandle::new(slots);
        store
            .arc()
            .create("quartz otter lantern cactus velvet 729!", "FAKE Person", 1)
            .unwrap();
        store.arc().lock();

        // Nothing is named by an empty username, so nothing is looked up or set aside.
        assert!(matches!(reset_vault_name(""), Err(VaultError::Invalid)));
        assert!(matches!(store.status().unwrap(), VaultStatus::Locked));

        let name = reset_vault_name("Main").unwrap();
        let (_, target) = store.named(name).unwrap();
        let (expected, _) = target.arc().reset_target().unwrap();
        target.set_aside_named(name, expected).unwrap();
        assert!(matches!(store.status().unwrap(), VaultStatus::Absent));
        store
            .arc()
            .create("velvet cactus lantern otter quartz 927!", "FAKE Next", 1)
            .unwrap();
        assert!(store.named("Main").is_some());
    }

    /// A device with one vault and nothing else on it (the case where a right secret clears).
    fn solo() -> Holds {
        let only = Arc::new(VaultStore::new(
            std::env::temp_dir().join("carlos-solo-holds-test-never-created"),
        ));
        Holds(StoreHandle::single(only))
    }

    #[test]
    fn a_secret_tried_too_soon_after_wrong_ones_waits_and_says_so() {
        let throttle = Arc::new(AttemptThrottle::new(None));
        let wrong = || async { Err::<(), _>(PublicError::from(VaultError::WrongPassphrase)) };
        for _ in 0..throttle::FREE_TRIES {
            assert!(tauri::async_runtime::block_on(tried(
                &throttle,
                Attempt::Unlock,
                solo(),
                wrong()
            ))
            .is_err());
        }
        // Refused before the command runs: nothing is tried.
        let ran = std::cell::Cell::new(false);
        let waited =
            tauri::async_runtime::block_on(tried(&throttle, Attempt::Unlock, solo(), async {
                ran.set(true);
                Ok(())
            }))
            .unwrap_err();
        assert!(!ran.get());
        assert_eq!(waited.code, "too_many_attempts");
        assert!(waited
            .retry_after_ms
            .is_some_and(|ms| ms > 0 && ms <= 5_000));
        let value = serde_json::to_value(&waited).unwrap();
        assert!(value["retryAfterMs"].is_u64());
        assert!(public_error_text(&waited).contains("To slow down anyone guessing"));
        // Another secret is not held up by this one's count.
        assert!(
            tauri::async_runtime::block_on(tried(&throttle, Attempt::Backup, solo(), async {
                Ok(())
            }))
            .is_ok()
        );
    }

    #[test]
    fn every_command_that_checks_a_secret_is_counted() {
        let source = include_str!("lib.rs");
        for (command, attempt, target) in [
            (
                "async fn vault_unlock(",
                "Attempt::Unlock",
                "Holds::of(&store)",
            ),
            (
                "async fn vault_change_passphrase(",
                "Attempt::Unlock",
                "Holds::of(&store)",
            ),
            (
                "async fn vault_recovery_key_begin(",
                "Attempt::Unlock",
                "Holds::of(&store)",
            ),
            (
                "async fn vault_recover(",
                "Attempt::RecoveryKey",
                "Holds::of(&store.with_store(",
            ),
            (
                "async fn vault_restore_inspect(",
                "Attempt::Backup",
                "Holds::of(&into)",
            ),
            (
                "async fn vault_restore(",
                "Attempt::Backup",
                "Holds::of(&store)",
            ),
            // A handover file's key or passphrase (#695).
            (
                "async fn vault_profile_import_inspect(",
                "Attempt::Handover",
                "Holds::of(&store)",
            ),
            (
                "async fn vault_profile_import(",
                "Attempt::Handover",
                "Holds::of(&store)",
            ),
        ] {
            let body = source.split(command).nth(1).unwrap();
            let body = &body[..body.find("\n}\n").unwrap()];
            assert!(
                body.contains("tried(") || body.contains("tried_with_holds("),
                "{command}"
            );
            assert!(body.contains(attempt), "{command}");
            // What a right secret clears depends on how many vaults the device holds (#562 review
            // F1), so each of these says which vaults there are.
            assert!(body.contains(target), "{command}");
        }
        // A new, erased or restored vault starts its counts again, and only
        // once it is: a create refused because a vault exists, or a restore
        // cancelled or failed, must not clear the counts of the one there.
        // The code is read without its comments, one line after another.
        for (command, clears) in [
            (
                "async fn vault_create(",
                concat!(
                    "if created.is_ok() { forget_vault(throttle.inner(), &store).await; ",
                    "refuse_unlock_closed_meanwhile(store.arc(), &relock, started).await?; }",
                ),
            ),
            (
                "async fn vault_reset(",
                concat!(
                    "wipe_notice_keys_of_reset_vault(store.arc(), store.all(), reset_id).await; ",
                    "forget_vault(throttle.inner(), &store).await; Ok(true)",
                ),
            ),
            (
                "async fn vault_restore(",
                ".map_err(PublicError::of_restore)?; forget_vault(throttle.inner(), &store).await; Ok(true)",
            ),
        ] {
            let body = source.split(command).nth(1).unwrap();
            let body = &body[..body.find("\n}\n").unwrap()];
            let code = body
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with("//"))
                .collect::<Vec<_>>()
                .join(" ");
            assert_eq!(code.matches("forget_vault(").count(), 1, "{command}");
            assert!(code.contains(clears), "{command}");
        }
        // What follows a right secret is outside the try, so that its failure
        // does not leave the count.
        // A recovery by username (#489) snapshots the vault it opened, as an unlock by name does.
        for (command, snapshot) in [
            (
                "async fn vault_unlock(",
                "run_blocking(store.arc(), VaultStore::snapshot)",
            ),
            (
                "async fn vault_recover(",
                "run_blocking(&opened, VaultStore::snapshot)",
            ),
        ] {
            let body = source.split(command).nth(1).unwrap();
            let body = &body[..body.find("\n}\n").unwrap()];
            let tried = body
                .split_once("tried(")
                .or_else(|| body.split_once("tried_with_holds("))
                .unwrap()
                .1
                .split(".await?;")
                .next()
                .unwrap();
            assert!(!tried.contains("snapshot"), "{command}");
            assert!(body.contains(snapshot), "{command}");
        }
    }

    /// An add of a vault, from the lock screen or from an open vault, goes through the same gates in
    /// the same order: the wait of the device counter, the one add per interval (the place is
    /// taken whether or not the screen is locked), and then the add on a NATIVE confirmation; the
    /// plain add (which needs an open vault and shows no dialog) is not called by the command.
    #[test]
    fn adding_a_vault_takes_the_rate_place_and_asks_the_dialog_whether_the_screen_is_locked_or_not()
    {
        let source = include_str!("lib.rs");
        let body = source.split("async fn vault_add_vault(").nth(1).unwrap();
        let body = &body[..body.find("\n}\n").unwrap()];
        let code = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ");
        let wait = code.find("throttle.wait(Attempt::Unlock, now)").unwrap();
        let place = code.find("reserve_add(&LAST_ADD_MS, now)").unwrap();
        let add = code.find(".add_vault_confirmed(").unwrap();
        let dialog = code.find("confirmed_natively(").unwrap();
        assert!(wait < place && place < add);
        // The dialog is the confirmation handed to the add, not something done after it.
        assert!(add < dialog);
        // No branch on whether the screen is locked decides whether the place or the dialog is used.
        assert!(
            !code.contains("open_vault_id"),
            "the command does not ask whether it is locked"
        );
        assert!(
            !code.contains(".add_vault("),
            "the plain add shows no dialog"
        );
        // A refused add that made no vault gives its place back; one that made a vault keeps it.
        assert!(code.contains("release_add(&LAST_ADD_MS, now, reserved)"));
        assert!(code.contains("store.vaults_made() == made_before"));
    }

    /// Every command that opens a vault the owner cannot yet see closes it again if the window was
    /// closed to the tray while it worked (#206): `started` is taken before any work and the refusal
    /// comes after it and before the screen is given the vault. (`vault_unlock_named` is the same
    /// gap and is listed in the PR that fixes it.)
    #[test]
    fn adding_a_vault_is_refused_when_the_window_was_closed_to_the_tray_meanwhile() {
        let source = include_str!("lib.rs");
        let body = source.split("async fn vault_add_vault(").nth(1).unwrap();
        let body = &body[..body.find("\n}\n").unwrap()];
        let code = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ");
        let started = code.find("desktop_background::opening_epoch()").unwrap();
        let work = code.find("spawn_blocking").unwrap();
        let refused = code
            .find(
                "refuse_moved_unlock_closed_meanwhile(&opened, &store, &relock, &back_received, started).await?",
            )
            .unwrap();
        let shown = code.find("after_open(&opened,").unwrap();
        assert!(started < work && work < refused && refused < shown);
    }

    #[test]
    fn the_counts_are_forgotten_only_when_no_other_vault_exists_on_the_device() {
        let temp = tempfile::tempdir().unwrap();
        let this = Arc::new(VaultStore::new(temp.path().join("this")));
        let other = Arc::new(VaultStore::new(temp.path().join("other")));
        let all = vec![Arc::clone(&this), Arc::clone(&other)];
        // Alone on the device (the other slot has no vault): its counts go.
        assert!(!other_vault_exists(&this, &all));
        assert!(!other_vault_exists(&this, std::slice::from_ref(&this)));
        // Another vault exists, locked or open: the counts are the device's and stay.
        other
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Person", 1)
            .unwrap();
        assert!(other_vault_exists(&this, &all));
        other.lock();
        assert!(other_vault_exists(&this, &all));
        // The vault asking is never counted as "another".
        assert!(!other_vault_exists(&other, std::slice::from_ref(&other)));
    }

    /// What an open of one vault keeps of the others (#357): the ids come from the open vault's own
    /// manifest and a locked vault's header, a slot with no vault holds none, and an id that cannot
    /// be read means "cannot tell" (the wipe is then skipped), never "no keys".
    #[test]
    fn the_other_vaults_ids_are_the_locked_ones_headers_and_an_unreadable_one_is_unknown() {
        let temp = tempfile::tempdir().unwrap();
        let this = Arc::new(VaultStore::new(temp.path().join("this")));
        let other = Arc::new(VaultStore::new(temp.path().join("other")));
        let empty = Arc::new(VaultStore::new(temp.path().join("empty")));
        let all = vec![Arc::clone(&this), Arc::clone(&other), Arc::clone(&empty)];
        this.create("river-azimuth-cobalt-sparrow-934", "FAKE Person", 1)
            .unwrap();
        other
            .create("harbor-quartz-meadow-lantern-512", "FAKE Other", 1)
            .unwrap();
        let other_id = other.open_vault_id().unwrap();
        assert_ne!(this.open_vault_id().unwrap(), other_id);
        assert_eq!(
            other.notice_key_vault(),
            vault::NoticeKeyVault::Id(other_id)
        );
        assert_eq!(empty.notice_key_vault(), vault::NoticeKeyVault::None);
        // The other vault open: its own id. Locked: its header's. A slot with no vault: none.
        assert_eq!(
            other_vault_ids(&this, &all),
            Some(std::collections::HashSet::from([other_id]))
        );
        other.lock();
        assert_eq!(
            other.notice_key_vault(),
            vault::NoticeKeyVault::Id(other_id)
        );
        assert_eq!(
            other_vault_ids(&this, &all),
            Some(std::collections::HashSet::from([other_id]))
        );
        // The one vault alone on the device has no other.
        assert_eq!(
            other_vault_ids(&this, std::slice::from_ref(&this)),
            Some(std::collections::HashSet::new())
        );
        // A vault whose header cannot be read is unknown, not absent: nothing may be guessed.
        // Every header file there is is made unreadable in place (a removal goes only through
        // remove_owned_file, #71, which a test in this module cannot reach).
        let mut damaged = 0;
        for name in ["header-0.json", "header-1.json", "header.json"] {
            let path = temp.path().join("other").join(name);
            if path.exists() {
                std::fs::write(path, b"{").unwrap();
                damaged += 1;
            }
        }
        // The case is only this one if a header was there to damage.
        assert!(damaged > 0, "the other vault has no header file to damage");
        assert_eq!(other.notice_key_vault(), vault::NoticeKeyVault::Unknown);
        assert_eq!(other_vault_ids(&this, &all), None);
    }

    #[test]
    fn a_try_refused_during_a_wait_adds_nothing_to_it() {
        let throttle = Arc::new(AttemptThrottle::new(None));
        let wrong = || async { Err::<(), _>(PublicError::from(VaultError::WrongPassphrase)) };
        for _ in 0..throttle::FREE_TRIES {
            let _ =
                tauri::async_runtime::block_on(tried(&throttle, Attempt::Unlock, solo(), wrong()));
        }
        let first = throttle.wait(Attempt::Unlock, now_ms()).unwrap();
        for _ in 0..10 {
            let _ =
                tauri::async_runtime::block_on(tried(&throttle, Attempt::Unlock, solo(), wrong()));
        }
        // Still the wait after five, not after fifteen.
        assert!(throttle.wait(Attempt::Unlock, now_ms()).unwrap() <= first);
    }

    #[test]
    fn busy_kdf_work_does_not_count_as_a_wrong_passphrase() {
        let throttle = Arc::new(AttemptThrottle::new(None));
        for _ in 0..throttle::FREE_TRIES + 3 {
            let result =
                tauri::async_runtime::block_on(tried(&throttle, Attempt::Unlock, solo(), async {
                    Err::<(), _>(PublicError::from(VaultError::Busy))
                }));
            assert_eq!(result.unwrap_err().code, "busy");
        }
        assert_eq!(throttle.wait(Attempt::Unlock, now_ms()), None);
    }

    #[test]
    fn only_a_wrong_secret_counts_toward_a_wait() {
        let throttle = Arc::new(AttemptThrottle::new(None));
        // A key whose check characters are wrong is a typo, not a guess.
        for _ in 0..throttle::FREE_TRIES + 3 {
            let _ = tauri::async_runtime::block_on(tried(
                &throttle,
                Attempt::RecoveryKey,
                solo(),
                async { Err::<(), _>(PublicError::from(VaultError::RecoveryKeyTypo)) },
            ));
        }
        assert_eq!(throttle.wait(Attempt::RecoveryKey, now_ms()), None);
        for _ in 0..throttle::FREE_TRIES {
            let _ = tauri::async_runtime::block_on(tried(
                &throttle,
                Attempt::RecoveryKey,
                solo(),
                async { Err::<(), _>(PublicError::from(VaultError::WrongRecoveryKey)) },
            ));
        }
        assert!(throttle.wait(Attempt::RecoveryKey, now_ms()).is_some());
    }

    #[test]
    fn public_errors_do_not_expose_internal_details() {
        let error = PublicError::from(VaultError::Storage);
        assert_eq!(error.code, "storage");
        assert!(!public_error_text(&error).contains('/'));

        let in_use = PublicError::from(VaultError::InUse);
        assert_eq!(in_use.code, "in_use");
        assert!(public_error_text(&in_use).contains("Lock or close"));
        assert!(!public_error_text(&in_use).contains('/'));

        let weak = PublicError::from(VaultError::WeakPassphrase);
        assert_eq!(weak.code, "weak_passphrase");
        assert!(public_error_text(&weak).contains("less predictable"));

        let partial = PublicError::partial_export();
        assert_eq!(partial.code, "partial_export");
        assert!(public_error_text(&partial).contains("partial readable copy"));
        assert!(public_error_text(&partial).contains("Delete"));
    }

    fn kept_explanation(text: &str) -> model_runtime::KeptAnswer {
        model_runtime::KeptAnswer::Explain {
            term: "HbA1c".to_owned(),
            context: "FAKE context".to_owned(),
            text: text.to_owned(),
            model: local_runner::ModelInfo {
                name: "FAKE model".to_owned(),
                sha256: "ab".repeat(32),
            },
            lang: "en".to_owned(),
            created_at: 1,
        }
    }

    #[test]
    fn every_kept_ai_answer_is_its_own_for_its_document_and_session_until_the_vault_keeps_it() {
        let picks = PendingPicks::default();
        let record = Uuid::new_v4();
        let first = picks.keep_ai_answer(picks.session(), record, kept_explanation("first"));
        // Asking again keeps the earlier answer too (D3): each is saved on its own.
        let again = picks.keep_ai_answer(picks.session(), record, kept_explanation("again"));
        assert_ne!(first, again);
        assert_eq!(
            picks.kept_ai_answer(first, record),
            Some(kept_explanation("first"))
        );
        assert_eq!(
            picks.kept_ai_answer(again, record),
            Some(kept_explanation("again"))
        );
        // Only for its own document, and only under an id it was given.
        assert_eq!(picks.kept_ai_answer(first, Uuid::new_v4()), None);
        assert_eq!(picks.kept_ai_answer(Uuid::new_v4(), record), None);
        // It stays until the vault has kept it (a failed save can be tried again).
        assert!(picks.kept_ai_answer(first, record).is_some());
        picks.forget_ai_answer(first);
        assert_eq!(picks.kept_ai_answer(first, record), None);
        assert!(picks.kept_ai_answer(again, record).is_some());
        // A lock ends them, and an answer from a request that began before the lock.
        let before = picks.session();
        picks.clear();
        assert_eq!(picks.kept_ai_answer(again, record), None);
        let late = picks.keep_ai_answer(before, record, kept_explanation("late"));
        assert_eq!(picks.kept_ai_answer(late, record), None);
        // Hiding the document ends its answers, and only its own.
        let hidden = picks.keep_ai_answer(picks.session(), record, kept_explanation("hidden"));
        let other_record = Uuid::new_v4();
        let other = picks.keep_ai_answer(picks.session(), other_record, kept_explanation("other"));
        picks.forget_texts_for(record);
        assert_eq!(picks.kept_ai_answer(hidden, record), None);
        assert!(picks.kept_ai_answer(other, other_record).is_some());
    }

    #[test]
    fn at_most_a_bounded_number_of_answers_wait_for_their_save_the_oldest_going_first() {
        let picks = PendingPicks::default();
        let record = Uuid::new_v4();
        let oldest = picks.keep_ai_answer(picks.session(), record, kept_explanation("0"));
        let ids: Vec<Uuid> = (1..MAX_KEPT_ANSWERS)
            .map(|n| {
                picks.keep_ai_answer(picks.session(), record, kept_explanation(&n.to_string()))
            })
            .collect();
        assert!(picks.kept_ai_answer(oldest, record).is_some());
        let newest = picks.keep_ai_answer(picks.session(), record, kept_explanation("last"));
        assert_eq!(picks.kept_ai_answer(oldest, record), None);
        assert!(picks.kept_ai_answer(newest, record).is_some());
        assert!(ids
            .iter()
            .all(|id| picks.kept_ai_answer(*id, record).is_some()));
    }

    #[test]
    fn the_save_names_its_answer_by_id_and_never_carries_its_words() {
        let nil = Uuid::nil().to_string();
        let summary: SaveAiResultRequest = serde_json::from_value(serde_json::json!({
            "recordId": nil, "keptId": nil,
            "sources": [{"page": 0, "start": 1, "end": 2}, null]
        }))
        .unwrap();
        assert_eq!(
            (summary.record_id, summary.kept_id),
            (Uuid::nil(), Uuid::nil())
        );
        assert_eq!(
            summary.sources,
            Some(vec![
                Some(model_runtime::SourceSpan {
                    page: 0,
                    start: 1,
                    end: 2
                }),
                None
            ])
        );
        // The answer's bytes, its tool or language, or anything else, are refused.
        for extra in [
            serde_json::json!({"content": "{}"}),
            serde_json::json!({"result": {}}),
            serde_json::json!({"tool": "summary"}),
            serde_json::json!({"lang": "fr"}),
            serde_json::json!({"modelName": "FAKE"}),
        ] {
            let mut request = serde_json::json!({"recordId": nil, "keptId": nil});
            request
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            assert!(serde_json::from_value::<SaveAiResultRequest>(request).is_err());
        }
    }

    #[test]
    fn an_answer_reaches_the_reader_with_its_kept_id_only_when_it_was_kept() {
        let explained = |kept_id| {
            serde_json::to_value(AiAnswer {
                answer: model_runtime::ExplainResult {
                    text: "FAKE text".to_owned(),
                    model: local_runner::ModelInfo {
                        name: "FAKE model".to_owned(),
                        sha256: "ab".repeat(32),
                    },
                },
                kept_id,
            })
            .unwrap()
        };
        assert_eq!(explained(None).get("keptId"), None);
        assert_eq!(explained(None)["text"], "FAKE text");
        assert_eq!(
            explained(Some(Uuid::nil()))["keptId"],
            Uuid::nil().to_string()
        );
    }

    #[test]
    fn the_pages_digest_tells_any_change_to_the_pages() {
        let digest = |pages: &[(u32, &str)]| pages_digest(pages.iter().copied());
        let read = [(0, "FAKE page one"), (2, "FAKE page three")];
        assert_eq!(digest(&read), digest(&read));
        for changed in [
            &[(0, "FAKE page one"), (1, "FAKE page three")][..],
            &[(0, "FAKE page one"), (2, "FAKE page three ")][..],
            &[(0, "FAKE page one")][..],
            &[(0, "FAKE page oneFAKE page three")][..],
            &[(2, "FAKE page three"), (0, "FAKE page one")][..],
        ] {
            assert_ne!(digest(&read), digest(changed));
        }
    }

    #[test]
    fn a_summary_is_partial_when_pages_were_left_out_cut_or_not_all_read() {
        let ticket = |truncated: bool, last_index: Option<u32>| TextTicket {
            record_id: Uuid::nil(),
            cut_after_page: None,
            truncated,
            pages_missing: false,
            last_index,
            page_count: 4,
            pages_digest: [0; 32],
        };
        assert!(!ticket(false, Some(3)).partial(3, false));
        assert!(ticket(false, Some(3)).partial(2, false));
        assert!(ticket(false, Some(3)).partial(3, true));
        assert!(ticket(true, Some(3)).partial(3, false));
        assert!(!ticket(false, None).partial(0, false));
    }

    #[test]
    fn a_refusal_for_memory_carries_what_was_needed_and_what_was_free() {
        use model_runtime::{AiError, MemoryShortfall};
        let refusal = ai_error(AiError::Memory(Some(MemoryShortfall {
            needed_bytes: 3_641_000_000,
            available_bytes: Some(1_950_000_000),
        })));
        assert_eq!(refusal.code, "aiMemory");
        let sent = serde_json::to_value(&refusal).unwrap();
        assert_eq!(sent["code"], "aiMemory");
        assert_eq!(sent["messageKey"], "ai.error.memory");
        assert_eq!(sent["memory"]["neededBytes"], 3_641_000_000u64);
        assert_eq!(sent["memory"]["availableBytes"], 1_950_000_000u64);
        // A computer that could not say what is free sends only the need.
        let unknown = serde_json::to_value(ai_error(AiError::Memory(Some(MemoryShortfall {
            needed_bytes: 3_000_000_000,
            available_bytes: None,
        }))))
        .unwrap();
        assert_eq!(unknown["memory"]["neededBytes"], 3_000_000_000u64);
        assert!(unknown["memory"].get("availableBytes").is_none());
        // Every other refusal, and a memory refusal with no numbers, sends none.
        for error in [AiError::Memory(None), AiError::Busy, AiError::Failed] {
            assert!(serde_json::to_value(ai_error(error))
                .unwrap()
                .get("memory")
                .is_none());
        }
    }

    #[test]
    fn ai_errors_carry_their_code_and_words_the_catalogue_has() {
        use model_runtime::AiError;
        for (error, code, words) in [
            (
                AiError::NotInstalled,
                "aiNotInstalled",
                "isn't on this device",
            ),
            (AiError::Damaged, "aiDamaged", "isn't on this device"),
            (AiError::Memory(None), "aiMemory", "enough free memory"),
            (AiError::Busy, "aiBusy", "being added or removed"),
            (AiError::Storage, "aiStorage", "could not be read"),
            (
                AiError::SummaryTooLarge,
                "aiSummaryTooLarge",
                "complete summary is too large",
            ),
            (AiError::Cancelled, "aiCancelled", "could not finish"),
            (AiError::Failed, "aiFailed", "could not finish"),
        ] {
            let value = serde_json::to_value(ai_error(error)).unwrap();
            assert_eq!(value["code"], code);
            assert!(
                value["message"].as_str().unwrap().contains(words),
                "{value}"
            );
        }
    }

    #[test]
    fn a_damaged_document_is_named_by_id_only() {
        let id = Uuid::new_v4();
        let value =
            serde_json::to_value(PublicError::from(VaultError::DamagedDocument(id))).unwrap();
        assert_eq!(value["code"], "damaged_document");
        assert_eq!(value["recordId"], id.to_string());
        // Every other error leaves the field out.
        let value = serde_json::to_value(PublicError::from(VaultError::Corrupt)).unwrap();
        assert!(value.get("recordId").is_none());
    }

    #[test]
    fn a_vault_or_backup_from_a_newer_build_is_not_called_damaged() {
        let vault = PublicError::from(VaultError::NewerFormat);
        assert_eq!(vault.code, "vault_newer_format");
        assert_eq!(vault.message_key, "error.newerFormat.vault");
        assert_eq!(
            public_error_text(&vault),
            "This vault was saved by a newer version of myCarlos. Update myCarlos to open it. Nothing was changed."
        );
        // Opening a backup words it the same, said of the backup.
        let backup = PublicError::from(VaultError::BackupNewerFormat).of_restore();
        assert_eq!(backup.code, "backup_newer_format");
        assert_eq!(backup.message_key, "error.newerFormat.backup");
        assert_eq!(
            public_error_text(&backup),
            "This backup was saved by a newer version of myCarlos. Update myCarlos to restore it. Nothing on this device was changed."
        );
        for message in [public_error_text(&vault), public_error_text(&backup)] {
            assert!(!message.contains("damaged") && !message.contains("not a complete"));
        }
    }

    #[test]
    fn a_backup_that_does_not_open_is_not_said_to_be_the_vault() {
        // A backup opens with what its vault had when it was saved, not with
        // a key or passphrase set since.
        let key = PublicError::from(VaultError::WrongRecoveryKey).of_restore();
        assert_eq!(key.code, "wrong_recovery_key");
        assert!(public_error_text(&key).contains("does not open this backup"));
        assert!(public_error_text(&key).contains("when it was saved"));
        assert!(!public_error_text(&key).contains("newest"));
        let passphrase = PublicError::from(VaultError::WrongPassphrase).of_restore();
        assert_eq!(passphrase.code, "wrong_passphrase");
        assert!(public_error_text(&passphrase).contains("does not open this backup"));
        // Anything else is said as it is everywhere.
        let other = PublicError::from(VaultError::BackupUnreadable).of_restore();
        assert_eq!(
            other.message_key,
            PublicError::from(VaultError::BackupUnreadable).message_key
        );
    }

    #[test]
    fn native_collection_limits_are_available_before_expensive_work() {
        assert!(vault::validate_import_count(vault::MAX_IMPORT_FILES).is_ok());
        assert!(matches!(
            vault::validate_import_count(vault::MAX_IMPORT_FILES + 1),
            Err(VaultError::ImportBatchLimit)
        ));
        assert!(vault::validate_folder_assignment_count(vault::MAX_FOLDER_ASSIGNMENTS).is_ok());
        assert!(matches!(
            vault::validate_folder_assignment_count(vault::MAX_FOLDER_ASSIGNMENTS + 1),
            Err(VaultError::Invalid)
        ));
    }

    #[cfg(all(unix, desktop))]
    #[test]
    fn local_import_does_not_block_on_a_fifo_swapped_in_after_the_check() {
        let temp = tempfile::tempdir().unwrap();
        let fifo = temp.path().join("selected.pdf");
        let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);

        // Opening a FIFO for reading blocks until a writer appears, which here
        // is never. The handle check must still get to reject it.
        assert_eq!(
            vault::open_without_following(&fifo).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn the_vault_is_rooted_in_machine_local_application_data() {
        // On Windows `app_data_dir` is the roaming profile. Roaming copies the
        // vault between machines at sign-in and sign-out, so each machine locks
        // its own copy of the lock file and both may write; the last upload wins
        // file by file. `app_local_data_dir` never roams, and on every other
        // platform it is the same directory.
        let library = include_str!("lib.rs");
        let startup = library.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
        // The app builds its vaults from the local data folder, handed to `VaultSlots::open`.
        let setup = startup
            .split_once("vault_slots::VaultSlots::open(")
            .unwrap()
            .1;
        let root = setup.split_once("));").unwrap().0;
        // Through data_home::local_data_dir, the one place that asks Tauri (and lets a debug build's
        // test home replace it): the roaming folder is named nowhere.
        assert!(startup.contains("let data_dir = data_home::local_data_dir(&*app)?;"));
        assert!(root.trim_start().starts_with("data_dir.clone(),"), "{root}");
        assert!(!root.contains("app_data_dir()"), "{root}");
        let helper = include_str!("data_home.rs");
        assert!(
            helper.contains(".app_local_data_dir()"),
            "data_home must ask for the local folder"
        );
        assert!(
            !helper.contains(".app_data_dir()"),
            "data_home must not use the roaming folder"
        );
        // No other call site goes round the helper.
        assert_eq!(
            startup.matches("app_local_data_dir()").count(),
            0,
            "every data folder goes through data_home::local_data_dir"
        );
        // Earlier evaluation builds kept the vault itself at `<data>/vault-v1`,
        // and on macOS and Linux local and roaming data are one directory. A
        // home of that name would hold an old vault's files loose beside the new
        // one, where nothing cleans them up. The Main slot is `vault-home/vault-v1`.
        let data = std::path::Path::new("/FAKE/data");
        assert_eq!(
            vault_registry::slot_store_root(data, vault_registry::SlotId::Main),
            data.join("vault-home").join("vault-v1")
        );
        assert_eq!(
            vault_registry::slot_home(data, vault_registry::SlotId::Main),
            data.join("vault-home")
        );
    }

    const PASSWORD: &str = "river-azimuth-cobalt-sparrow-934";
    /// Just past the default delay and the margin after `from`.
    fn idle_past(from: Instant) -> Instant {
        from + Duration::from_secs(15 * 60) + idle::MARGIN + Duration::from_secs(1)
    }

    #[test]
    fn the_desktop_window_lets_the_reader_zoom() {
        // Ctrl/Cmd with plus and minus scale the whole interface, as in a
        // browser. The page handles those keys (src/native/zoom.ts), so that
        // it can keep the level for the next start. The platform's own
        // handling, which forgets it, must be off, or each key would count
        // twice.
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = config["app"]["windows"].as_array().unwrap();
        assert!(!windows.is_empty());
        for window in windows {
            assert_eq!(window["zoomHotkeysEnabled"], false);
        }
        // The page needs leave to set its own zoom, on a computer and for
        // nothing else: mobile has no such command.
        let zoom: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/zoom.json")).unwrap();
        assert_eq!(zoom["windows"], serde_json::json!(["main"]));
        assert_eq!(
            zoom["platforms"],
            serde_json::json!(["windows", "macOS", "linux"])
        );
        assert_eq!(
            zoom["permissions"],
            serde_json::json!(["core:webview:allow-set-webview-zoom"])
        );
        // Tauri loads every file in capabilities/, so no other may appear
        // without a test of its own.
        let mut files: Vec<String> =
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
        files.sort();
        assert_eq!(
            files,
            [
                "appearance.json",
                "cloud-ai.json",
                "default.json",
                "events.json",
                "windows-minimize.json",
                "zoom.json"
            ]
        );
    }

    #[test]
    fn the_desktop_window_follows_the_chosen_appearance() {
        // System, Light or Dark (src/native/nativeAppearance.ts) sets the
        // window's own theme, on a computer and for nothing else: the page
        // follows the choice on every platform without it.
        let appearance: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/appearance.json")).unwrap();
        assert_eq!(appearance["windows"], serde_json::json!(["main"]));
        assert_eq!(
            appearance["platforms"],
            serde_json::json!(["windows", "macOS", "linux"])
        );
        assert_eq!(
            appearance["permissions"],
            serde_json::json!(["core:window:allow-set-theme"])
        );
    }

    #[test]
    fn the_page_may_listen_for_the_apps_events_and_nothing_wider() {
        // The AI helper follows a model download through listen()
        // ("ai-model-add-progress", "ai-model-add-ended"). Tauri refuses listen()
        // unless a capability grants it, and a refused listen showed no progress
        // bar in the built app while every mocked test passed. So: the grant is
        // there whenever a page file listens, it is listen and unlisten only (the
        // page never emits), and only the main window on a computer has it.
        let events: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/events.json")).unwrap();
        assert_eq!(events["windows"], serde_json::json!(["main"]));
        assert_eq!(
            events["platforms"],
            serde_json::json!(["windows", "macOS", "linux"])
        );
        assert_eq!(
            events["permissions"],
            serde_json::json!(["core:event:allow-listen", "core:event:allow-unlisten"])
        );
        fn page_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    page_files(&path, found);
                } else if path.extension().is_some_and(|e| e == "ts" || e == "tsx")
                    && !path.to_string_lossy().contains(".test.")
                {
                    found.push(path);
                }
            }
        }
        let mut files = Vec::new();
        page_files(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../src")),
            &mut files,
        );
        let listening: Vec<_> = files
            .iter()
            .filter(|path| {
                std::fs::read_to_string(path)
                    .unwrap()
                    .contains("\"@tauri-apps/api/event\"")
            })
            .collect();
        // The grant is only for pages that listen; without one it must go.
        assert!(!listening.is_empty());
        // No capability file grants emitting or the whole event or core set.
        for name in [
            "appearance.json",
            "default.json",
            "events.json",
            "zoom.json",
        ] {
            let text = std::fs::read_to_string(format!(
                "{}/capabilities/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            for wider in [
                "core:default",
                "core:event:default",
                "core:event:allow-emit",
            ] {
                assert!(!text.contains(wider), "{name} grants {wider}");
            }
        }
    }

    #[test]
    fn a_file_that_is_not_a_pdf_or_a_jpeg_is_refused_and_named() {
        let text = std::io::Cursor::new(b"FAKE plain text".to_vec());
        assert!(matches!(
            require_supported_file(Box::new(text)),
            Err(VaultError::NotPdf)
        ));
        let pdf = std::io::Cursor::new(b"%PDF-1.7 FAKE".to_vec());
        let mut kept = Vec::new();
        std::io::Read::read_to_end(
            &mut require_supported_file(Box::new(pdf)).unwrap(),
            &mut kept,
        )
        .unwrap();
        assert_eq!(kept, b"%PDF-1.7 FAKE");
        let json = serde_json::to_value(PublicError::from(VaultError::NotPdf)).unwrap();
        assert_eq!(json["code"], "not_pdf");
    }

    /// A vault with a recovery key being set up, and that key's groups as
    /// typed back; with `replacing`, the vault has a key already, set up at 2.
    fn key_being_set_up(root: &std::path::Path, replacing: bool) -> (VaultStore, Vec<String>) {
        let store = VaultStore::new(root.to_path_buf());
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let groups = |store: &VaultStore| -> Vec<String> {
            let key = store.begin_recovery_key(PASSWORD).unwrap();
            key.split('-').map(str::to_owned).collect()
        };
        if replacing {
            let first = groups(&store);
            store.confirm_recovery_key(&typed_back(&first), 2).unwrap();
        }
        let pending = groups(&store);
        (store, pending)
    }

    fn typed_back(groups: &[String]) -> Vec<(usize, &str)> {
        groups.iter().map(String::as_str).enumerate().collect()
    }

    /// Every file directly in the vault folder, as it is.
    fn vault_files(root: &std::path::Path) -> Vec<(std::ffi::OsString, Vec<u8>)> {
        let mut files: Vec<_> = std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().unwrap().is_file())
            .map(|entry| (entry.file_name(), std::fs::read(entry.path()).unwrap()))
            .collect();
        files.sort();
        files
    }

    #[test]
    fn replacing_a_key_says_older_backups_keep_their_key_and_tells_no_one_to_delete() {
        // Whether to delete them depends on why the key is replaced, which
        // the app asked; the dialog only says that they keep their key.
        let warning = REPLACE_RECOVERY_KEY_WARNING;
        assert!(warning.contains("Backups saved before now still open"));
        assert!(warning.contains("myCarlos says what to do about them"));
        assert!(!warning.contains("delete"));
    }

    #[test]
    fn snapshot_capture_confirmation_follows_reads_during_native_question() {
        let temp = tempfile::tempdir().unwrap();
        let (store, groups) = key_being_set_up(&temp.path().join("vault"), true);
        let during = std::cell::Cell::new(None);
        let stored = confirm_recovery_key_asking(
            &store,
            &typed_back(&groups),
            || 6,
            || {
                during.set(Some(store.snapshot().unwrap().capture));
                true
            },
        )
        .unwrap()
        .unwrap();
        let earlier = during.get().unwrap();
        assert_eq!(earlier.epoch, stored.capture.epoch);
        assert!(earlier.sequence < stored.capture.sequence);
        assert_eq!(stored.recovery_key_set_at_ms, Some(6));
    }

    #[test]
    fn a_first_recovery_key_is_stored_without_asking() {
        let temp = tempfile::tempdir().unwrap();
        let (store, groups) = key_being_set_up(&temp.path().join("vault"), false);
        let stored = confirm_recovery_key_asking(
            &store,
            &typed_back(&groups),
            || 5,
            || panic!("a first key replaces nothing, and is not asked about"),
        )
        .unwrap()
        .unwrap();
        assert_eq!(stored.recovery_key_set_at_ms, Some(5));
    }

    #[test]
    fn replacing_a_recovery_key_is_asked_and_a_no_writes_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("vault");
        let (store, groups) = key_being_set_up(&root, true);
        let before = vault_files(&root);
        let mut asked = 0;
        let outcome = confirm_recovery_key_asking(
            &store,
            &typed_back(&groups),
            || 5,
            || {
                asked += 1;
                false
            },
        )
        .unwrap();
        assert_eq!(asked, 1);
        assert!(outcome.is_none());
        assert_eq!(vault_files(&root), before);
        assert_eq!(store.snapshot().unwrap().recovery_key_set_at_ms, Some(2));
        // The key is still being set up, and a yes stores it.
        let stored = confirm_recovery_key_asking(&store, &typed_back(&groups), || 6, || true)
            .unwrap()
            .unwrap();
        assert_eq!(stored.recovery_key_set_at_ms, Some(6));
    }

    #[test]
    fn part_of_a_key_is_refused_before_anything_is_asked() {
        let temp = tempfile::tempdir().unwrap();
        let (store, groups) = key_being_set_up(&temp.path().join("vault"), true);
        assert!(matches!(
            confirm_recovery_key_asking(
                &store,
                &typed_back(&groups)[..6],
                || 5,
                || { panic!("nothing is asked over part of a key") }
            ),
            Err(VaultError::Invalid)
        ));
    }

    #[test]
    fn a_mistyped_key_is_refused_before_anything_is_asked() {
        let temp = tempfile::tempdir().unwrap();
        let (store, mut groups) = key_being_set_up(&temp.path().join("vault"), true);
        groups[3] = "ZZZZ".to_owned();
        assert!(matches!(
            confirm_recovery_key_asking(
                &store,
                &typed_back(&groups),
                || 5,
                || { panic!("nothing is asked over a mistyped key") }
            ),
            Err(VaultError::RecoveryKeyTypo)
        ));
    }

    #[test]
    fn a_key_cancelled_while_the_dialog_was_open_is_not_stored() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("vault");
        let (store, groups) = key_being_set_up(&root, true);
        let before = vault_files(&root);
        // Cancelled from elsewhere while the patient read the dialog.
        let outcome = confirm_recovery_key_asking(
            &store,
            &typed_back(&groups),
            || 5,
            || {
                store.cancel_recovery_key();
                true
            },
        );
        assert!(matches!(outcome, Err(VaultError::Invalid)));
        assert_eq!(vault_files(&root), before);
    }

    #[test]
    fn lock_if_idle_locks_an_idle_vault_as_lock_now_does() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let picks = PendingPicks::default();
        let path = || tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into());
        let record_id = Uuid::new_v4();
        let pick_id = picks.store_export(picks.session(), record_id, path());
        let kept = picks.store_export(picks.session(), record_id, path());

        assert!(!lock_if_idle(&store, &picks, Instant::now()));
        assert!(matches!(store.status(), Ok(VaultStatus::Unlocked)));
        // A check that finds the vault not due leaves its picks alone.
        assert!(picks.take_export(kept, record_id).is_ok());

        assert!(lock_if_idle(&store, &picks, idle_past(Instant::now())));
        assert!(matches!(store.status(), Ok(VaultStatus::Locked)));
        // Picks made in the session are gone, as after "Lock now".
        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));
        // A locked vault has no deadline, so the timer does not lock it again.
        assert!(!lock_if_idle(&store, &picks, idle_past(Instant::now())));
    }

    /// Every `vault-locked` word a mock app's screen would hear, as its JSON payload.
    fn screen_hears(
        app: &tauri::App<tauri::test::MockRuntime>,
    ) -> std::sync::mpsc::Receiver<String> {
        use tauri::Listener;
        let (heard, hears) = std::sync::mpsc::channel();
        app.listen_any(VAULT_LOCKED, move |event| {
            let _ = heard.send(event.payload().to_owned());
        });
        hears
    }

    /// A mock app holding an unlocked FAKE vault and its picks, as the built app manages them.
    fn app_with_unlocked_vault(
        root: &std::path::Path,
    ) -> (tauri::App<tauri::test::MockRuntime>, Arc<VaultStore>) {
        let store = Arc::new(VaultStore::new(root.join("vault")));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        assert!(matches!(store.status(), Ok(VaultStatus::Unlocked)));
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(Arc::new(PendingPicks::default()))
            .build(production_context())
            .unwrap();
        (app, store)
    }

    #[test]
    fn a_second_launch_brings_the_window_forward_unless_it_is_the_login_start() {
        assert!(second_launch_shows_window::<&str>(&[]));
        assert!(second_launch_shows_window(&["C:\\myCarlos\\myCarlos.exe"]));
        assert!(second_launch_shows_window(&[
            "C:\\myCarlos\\myCarlos.exe",
            "C:\\Users\\Jamie\\FAKE.pdf",
        ]));
        assert!(!second_launch_shows_window(&[
            "C:\\myCarlos\\myCarlos.exe",
            "--background",
        ]));
        // Only the exact login argument: a look-alike opens the window as always.
        assert!(second_launch_shows_window(&[
            "myCarlos.exe",
            "--background-x"
        ]));
    }

    #[test]
    fn closing_to_the_tray_locks_the_vault_and_then_tells_the_screen_once() {
        let temp = tempfile::tempdir().unwrap();
        let (app, store) = app_with_unlocked_vault(temp.path());
        let hears = screen_hears(&app);
        let picks = Arc::clone(app.state::<Arc<PendingPicks>>().inner());
        let pick_id = picks.store_export(
            picks.session(),
            Uuid::new_v4(),
            tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into()),
        );

        // What the window's close (and Quit) runs: the `LockAll` that `run` gives the background
        // mode, built the same way from the app's own vault and picks.
        (close_lock(app.handle()))();

        assert!(matches!(store.status(), Ok(VaultStatus::Locked)));
        assert!(matches!(
            picks.take_export(pick_id, Uuid::new_v4()),
            Err(VaultError::NotFound)
        ));
        let said = hears
            .recv_timeout(Duration::from_secs(5))
            .expect("the screen must be told the vault locked");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&said).unwrap(),
            serde_json::json!({ "by": "closed" })
        );
        assert!(hears.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_minimize_lock_notice_carries_its_generation() {
        let temp = tempfile::tempdir().unwrap();
        let (app, _store) = app_with_unlocked_vault(temp.path());
        let hears = screen_hears(&app);

        tell_screen_minimize_lock(app.handle(), 17);

        let said = hears.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&said).unwrap(),
            serde_json::json!({ "by": "minimized", "generation": 17 })
        );
    }

    #[test]
    fn the_native_idle_lock_tells_the_screen_and_a_check_that_does_not_lock_says_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (app, store) = app_with_unlocked_vault(temp.path());
        let hears = screen_hears(&app);
        let picks = PendingPicks::default();
        // The idle thread's own step, the one `run` spawns.
        let stores = [Arc::clone(&store)];
        assert!(!idle_step(app.handle(), &stores, &picks, Instant::now()));
        assert!(hears.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(idle_step(
            app.handle(),
            &stores,
            &picks,
            idle_past(Instant::now())
        ));
        assert!(matches!(store.status(), Ok(VaultStatus::Locked)));
        let said = hears.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&said).unwrap(),
            serde_json::json!({ "by": "idle" })
        );
    }

    #[cfg(desktop)]
    #[test]
    fn showing_the_window_again_tells_the_screen_only_while_the_vault_is_locked() {
        let temp = tempfile::tempdir().unwrap();
        let (app, store) = app_with_unlocked_vault(temp.path());
        let main = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let hears = screen_hears(&app);
        // `show_main` itself: what the tray's Open, a tray click and a second launch run.
        let show = || desktop_background::desktop::show_main(app.handle());

        // Open from the tray while unlocked and shown: nothing is said, nothing locks.
        show();
        assert!(hears.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(matches!(store.status(), Ok(VaultStatus::Unlocked)));

        store.lock();
        main.hide().unwrap();
        show();
        let said = hears.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&said).unwrap(),
            serde_json::json!({ "by": "closed" })
        );
        // (While another call holds the session, `is_unlocked_now` is `None` and nothing is said:
        // vault.rs `is_unlocked_now_never_waits_for_the_session`.)
    }

    #[test]
    fn stop_work_for_lock_stops_what_every_lock_path_stops() {
        // One list for "Lock now", the idle deadline and a switch to another vault (#357): the picks a
        // native dialog was about to hand over, and a page view in flight.
        let picks = PendingPicks::default();
        let record_id = Uuid::new_v4();
        let path = || tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into());
        let pick_id = picks.store_export(picks.session(), record_id, path());
        let ticket = pdf_view::ViewTicket::new();
        assert!(ticket.is_current());

        stop_work_for_lock(&picks);

        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));
        assert!(!ticket.is_current());
        // Nothing to stop is not an error, and it may be called again after the vault has locked.
        stop_work_for_lock(&picks);
    }

    #[test]
    fn the_idle_check_locks_every_vault_not_only_the_current_one() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (
            Arc::new(VaultStore::new(temp.path().join("a"))),
            Arc::new(VaultStore::new(temp.path().join("b"))),
        );
        a.create(PASSWORD, "Jamie", 1).unwrap();
        let other = "lantern-orbit-willow-cascade-572";
        b.create(other, "Sam", 1).unwrap();
        let picks = PendingPicks::default();
        let stores = [Arc::clone(&a), Arc::clone(&b)];
        // Nothing is due yet.
        assert!(!lock_all_if_idle(&stores, &picks, Instant::now()));
        assert!(matches!(a.status(), Ok(VaultStatus::Unlocked)));
        // Both are past their deadline: both lock, and one answer says so.
        assert!(lock_all_if_idle(&stores, &picks, idle_past(Instant::now())));
        assert!(matches!(a.status(), Ok(VaultStatus::Locked)));
        assert!(matches!(b.status(), Ok(VaultStatus::Locked)));
        assert!(!lock_all_if_idle(
            &stores,
            &picks,
            idle_past(Instant::now())
        ));
    }

    #[test]
    fn a_switch_stops_the_work_of_a_lock_and_forgets_the_files_the_system_offered() {
        let picks = PendingPicks::default();
        let received = ReceivedFiles::default();
        received
            .add_share(vec![ReceivedSource::Path(
                "/home/jamie/FAKE-offered.pdf".into(),
            )])
            .unwrap();
        assert_eq!(received.len(), 1);
        let record_id = Uuid::new_v4();
        let pick_id = picks.store_export(
            picks.session(),
            record_id,
            tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into()),
        );
        // A lock stops the picks but does not touch what the system offered.
        stop_work_for_lock(&picks);
        assert_eq!(received.len(), 1);
        // A switch does both.
        let again = picks.store_export(
            picks.session(),
            record_id,
            tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into()),
        );
        stop_work_for_switch(&picks, &received);
        assert_eq!(received.len(), 0);
        assert!(matches!(
            picks.take_export(again, record_id),
            Err(VaultError::NotFound)
        ));
        let _ = pick_id;
    }

    /// When the default delay and the margin after `from` run out, exactly.
    fn due_at(from: Instant) -> Instant {
        from + Duration::from_secs(15 * 60) + idle::MARGIN
    }

    #[test]
    fn a_command_counts_as_activity_when_it_starts_and_ends() {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("vault")));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let armed_at = Instant::now();
        store.idle().arm(armed_at);
        assert!(store.idle().is_due(due_at(armed_at)));
        // So that any later activity is strictly later than `armed_at`.
        std::thread::sleep(Duration::from_millis(2));
        let run = |operation: Box<dyn FnOnce(&VaultStore) -> bool + Send>| {
            tauri::async_runtime::block_on(run_blocking(&store, move |store| Ok(operation(store))))
                .unwrap_or_else(|_| panic!("the command failed"))
        };
        // When it starts: the command already sees a later deadline.
        assert!(!run(Box::new(move |store| store
            .idle()
            .is_due(due_at(armed_at)))));
        // And when it ends: a command that ran long moves it on again.
        run(Box::new(move |store| {
            store.idle().arm(armed_at);
            false
        }));
        assert!(!store.idle().is_due(due_at(armed_at)));
    }

    /// The automatic document check is a desktop feature, not a Windows one: the worker, its tick
    /// and the arrival notice all sit behind `desktop`, so Mac and Linux run the check and the
    /// notice runtime says "nothing to show" there. A `cfg(windows)` on any of them stops the check
    /// from ever running there while the consent is saved and shown (#473 review).
    #[test]
    fn the_automatic_document_check_is_gated_by_desktop_not_by_windows() {
        let gated = |source: &str, item: &str| {
            let at = source
                .find(item)
                .unwrap_or_else(|| panic!("missing {item}"));
            let before = source[..at].trim_end_matches(' ');
            let attributes: Vec<&str> = before
                .lines()
                .rev()
                .take_while(|line| {
                    let line = line.trim();
                    line.starts_with("#[") || line.starts_with("///") || line.starts_with("//")
                })
                .filter(|line| line.trim().starts_with("#["))
                .collect();
            attributes
                .iter()
                .map(|line| line.trim().to_owned())
                .collect::<Vec<_>>()
        };
        let checks: [(&str, &str, &str); 4] = [
            (
                include_str!("vault_slots.rs"),
                "pub(crate) fn start_document_collection(",
                "start_document_collection",
            ),
            (
                include_str!("vault.rs"),
                "fn automatic_document_tick(&self)",
                "automatic_document_tick",
            ),
            (
                include_str!("vault/delivery.rs"),
                "impl VaultStore {\n    /// Only a freshly committed local custody record",
                "notify_local_arrival",
            ),
            (
                include_str!("lib.rs"),
                "slots.start_document_collection()?;",
                "setup start",
            ),
        ];
        for (source, item, name) in checks {
            let attributes = gated(source, item);
            assert!(
                attributes.iter().any(|a| a == "#[cfg(desktop)]"),
                "{name} must be #[cfg(desktop)], found {attributes:?}"
            );
            assert!(
                !attributes.iter().any(|a| a.contains("windows")),
                "{name} must not be gated by windows: {attributes:?}"
            );
        }
        // The tick calls the check on every desktop, and the pickup calls the notice on every
        // desktop; neither may be reached only on Windows.
        let tick = include_str!("vault.rs");
        let call = tick.find("self.automatic_document_tick();").unwrap();
        assert!(tick[..call].trim_end().ends_with("#[cfg(desktop)]"));
        let manual = include_str!("portal_pickup.rs");
        let call = manual.find("store.notify_local_arrival(").unwrap();
        let near = &manual[call.saturating_sub(120)..call];
        assert!(near.contains("#[cfg(desktop)]") && !near.contains("cfg(windows)"));
        let pickup = include_str!("document_collection_pickup.rs");
        let call = pickup
            .find("store.notify_local_arrival_controlled(")
            .unwrap();
        let near = &pickup[call.saturating_sub(160)..call];
        assert!(near.contains("#[cfg(desktop)]") && !near.contains("cfg(windows)"));
    }

    /// Every native file dialog is opened through `file_dialog`, which gives it the app's window as
    /// its owner. Opened bare (`app.dialog().file()`), a Windows picker is a separate, non-modal
    /// top-level window that can be lost behind the app while its command waits for it. The rules,
    /// over every source file (not only this one), in non-test code:
    ///   - the plugin's dialog extension (`DialogExt`) is imported in this file and nowhere else;
    ///   - `.dialog()` is called exactly twice: in the helper, for the file dialog, and in the native
    ///     confirmation, for its message (so `let d = app.dialog(); d.file()` cannot pass);
    ///   - a file dialog builder is never made directly (`FileDialogBuilder::new`);
    ///   - `file_dialog(&` is called at exactly the six open-file sites there are today, and the five
    ///     "Save as" sites go through `save_dialog(&` (a new one must be added here on purpose, and a
    ///     lost one is noticed).
    #[test]
    fn every_file_dialog_is_opened_through_the_owned_helper() {
        fn sources(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        /// The code before the file's own `mod tests {` (its tests may name anything), comment lines
        /// dropped, and every space and line break removed (so a call split over lines or spaced
        /// oddly still matches). A file with no such module is read whole.
        fn code(text: &str) -> String {
            let end = text
                .find("\n#[cfg(test)]\nmod tests {")
                .unwrap_or(text.len());
            text[..end]
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n")
                .split_whitespace()
                .collect()
        }
        let mut files = Vec::new();
        sources(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        assert!(
            files.len() > 20,
            "the source walk found {} files",
            files.len()
        );
        let (mut dialog_ext, mut calls, mut file_calls, mut builders, mut sites) = (0, 0, 0, 0, 0);
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let code = code(&text);
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            let imports = code.matches("DialogExt").count();
            if name != "lib.rs" {
                assert_eq!(imports, 0, "{name} imports DialogExt");
            }
            dialog_ext += imports;
            calls += code.matches(".dialog()").count();
            file_calls += code.matches(".dialog().file()").count();
            builders += code.matches("FileDialogBuilder::new").count();
            sites += code.matches("file_dialog(&").count();
        }
        assert_eq!(dialog_ext, 1, "DialogExt is imported once, in lib.rs");
        assert_eq!(
            calls, 2,
            ".dialog() is called in the helper and the native confirmation only"
        );
        assert_eq!(file_calls, 1, "only the helper builds a file dialog");
        assert_eq!(builders, 0, "a file dialog builder is made directly");
        assert_eq!(
            sites, 6,
            "the six open (not save) file dialog sites go through file_dialog"
        );
        // Every "Save as" goes through `save_dialog`, which starts it in the person's Documents
        // folder: not one of them opens in the last-used folder, which may be the vault's own
        // (#360 export error 19). The five save pickers there are today are counted on both sides,
        // so a save that skips the helper, or a sixth that is added, is noticed.
        let (mut saves, mut save_sites) = (0, 0);
        for file in &files {
            let code = code(&std::fs::read_to_string(file).unwrap());
            saves += code.matches(".blocking_save_file()").count();
            save_sites += code.matches("save_dialog(&").count();
        }
        assert_eq!(saves, 5, "the five save pickers");
        assert_eq!(
            save_sites, 5,
            "every save picker is opened through save_dialog"
        );
        // The helper keeps its starting folder, and is built on the owned helper.
        let source = include_str!("lib.rs");
        let save_helper = source.split("fn save_dialog(").nth(1).unwrap();
        let save_helper = &save_helper[..save_helper.find("\n}\n").unwrap()];
        assert!(save_helper.contains("file_dialog(app)"));
        assert!(save_helper.contains("document_dir()"));
        assert!(save_helper.contains("set_directory("));
        // The helper keeps its owner.
        let source = include_str!("lib.rs");
        let helper = source.split("fn file_dialog(").nth(1).unwrap();
        let helper = &helper[..helper.find("\n}\n").unwrap()];
        assert!(helper.contains("app.dialog().file()"));
        assert!(helper.contains("set_parent(&window)"));
        assert!(helper.contains("get_webview_window(MAIN_WINDOW)"));
    }

    /// The renderer sends `hiddenPeopleDocuments` (src/vault.ts). A snake_case field without a
    /// camelCase rename read it as an unknown key and used 0, which made the removal fail whenever
    /// a hidden person had a lost document.
    #[test]
    fn hide_unavailable_request_reads_the_renderers_camel_case_count() {
        let id = Uuid::new_v4();
        let sent = format!(r#"{{"confirmed":["{id}"],"hiddenPeopleDocuments":3}}"#);
        let request: HideUnavailableRequest = serde_json::from_str(&sent).unwrap();
        assert_eq!(request.confirmed, vec![id]);
        assert_eq!(request.hidden_people_documents, 3);
        // Left out, it is 0 (a vault with no hidden people sends none).
        let none: HideUnavailableRequest =
            serde_json::from_str(&format!(r#"{{"confirmed":["{id}"]}}"#)).unwrap();
        assert_eq!(none.hidden_people_documents, 0);
        assert_eq!(none.hidden_folder_documents, 0);
        // The count of a hidden folder's damaged documents is its own key (#574).
        let folder: HideUnavailableRequest = serde_json::from_str(&format!(
            r#"{{"confirmed":["{id}"],"hiddenFolderDocuments":2}}"#
        ))
        .unwrap();
        assert_eq!(folder.hidden_folder_documents, 2);
        // A key the struct does not know is refused, not ignored: the old snake_case spelling (or
        // any other slip) fails loudly instead of leaving a field at its default.
        assert!(serde_json::from_str::<HideUnavailableRequest>(
            r#"{"confirmed":[],"hidden_people_documents":3}"#
        )
        .is_err());
    }

    /// What the renderer sends reaches a command through serde, which by default IGNORES a key it
    /// does not know and fills a field it does not receive from its default: a spelling slip
    /// (`hiddenPeopleDocuments` against a field `hidden_people_documents`) then fails silently, as
    /// it did for the recovery of a hidden person's lost document. So, for every Tauri command
    /// (a function under the command attribute) in any source file, each parameter type that is a
    /// struct this crate deserializes must:
    ///   - carry `deny_unknown_fields`, so a wrong key is refused at the command (and the same for
    ///     every struct such a request holds); and
    ///   - spell its multi-word fields in camelCase on the wire (`rename_all = "camelCase"`), as the
    ///     renderer does.
    ///
    /// Every struct such a request holds in a field is held to the same two rules. The attribute is
    /// not spelled out here: `production_webview_configuration_has_no_development_network_access`
    /// counts its exact text in this file, and a quoted copy would add one to the count.
    #[test]
    fn every_command_argument_denies_unknown_keys_and_is_camel_case_on_the_wire() {
        use std::collections::{BTreeMap, BTreeSet};
        struct Definition {
            attributes: String,
            fields: Vec<(String, String)>,
            field_attributes: Vec<String>,
            file: String,
        }
        fn sources(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        fn words(text: &str) -> Vec<&str> {
            text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|word| !word.is_empty())
                .collect()
        }
        let mut files = Vec::new();
        sources(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        // The file system's order is not the same on every machine, and a struct name defined in
        // two files must be read the same way on all of them.
        files.sort();
        assert!(
            files.len() > 20,
            "the source walk found {} files",
            files.len()
        );
        let mut definitions: BTreeMap<String, Definition> = BTreeMap::new();
        // Struct names defined more than once with different contents (the first one, in file
        // order, is the one read), and the enums commands may reach.
        let mut conflicts: BTreeSet<String> = BTreeSet::new();
        let mut enums: BTreeSet<String> = BTreeSet::new();
        // The other copies of a conflicting name: each is checked on its own below, since the
        // contract can only name one.
        let mut conflict_copies: Vec<(String, Definition)> = Vec::new();
        // Types with a hand-written `impl Deserialize`: what it accepts is not in the source's
        // attributes, so a command may not take one.
        let mut manual_impls: BTreeSet<String> = BTreeSet::new();
        let mut command_parameters: Vec<(String, String)> = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            let end = text
                .find("\n#[cfg(test)]\nmod tests {")
                .unwrap_or(text.len());
            let code = &text[..end];
            let mut attributes = String::new();
            let mut lines = code.lines().peekable();
            while let Some(line) = lines.next() {
                let trimmed = line.trim();
                if trimmed.starts_with("#[") {
                    attributes.push_str(trimmed);
                    attributes.push('\n');
                    continue;
                }
                if trimmed.starts_with("//") {
                    continue;
                }
                let declaration = trimmed
                    .strip_prefix("pub(crate) ")
                    .or_else(|| trimmed.strip_prefix("pub "))
                    .unwrap_or(trimmed);
                if attributes.contains("tauri::command") {
                    // The parameter list, however many lines it takes.
                    let mut signature = declaration.to_owned();
                    while !signature.contains("->") && !signature.contains('{') {
                        match lines.next() {
                            Some(next) => {
                                signature.push(' ');
                                signature.push_str(next.trim());
                            }
                            None => break,
                        }
                    }
                    if let Some(open) = signature.find('(') {
                        let function = signature[..open]
                            .rsplit(' ')
                            .next()
                            .unwrap()
                            .trim_end_matches(['<', '>'])
                            .to_owned();
                        let parameters = &signature[open..];
                        command_parameters.push((function, parameters.to_owned()));
                    }
                } else if let Some(rest) = declaration.strip_prefix("struct ") {
                    if attributes.contains("Deserialize") && declaration.ends_with('{') {
                        let struct_name = rest
                            .split(|c: char| !c.is_alphanumeric() && c != '_')
                            .next()
                            .unwrap()
                            .to_owned();
                        let mut fields = Vec::new();
                        let mut field_attributes = Vec::new();
                        let mut pending_attributes = String::new();
                        for field in lines.by_ref() {
                            let field = field.trim();
                            if field == "}" {
                                break;
                            }
                            if field.starts_with('#') {
                                pending_attributes.push_str(field);
                                pending_attributes.push('\n');
                                continue;
                            }
                            if field.starts_with("//") {
                                continue;
                            }
                            let field = field
                                .strip_prefix("pub(crate) ")
                                .or_else(|| field.strip_prefix("pub "))
                                .unwrap_or(field);
                            if let Some((field_name, field_type)) = field.split_once(':') {
                                fields.push((
                                    field_name.trim().trim_start_matches("r#").to_owned(),
                                    field_type.trim().trim_end_matches(',').to_owned(),
                                ));
                                field_attributes.push(std::mem::take(&mut pending_attributes));
                            }
                        }
                        let definition = Definition {
                            attributes: attributes.clone(),
                            fields,
                            field_attributes,
                            file: name.clone(),
                        };
                        let differs = definitions.get(&struct_name).map(|first| {
                            first.attributes != definition.attributes
                                || first.fields != definition.fields
                                || first.field_attributes != definition.field_attributes
                        });
                        match differs {
                            None => {
                                definitions.insert(struct_name, definition);
                            }
                            Some(true) => {
                                conflicts.insert(struct_name.clone());
                                conflict_copies.push((struct_name, definition));
                            }
                            Some(false) => {}
                        }
                    }
                } else if declaration.starts_with("impl") && declaration.contains("Deserialize<") {
                    // Whatever the lifetime is called (`'de`, `'a`, `'__de`, `'_`) and however the
                    // trait is named (`Deserialize`, `serde::Deserialize`, `serde::de::Deserialize`).
                    for part in declaration.split("Deserialize<").skip(1) {
                        if let Some((_, rest)) = part.split_once("> for ") {
                            manual_impls.insert(
                                rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                                    .next()
                                    .unwrap()
                                    .to_owned(),
                            );
                        }
                    }
                } else if let Some(rest) = declaration.strip_prefix("enum ") {
                    if attributes.contains("Deserialize") {
                        enums.insert(
                            rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                                .next()
                                .unwrap()
                                .to_owned(),
                        );
                    }
                }
                attributes.clear();
            }
        }
        // The structs a command takes, and (for the camelCase rule only) every struct they hold.
        let mut at_the_command = BTreeSet::new();
        for (_, parameters) in &command_parameters {
            for word in words(parameters) {
                if definitions.contains_key(word) && !conflicts.contains(word) {
                    at_the_command.insert(word.to_owned());
                }
            }
        }
        assert!(
            at_the_command.len() >= 40,
            "only {} command argument structs found: the scan is not reading the commands",
            at_the_command.len()
        );
        let mut every = at_the_command.clone();
        let mut pending: Vec<String> = at_the_command.iter().cloned().collect();
        while let Some(name) = pending.pop() {
            for (_, field_type) in &definitions[&name].fields {
                for word in words(field_type) {
                    if definitions.contains_key(word)
                        && !conflicts.contains(word)
                        && every.insert(word.to_owned())
                    {
                        pending.push(word.to_owned());
                    }
                }
            }
        }
        let mut problems = Vec::new();
        for name in &every {
            let definition = &definitions[name];
            let multi_word = definition
                .fields
                .iter()
                .any(|(field, _)| field.contains('_'));
            if multi_word && !definition.attributes.contains("rename_all = \"camelCase\"") {
                problems.push(format!(
                    "{name} ({}) needs rename_all = \"camelCase\"",
                    definition.file
                ));
            }
            if !definition.attributes.contains("deny_unknown_fields") {
                problems.push(format!(
                    "{name} ({}) needs deny_unknown_fields",
                    definition.file
                ));
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");

        // The contract the renderer's calls are checked against (src/commandArgumentContract.test.ts):
        // every command's arguments and every struct they reach, written sorted to a checked-in
        // file. A change to a command or a struct fails here until the file is regenerated, so
        // the renderer's check never reads an out-of-date list.
        #[derive(serde::Serialize, PartialEq)]
        struct ArgumentContract {
            optional: bool,
            #[serde(rename = "struct")]
            struct_name: Option<String>,
        }
        #[derive(serde::Serialize, PartialEq)]
        struct CommandContract {
            arguments: BTreeMap<String, ArgumentContract>,
            raw: bool,
        }
        #[derive(serde::Serialize)]
        struct StructContract {
            /// Defined more than once with different contents: read as `open`.
            ambiguous: bool,
            #[serde(rename = "denyUnknown")]
            deny_unknown: bool,
            fields: BTreeMap<String, ArgumentContract>,
            open: bool,
        }
        #[derive(serde::Serialize)]
        struct Contract {
            /// Where a key cannot be checked (the elements of a list of structs, an enum's
            /// variants), by command: this list is for the reviewer of a change to read.
            #[serde(rename = "blindSpots")]
            blind_spots: BTreeMap<String, Vec<String>>,
            commands: BTreeMap<String, CommandContract>,
            #[serde(rename = "generatedBy")]
            generated_by: &'static str,
            structs: BTreeMap<String, StructContract>,
        }
        fn camel(name: &str) -> String {
            let mut out = String::new();
            let mut upper = false;
            for c in name.chars() {
                if c == '_' {
                    upper = true;
                } else if upper {
                    out.extend(c.to_uppercase());
                    upper = false;
                } else {
                    out.push(c);
                }
            }
            out
        }
        // Whether a `#[serde(..)]` attribute in `attributes` names `word` (as a whole word).
        fn serde_has(attributes: &str, word: &str) -> bool {
            attributes
                .lines()
                .filter(|line| line.contains("serde("))
                .any(|line| words(line).contains(&word))
        }
        fn split_top_level(list: &str) -> Vec<String> {
            let mut parts = Vec::new();
            let mut depth = 0_i32;
            let mut current = String::new();
            let mut previous = ' ';
            for c in list.chars() {
                match c {
                    '(' | '<' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    '>' if previous != '-' => depth -= 1,
                    _ => {}
                }
                if c == ',' && depth == 0 {
                    parts.push(current.trim().to_owned());
                    current.clear();
                } else {
                    current.push(c);
                }
                previous = c;
            }
            if !current.trim().is_empty() {
                parts.push(current.trim().to_owned());
            }
            parts
        }
        let struct_in = |ty: &str| -> Option<String> {
            words(ty)
                .into_iter()
                .find(|word| definitions.contains_key(*word))
                .map(str::to_owned)
        };
        // What the list of a struct's or a command's arguments cannot say about the values it takes.
        let unchecked = |ty: &str| -> Option<String> {
            let words = words(ty);
            if let Some(name) = words.iter().find(|word| enums.contains(**word)) {
                return Some(format!("enum {name}"));
            }
            let several = ty.contains("Vec<") || ty.contains("Map<") || ty.contains('[');
            if several {
                return struct_in(ty).map(|name| format!("the elements of {name}"));
            }
            None
        };
        let mut contract = Contract {
            blind_spots: BTreeMap::new(),
            commands: BTreeMap::new(),
            generated_by: "the guard test every_command_argument_denies_unknown_keys_and_is_camel_case_on_the_wire in src-tauri/src/lib.rs; regenerate with UPDATE_COMMAND_ARGS=1 cargo test every_command_argument_denies_unknown_keys",
            structs: BTreeMap::new(),
        };
        let mut command_blind: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (function, parameters) in &command_parameters {
            let mut depth = 0_i32;
            let mut close = None;
            for (index, c) in parameters.char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let close = close.unwrap_or_else(|| panic!("{function}: no closing parenthesis"));
            let mut command = CommandContract {
                arguments: BTreeMap::new(),
                raw: false,
            };
            for parameter in split_top_level(&parameters[1..close]) {
                let (name, ty) = parameter
                    .split_once(':')
                    .unwrap_or_else(|| panic!("{function}: parameter {parameter:?}"));
                // A leading underscore (an unused argument) is not part of the wire name.
                let name = name
                    .trim()
                    .trim_start_matches("mut ")
                    .trim()
                    .trim_start_matches('_');
                let ty = ty.trim().trim_start_matches('&').trim();
                let injected = [
                    "State<",
                    "tauri::State<",
                    "AppHandle",
                    "tauri::AppHandle",
                    "Window",
                    "tauri::Window",
                    "WebviewWindow",
                    "tauri::WebviewWindow",
                ]
                .iter()
                .any(|prefix| ty.starts_with(prefix));
                if injected {
                    continue;
                }
                if ty.starts_with("tauri::ipc::Request") {
                    command.raw = true;
                    continue;
                }
                if let Some(kind) = unchecked(ty) {
                    command_blind
                        .entry(function.clone())
                        .or_default()
                        .insert(format!("{}: {kind}", camel(name)));
                }
                command.arguments.insert(
                    camel(name),
                    ArgumentContract {
                        optional: ty.starts_with("Option<"),
                        struct_name: struct_in(ty),
                    },
                );
            }
            match contract.commands.get(function) {
                // The same command written once for each platform (`#[cfg]`) takes the same
                // arguments in each.
                Some(existing) => assert!(
                    *existing == command,
                    "the command {function} is defined twice with different arguments"
                ),
                None => {
                    contract.commands.insert(function.clone(), command);
                }
            }
        }
        // A custom deserializer (or a conversion through another type) decides what is accepted
        // where the list cannot see it. The few that only validate a list or accept a null are
        // named here; any other is refused until it is modelled and named.
        const REVIEWED_DESERIALIZERS: [(&str, &str, &str, &str); 3] = [
            (
                "Page",
                "document_collection_pickup.rs",
                "next_cursor",
                "nullable",
            ),
            (
                "ProfileDetails",
                "vault.rs",
                "previous_full_names",
                "present_previous_names",
            ),
            (
                "SaveAiResultRequest",
                "lib.rs",
                "sources",
                "summary_contract::deserialize_sources",
            ),
        ];
        let custom_deserializers = |name: &str, definition: &Definition| -> Vec<String> {
            let mut found = Vec::new();
            for word in ["from", "try_from", "remote"] {
                if serde_has(&definition.attributes, word) {
                    found.push(format!("{name}: serde({word}) on the struct"));
                }
            }
            // `flatten` defeats `deny_unknown_fields` (serde does not enforce it on a struct that
            // flattens another), and `serde_as` / `serde_with` change what is accepted where the
            // list cannot see it: a command argument may use none of them.
            for attributes in
                std::iter::once(&definition.attributes).chain(&definition.field_attributes)
            {
                if attributes.contains("#[serde_as") || attributes.contains("#[serde_with") {
                    found.push(format!("{name}: serde_as or serde_with"));
                }
            }
            for ((field, _), attributes) in
                definition.fields.iter().zip(&definition.field_attributes)
            {
                if serde_has(attributes, "flatten") {
                    found.push(format!(
                        "{name}.{field}: serde(flatten) defeats deny_unknown_fields"
                    ));
                }
                for word in ["with", "deserialize_with", "from", "try_from", "remote"] {
                    if !serde_has(attributes, word) {
                        continue;
                    }
                    let function = attributes
                        .split("deserialize_with = \"")
                        .nth(1)
                        .and_then(|rest| rest.split('"').next());
                    let reviewed = word == "deserialize_with"
                        && function.is_some_and(|f| {
                            REVIEWED_DESERIALIZERS.contains(&(
                                name,
                                definition.file.as_str(),
                                field.as_str(),
                                f,
                            ))
                        });
                    if !reviewed {
                        found.push(format!("{name}.{field}: serde({word}) on a field"));
                    }
                }
            }
            for (field, ty) in &definition.fields {
                if let Some(word) = words(ty).into_iter().find(|w| manual_impls.contains(*w)) {
                    found.push(format!(
                        "{name}.{field}: {word} has a hand-written Deserialize"
                    ));
                }
            }
            found
        };
        // What the list cannot model is refused, so that nobody adds it unseen.
        let mut unmodelled = Vec::new();
        let mut struct_blind: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for name in &every {
            let definition = &definitions[name];
            let camel_case = definition.attributes.contains("rename_all = \"camelCase\"");
            if serde_has(&definition.attributes, "rename_all") && !camel_case {
                unmodelled.push(format!("{name}: a rename_all other than camelCase"));
            }
            if serde_has(&definition.attributes, "alias") {
                unmodelled.push(format!("{name}: an alias"));
            }
            unmodelled.extend(custom_deserializers(name, definition));
            let mut fields = BTreeMap::new();
            let mut open = conflicts.contains(name);
            for ((field, ty), field_attributes) in
                definition.fields.iter().zip(&definition.field_attributes)
            {
                if serde_has(field_attributes, "skip")
                    || serde_has(field_attributes, "skip_deserializing")
                {
                    continue;
                }
                if serde_has(field_attributes, "flatten") {
                    open = true;
                }
                if field_attributes.contains("rename(") || serde_has(field_attributes, "alias") {
                    unmodelled.push(format!("{name}.{field}: a rename(..) or an alias"));
                }
                let key = match field_attributes.split("rename = \"").nth(1) {
                    Some(rest) => rest.split('"').next().unwrap().to_owned(),
                    None if camel_case => camel(field),
                    None => field.clone(),
                };
                if let Some(kind) = unchecked(ty) {
                    struct_blind
                        .entry(name.clone())
                        .or_default()
                        .insert(format!("{name}.{key}: {kind}"));
                }
                fields.insert(
                    key,
                    ArgumentContract {
                        optional: ty.starts_with("Option<")
                            || serde_has(field_attributes, "default")
                            || serde_has(&definition.attributes, "default"),
                        struct_name: struct_in(ty),
                    },
                );
            }
            contract.structs.insert(
                name.clone(),
                StructContract {
                    ambiguous: conflicts.contains(name),
                    deny_unknown: definition.attributes.contains("deny_unknown_fields"),
                    fields,
                    open,
                },
            );
        }
        // A command that takes a type with a hand-written `impl Deserialize` itself.
        for (function, parameters) in &command_parameters {
            if let Some(word) = words(parameters)
                .into_iter()
                .find(|w| manual_impls.contains(*w))
            {
                unmodelled.push(format!("{function}: {word} has a hand-written Deserialize"));
            }
        }
        // A struct name defined twice with different contents cannot be told apart by name: what
        // a command or a struct reaches under that name is listed as an open, ambiguous struct,
        // and its keys are not checked (a reviewer reads these in the file). So that it is not an
        // escape from the rules, EVERY copy is held to them here.
        let referenced: BTreeSet<String> = contract
            .commands
            .values()
            .flat_map(|command| command.arguments.values())
            .chain(contract.structs.values().flat_map(|s| s.fields.values()))
            .filter_map(|argument| argument.struct_name.clone())
            .filter(|name| conflicts.contains(name))
            .collect();
        // A copy of a conflicting name that is not what a command takes but the portal's own
        // answer, which arrives in the portal's snake_case: it is held to `deny_unknown_fields`
        // like the others but not to camelCase.
        const PORTAL_ANSWERS: [(&str, &str); 1] = [("Page", "document_collection_pickup.rs")];
        for name in &referenced {
            let copies = std::iter::once(&definitions[name]).chain(
                conflict_copies
                    .iter()
                    .filter(|(copy, _)| copy == name)
                    .map(|(_, definition)| definition),
            );
            for copy in copies {
                let multi_word = copy.fields.iter().any(|(field, _)| field.contains('_'));
                let camel_case = copy.attributes.contains("rename_all = \"camelCase\"");
                if !copy.attributes.contains("deny_unknown_fields") {
                    unmodelled.push(format!(
                        "{name} ({}, one of several): needs deny_unknown_fields",
                        copy.file
                    ));
                }
                let portal_answer = PORTAL_ANSWERS.contains(&(name.as_str(), copy.file.as_str()));
                if (multi_word && !camel_case && !portal_answer)
                    || (serde_has(&copy.attributes, "rename_all") && !camel_case)
                {
                    unmodelled.push(format!(
                        "{name} ({}, one of several): needs rename_all = \"camelCase\" or none",
                        copy.file
                    ));
                }
                if serde_has(&copy.attributes, "alias")
                    || copy
                        .field_attributes
                        .iter()
                        .any(|a| a.contains("rename(") || serde_has(a, "alias"))
                {
                    unmodelled.push(format!("{name} ({}): a rename(..) or an alias", copy.file));
                }
                unmodelled.extend(custom_deserializers(name, copy));
            }
        }
        assert!(unmodelled.is_empty(), "{unmodelled:#?}");
        for name in referenced {
            contract.structs.entry(name).or_insert(StructContract {
                ambiguous: true,
                deny_unknown: false,
                fields: BTreeMap::new(),
                open: true,
            });
        }
        // For each command: what its own arguments and every struct they reach cannot check.
        for (function, command) in &contract.commands {
            let mut reached: BTreeSet<String> = command
                .arguments
                .values()
                .filter_map(|argument| argument.struct_name.clone())
                .collect();
            let mut pending: Vec<String> = reached.iter().cloned().collect();
            while let Some(name) = pending.pop() {
                for field in contract.structs[&name].fields.values() {
                    if let Some(inner) = &field.struct_name {
                        if reached.insert(inner.clone()) {
                            pending.push(inner.clone());
                        }
                    }
                }
            }
            let mut blind = command_blind.get(function).cloned().unwrap_or_default();
            for name in &reached {
                blind.extend(struct_blind.get(name).cloned().unwrap_or_default());
            }
            if !blind.is_empty() {
                contract
                    .blind_spots
                    .insert(function.clone(), blind.into_iter().collect());
            }
        }
        let generated = serde_json::to_string_pretty(&contract).unwrap() + "\n";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/command-args.json");
        if std::env::var_os("UPDATE_COMMAND_ARGS").is_some() {
            // CI must never rewrite the file and then pass: it compares.
            assert!(
                std::env::var_os("CI").is_none(),
                "UPDATE_COMMAND_ARGS is refused when CI is set: regenerate the file locally and commit it"
            );
            std::fs::write(&path, &generated).unwrap();
        }
        let checked_in = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            checked_in == generated,
            "src-tauri/tests/fixtures/command-args.json is out of date with the commands: \
             regenerate it with `UPDATE_COMMAND_ARGS=1 cargo test every_command_argument_denies_unknown_keys` \
             and commit it"
        );
    }

    /// The Android reader's labels cross three layers: the renderer's `AndroidReaderLabels`
    /// (src/vault.ts), this struct, and the plugin's own. `pageFailed` was sent by the renderer and
    /// dropped by this struct, so the reader showed nothing for a page it could not draw. The
    /// struct now takes exactly the renderer's labels: no more, no fewer.
    #[test]
    fn the_android_reader_labels_are_exactly_the_renderers_eight() {
        let renderer = include_str!("../../src/vault.ts");
        let interface = renderer
            .split("export interface AndroidReaderLabels {")
            .nth(1)
            .unwrap();
        let interface = &interface[..interface.find('}').unwrap()];
        let mut sent: Vec<&str> = interface
            .lines()
            .filter_map(|line| line.trim().split_once(':').map(|(name, _)| name.trim()))
            .collect();
        sent.sort_unstable();
        assert_eq!(
            sent,
            [
                "close",
                "next",
                "page",
                "pageFailed",
                "pageStatus",
                "previous",
                "zoomIn",
                "zoomOut"
            ]
        );
        let all = sent
            .iter()
            .map(|name| format!(r#""{name}":"A label""#))
            .collect::<Vec<_>>()
            .join(",");
        let labels: AndroidPdfLabels = serde_json::from_str(&format!("{{{all}}}")).unwrap();
        assert!(labels.valid());
        assert_eq!(labels.page_failed, "A label");
        // One fewer is refused (a missing label would be shown as nothing), and so is one more.
        let fewer = sent
            .iter()
            .filter(|name| **name != "pageFailed")
            .map(|name| format!(r#""{name}":"A label""#))
            .collect::<Vec<_>>()
            .join(",");
        assert!(serde_json::from_str::<AndroidPdfLabels>(&format!("{{{fewer}}}")).is_err());
        assert!(
            serde_json::from_str::<AndroidPdfLabels>(&format!(r#"{{{all},"extra":"x"}}"#)).is_err()
        );
        // A label that is blank or has a control character is not valid.
        let blank: AndroidPdfLabels = serde_json::from_str(
            &format!("{{{all}}}").replace(r#""pageFailed":"A label""#, r#""pageFailed":"""#),
        )
        .unwrap();
        assert!(!blank.valid());
    }

    #[test]
    fn both_transfer_commands_hold_the_deadline_while_opening_what_was_chosen() {
        let source = include_str!("lib.rs");
        let body = |command: &str| {
            let body = source.split(command).nth(1).unwrap();
            body[..body.find("\n}\n").unwrap()].to_owned()
        };
        // Held across the opens, not dropped at once as `let _ =` would.
        let import = body("async fn vault_import_picked(");
        let guard = import
            .find("let _opening = Opening::new(store.idle());")
            .unwrap();
        assert!(guard < import.find("open_import_source(").unwrap());
        let export = body("async fn vault_export_picked(");
        let guard = export
            .find("let opening = Opening::new(store.idle());")
            .unwrap();
        let open = export[guard..].find(".open(destination, options)").unwrap() + guard;
        let dropped = export.find("drop(opening);").unwrap();
        assert!(guard < open && open < dropped);
        // User input the renderer reports is activity.
        assert!(body("fn vault_touch(").contains(".touch(Instant::now())"));
    }

    #[test]
    fn a_command_the_lock_cancelled_is_not_activity_when_it_ends() {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("vault")));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let armed_at = Instant::now();
        std::thread::sleep(Duration::from_millis(2));
        let result = tauri::async_runtime::block_on(run_blocking(&store, move |store| {
            // As if it had run since `armed_at`, then been cut off.
            store.idle().arm(armed_at);
            Err::<(), _>(VaultError::Cancelled)
        }));
        assert!(result.is_err());
        assert!(store.idle().is_due(due_at(armed_at)));
    }

    #[test]
    fn an_open_picker_counts_as_activity_until_it_closes() {
        let armed_at = Instant::now();
        let idle = IdleDeadline::new(armed_at);
        idle.arm(armed_at);
        std::thread::sleep(Duration::from_millis(2));
        {
            let _open = ActivityHold::new(&idle);
            assert!(!idle.is_due(due_at(armed_at)));
        }
        // Closed just now, so the delay restarts from here.
        assert!(!idle.is_due(due_at(armed_at)));
        assert!(idle.is_due(idle_past(Instant::now())));
    }

    fn held_test_answer<T: Send + 'static>(
        idle: &Arc<IdleDeadline>,
        announce: impl FnOnce(Duration) + Send + 'static,
        work: impl FnOnce(local_runner::AnswerWatch) -> Result<T, model_runtime::AiError>
            + Send
            + 'static,
    ) -> impl std::future::Future<Output = Result<T, model_runtime::AiError>> {
        let origin = idle.answer_origin();
        let idle = Arc::clone(idle);
        async move {
            let origin = origin.ok_or(model_runtime::AiError::Cancelled)?;
            let (hold, ()) = idle
                .admit_answer(origin, model_runtime::ANSWER_LIMIT.ceiling, || ())
                .ok_or(model_runtime::AiError::Cancelled)?;
            held_for_answer(hold, announce, work).await
        }
    }

    #[test]
    fn ownership_a_vault_origin_cannot_admit_after_reunlock() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let old = store.answer_origin().unwrap();
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert!(store
            .admit_answer(old, model_runtime::ANSWER_LIMIT.ceiling, || panic!(
                "old command reserved a new ticket"
            ))
            .is_none());
        let current = store.answer_origin().unwrap();
        let (hold, reserved) = store
            .admit_answer(current, model_runtime::ANSWER_LIMIT.ceiling, || 7)
            .unwrap();
        assert_eq!(reserved, 7);
        assert!(hold.is_current());
        assert!(hold.finish(true));
    }

    #[test]
    fn ownership_a_delayed_old_admission_cannot_hold_a_new_session() {
        let start = Instant::now();
        let idle = Arc::new(IdleDeadline::new(start));
        idle.arm(start);
        let inside = Arc::clone(&idle);
        // The old command passed its unlocked check, then waited before admission.
        let old = held_test_answer(
            &idle,
            |_| (),
            move |_watch| {
                assert!(
                    inside.is_due(idle_past(Instant::now())),
                    "old admission must not hold the new session"
                );
                Ok(())
            },
        );
        idle.disarm();
        idle.arm(start);
        assert!(matches!(
            tauri::async_runtime::block_on(old),
            Err(model_runtime::AiError::Cancelled)
        ));
    }

    #[test]
    fn ownership_old_watch_and_completion_cannot_touch_a_new_session() {
        let start = Instant::now();
        let idle = Arc::new(IdleDeadline::new(start));
        idle.arm(start);
        let inside = Arc::clone(&idle);
        let announced = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let heard = Arc::clone(&announced);
        let result = tauri::async_runtime::block_on(held_test_answer(
            &idle,
            move |_| {
                heard.store(true, Ordering::SeqCst);
            },
            move |watch| {
                inside.disarm();
                inside.arm(start);
                std::thread::sleep(Duration::from_millis(2));
                watch(model_runtime::ANSWER_LIMIT.ceiling);
                assert!(
                    inside.is_due(idle_past(start)),
                    "old watch must not postpone the new session"
                );
                Ok(())
            },
        ));
        assert_eq!(result, Err(model_runtime::AiError::Cancelled));
        assert!(
            !announced.load(Ordering::SeqCst),
            "old watch must not announce into a new session"
        );
        assert!(
            idle.is_due(idle_past(start)),
            "old completion must not restart the new deadline"
        );
    }

    #[test]
    fn ownership_a_new_answer_retires_the_old_answer_but_not_a_picker() {
        let start = Instant::now();
        let idle = Arc::new(IdleDeadline::new(start));
        idle.arm(start);
        let _picker = ActivityHold::new(&idle);
        let inside = Arc::clone(&idle);
        let result = tauri::async_runtime::block_on(held_test_answer(
            &idle,
            |_| (),
            move |old_watch| {
                tauri::async_runtime::block_on(held_test_answer(
                    &inside,
                    |_| (),
                    |_new_watch| Ok(()),
                ))
                .unwrap();
                old_watch(model_runtime::ANSWER_LIMIT.ceiling);
                assert!(
                    !inside.is_due(idle_past(start + Duration::from_secs(10 * 60))),
                    "the picker must remain held"
                );
                assert!(
                    inside.is_due(idle_past(start + idle::GRACE + Duration::from_secs(1))),
                    "the superseded answer must not extend the picker cap"
                );
                Ok(())
            },
        ));
        assert_eq!(result, Err(model_runtime::AiError::Cancelled));
    }

    #[test]
    fn an_answer_holds_the_idle_lock_until_it_ends_never_past_its_own_limit() {
        let armed_at = Instant::now();
        let idle = Arc::new(IdleDeadline::new(armed_at));
        idle.arm(armed_at);
        let (told, heard) = std::sync::mpsc::channel();
        let inside = Arc::clone(&idle);
        let limit = Duration::from_secs(6 * 60);
        let answered = tauri::async_runtime::block_on(held_test_answer(
            &idle,
            move |limit| told.send(limit).unwrap(),
            move |watch| {
                // While the helper starts: held, for at most the longest limit.
                let starting = Instant::now();
                assert!(!inside.is_due(idle_past(starting)));
                assert!(inside.is_due(idle_past(starting + model_runtime::ANSWER_LIMIT.ceiling)));
                // Asked, with its own limit: held for at most that long.
                watch(limit);
                let asked = Instant::now();
                assert!(!inside.is_due(idle_past(asked)));
                assert!(inside.is_due(idle_past(asked + limit)));
                Ok("FAKE answer")
            },
        ));
        assert_eq!(answered, Ok("FAKE answer"));
        // The renderer is told the same limit, for its own deadline.
        assert_eq!(heard.try_recv(), Ok(limit));
        // Ended just now: the delay runs from here, and nothing holds it.
        let ended = Instant::now();
        assert!(!idle.is_due(ended + Duration::from_secs(15 * 60)));
        assert!(idle.is_due(idle_past(ended)));
    }

    #[test]
    fn an_answers_hold_ends_however_the_answer_ends() {
        use model_runtime::AiError;
        // An answer; a refusal; a cancel (the panel closed, a newer request);
        // and a failure, as an answer stopped at its limit ends.
        for ending in [
            Ok(()),
            Err(AiError::Memory(None)),
            Err(AiError::Cancelled),
            Err(AiError::Failed),
        ] {
            let armed_at = Instant::now();
            let idle = Arc::new(IdleDeadline::new(armed_at));
            idle.arm(armed_at);
            let result = tauri::async_runtime::block_on(held_test_answer(
                &idle,
                |_| (),
                move |watch| {
                    watch(model_runtime::ANSWER_LIMIT.ceiling);
                    ending
                },
            ));
            assert_eq!(result, ending);
            assert!(idle.is_due(idle_past(Instant::now())), "{ending:?}");
        }
        // Before the answer is asked (a failed start), and a run that panics.
        let armed_at = Instant::now();
        let idle = Arc::new(IdleDeadline::new(armed_at));
        idle.arm(armed_at);
        let refused = tauri::async_runtime::block_on(held_test_answer(
            &idle,
            |_| panic!("no answer was asked"),
            |_watch| Err::<(), _>(AiError::NotInstalled),
        ));
        assert_eq!(refused, Err(AiError::NotInstalled));
        assert!(idle.is_due(idle_past(Instant::now())));
        let panicked = tauri::async_runtime::block_on(held_test_answer(
            &idle,
            |_| (),
            |_watch| -> Result<(), AiError> { panic!("FAKE helper failure") },
        ));
        assert_eq!(panicked, Err(AiError::Failed));
        assert!(idle.is_due(idle_past(Instant::now())));
    }

    pub(super) fn unlocked_store(temp: &tempfile::TempDir) -> (VaultStore, Uuid) {
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Patient", 1).unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        (store, profile)
    }

    #[test]
    fn picked_import_session_video_cancel_survives_dispatch_and_deferred_provider_lookup() {
        use vault::PickedVideoOutcome;
        let temp = tempfile::tempdir().unwrap();
        let (store, profile_id) = unlocked_store(&temp);
        let target = store.ensure_import_allowed(profile_id).unwrap();
        let picks = PendingPicks::default();
        let request = ImportRequest {
            profile_id,
            folder_ids: vec![],
        };
        let pick = || {
            picks.store_import(
                picks.session(),
                request.clone(),
                target,
                vec![tauri_plugin_fs::FilePath::Path("FAKE.mp4".into())],
            )
        };
        tauri::async_runtime::block_on(async {
            let early = pick();
            picks.cancel_video_import(Some(early));
            let result = picks
                .run_video_import(
                    early,
                    &request,
                    async |_| panic!("cancelled pick reached the provider"),
                    async |_, _, _, _| panic!("cancelled pick reached storage"),
                )
                .await;
            assert!(matches!(result, Ok(PickedVideoOutcome::Cancelled)));

            let id = pick();
            let (started, waiting) = tokio::sync::oneshot::channel();
            let (release, resume) = tokio::sync::oneshot::channel();
            let lookup = async move |_: &tauri_plugin_fs::FilePath| {
                started.send(()).unwrap();
                resume.await.unwrap();
                Some("FAKE.mp4".to_owned())
            };
            let import = picks.run_video_import(id, &request, lookup, async |_, _, _, _| {
                panic!("cancel during provider lookup reached storage")
            });
            let cancel = async {
                waiting.await.unwrap();
                picks.cancel_video_import(Some(id));
                release.send(()).unwrap();
            };
            let (result, ()) = tokio::join!(import, cancel);
            assert!(matches!(result, Ok(PickedVideoOutcome::Cancelled)));

            let current = pick();
            let stored = Uuid::new_v4();
            let result = picks
                .run_video_import(
                    current,
                    &request,
                    async |_| None,
                    async |_, _, _, job| {
                        picks.cancel_video_import(Some(id));
                        assert!(
                            !job.is_cancelled(),
                            "old Cancel must leave a fresh import alone"
                        );
                        Ok(PickedVideoOutcome::Imported { record_id: stored })
                    },
                )
                .await;
            assert!(
                matches!(result, Ok(PickedVideoOutcome::Imported { record_id }) if record_id == stored)
            );
            assert!(picks.video_slot().is_none());
        });
    }

    #[test]
    fn picked_import_session_lock_releases_lookup_and_old_cleanup_leaves_replacement_alone() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile_id) = unlocked_store(&temp);
        let target = store.ensure_import_allowed(profile_id).unwrap();
        let picks = PendingPicks::default();
        let request = ImportRequest {
            profile_id,
            folder_ids: vec![],
        };
        let pick = || {
            picks.store_import(
                picks.session(),
                request.clone(),
                target,
                vec![tauri_plugin_fs::FilePath::Path("FAKE.mp4".into())],
            )
        };
        tauri::async_runtime::block_on(async {
            let (started, waiting) = tokio::sync::oneshot::channel();
            let (release, resume) = tokio::sync::oneshot::channel();
            let old = picks.run_video_import(
                pick(),
                &request,
                async move |_| {
                    started.send(()).unwrap();
                    resume.await.unwrap();
                    None
                },
                async |_, _, _, _| panic!("a locked lookup reached storage"),
            );
            let replace = async {
                waiting.await.unwrap();
                stop_work_for_lock(&picks);
                let replacement = pick();
                let (_, job) = picks.start_video_import(replacement, &request).unwrap();
                release.send(()).unwrap();
                (replacement, job)
            };
            let (result, (replacement, job)) = tokio::join!(old, replace);
            assert!(matches!(result, Ok(vault::PickedVideoOutcome::Cancelled)));
            assert!(!job.is_cancelled());
            assert_eq!(picks.video_slot().as_ref().unwrap().0, replacement);
        });
    }

    #[test]
    fn picked_import_session_cancel_releases_a_blocked_open_before_the_provider_returns() {
        use std::sync::mpsc;
        let job = vault::VideoImportJob::new();
        let waiting = Arc::clone(&job);
        let (started, opening) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let (done, cancelled) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                done.send(open_video_reader(&waiting, move || {
                    started.send(()).unwrap();
                    resume.recv_timeout(Duration::from_secs(5)).unwrap();
                    Ok(())
                }))
                .unwrap();
            });
            opening.recv_timeout(Duration::from_secs(5)).unwrap();
            job.cancel();
            assert!(matches!(
                cancelled.recv_timeout(Duration::from_secs(2)),
                Ok(Err(VaultError::Cancelled))
            ));
            assert!(open_video_reader(&vault::VideoImportJob::new(), || Ok(())).is_ok());
            release.send(()).unwrap();
        });
    }

    #[test]
    fn picked_import_session_rejects_a_consumed_document_pick_after_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile_id) = unlocked_store(&temp);
        let picks = PendingPicks::default();
        let request = ImportRequest {
            profile_id,
            folder_ids: Vec::new(),
        };
        let pick = || {
            let target = store.ensure_import_allowed(profile_id).unwrap();
            let id = picks.store_import(
                picks.session(),
                request.clone(),
                target,
                vec![tauri_plugin_fs::FilePath::Path("FAKE.pdf".into())],
            );
            picks.take_import(id, &request).unwrap()
        };
        let import = |pick: PickedFiles| {
            store.import_from(
                vault::ImportTarget::Picked(pick.target),
                vec![],
                vec![ImportSource {
                    display_name: "FAKE.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.4 FAKE")),
                }],
                2,
                "picked",
            )
        };
        let consumed = pick();
        // The provider is still opening the source when the vault closes and reopens.
        picks.clear();
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert!(matches!(import(consumed), Err(VaultError::Cancelled)));
        assert!(store.snapshot().unwrap().records.is_empty());
        let current = import(pick()).unwrap();
        assert_eq!(current.imported.len(), 1);
        assert_eq!(store.snapshot().unwrap().records[0].id, current.imported[0]);
    }

    #[test]
    fn a_pick_is_used_once_and_cleared_by_a_lock() {
        let picks = PendingPicks::default();
        let path = || tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into());
        let temp = tempfile::tempdir().unwrap();
        let (store, profile_id) = unlocked_store(&temp);
        let target = store.ensure_import_allowed(profile_id).unwrap();
        let request = ImportRequest {
            profile_id,
            folder_ids: vec![Uuid::new_v4()],
        };
        let record_id = Uuid::new_v4();

        let pick_id = picks.store_import(picks.session(), request.clone(), target, vec![path()]);
        assert!(matches!(
            picks.take_import(Uuid::new_v4(), &request),
            Err(VaultError::NotFound)
        ));
        assert_eq!(picks.take_import(pick_id, &request).unwrap().paths.len(), 1);
        // A pick is consumed by its run, so a replayed request finds nothing.
        assert!(matches!(
            picks.take_import(pick_id, &request),
            Err(VaultError::NotFound)
        ));

        let pick_id = picks.store_export(picks.session(), record_id, path());
        picks.clear();
        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));

        // A picker opened before a lock can return after it. Its pick is
        // stored, but belongs to the ended session and is never used.
        let session = picks.session();
        picks.clear();
        let pick_id = picks.store_export(session, record_id, path());
        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));

        // A pick can also read the session just after a lock cleared it, and
        // pass its unlocked check before the lock lands. Unlocking starts a
        // new session, so that pick is not usable after the next unlock.
        picks.clear();
        let session = picks.session();
        picks.clear();
        let pick_id = picks.store_export(session, record_id, path());
        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));
        let source = include_str!("lib.rs");
        for command in [
            "async fn vault_unlock(",
            "async fn vault_create(",
            "async fn vault_recover(",
        ] {
            let body = source.split(command).nth(1).unwrap();
            let body = &body[..body.find("\n}\n").unwrap()];
            assert!(body.contains("picks.clear()"), "{command}");
        }

        // A stale pick is never used.
        picks.exports.entries().insert(
            pick_id,
            (
                Instant::now() - PICK_TTL,
                picks.session(),
                (record_id, path()),
            ),
        );
        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));
    }

    #[test]
    fn only_the_button_that_goes_ahead_counts_as_agreement() {
        let custom = |label: &str| MessageDialogResult::Custom(label.to_owned());
        assert!(agreed_natively(&custom("Set it aside"), "Set it aside"));
        for answer in [
            custom("Keep this vault"),
            custom(NATIVE_CANCEL),
            custom("set it aside"),
            custom(""),
            // What the dialog reports when it is closed, or could not be
            // shown, and what another layout's buttons would report.
            MessageDialogResult::Cancel,
            MessageDialogResult::Ok,
            MessageDialogResult::Yes,
            MessageDialogResult::No,
        ] {
            assert!(!agreed_natively(&answer, "Set it aside"), "{answer:?}");
        }
    }

    /// Where a restore by vault username goes (#489): the screen's vault with none, a new
    /// device's first vault, the vault of that username, or no vault (answered as a wrong secret).
    #[test]
    fn a_restore_by_username_goes_to_that_vault_or_a_new_device_s_first_or_nowhere() {
        use crate::vault_registry::{HashCost, Registry, SlotId, FILE_NAME};
        use crate::vault_slots::VaultSlots;
        const PASSWORD: &str = "river-azimuth-cobalt-sparrow-934";
        let open = |dir: &std::path::Path| {
            let slots = Arc::new(VaultSlots::open(dir.to_path_buf(), "FAKE.app".into()));
            (StoreHandle::from_source(slots.clone()), slots)
        };

        // A new device, or a fresh install: no vault, no registry. A username makes the backup the
        // first vault, under that username; nothing is written by looking.
        let fresh = tempfile::tempdir().unwrap();
        let (store, _slots) = open(fresh.path());
        assert!(matches!(
            restore_target(&store, ""),
            Ok(RestoreTarget::Screen)
        ));
        assert!(matches!(
            restore_target(&store, " Alex "),
            Ok(RestoreTarget::First)
        ));
        assert!(matches!(
            restore_target(&store, &"x".repeat(65)),
            Err(VaultError::Invalid)
        ));
        assert!(!fresh.path().join(FILE_NAME).exists());

        // A device with vaults: a username is its vault, made or not; another is none.
        let several = tempfile::tempdir().unwrap();
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let second = registry.add_extra("Second").unwrap();
        registry.save(several.path()).unwrap();
        let (store, slots) = open(several.path());
        let main = slots.store_of(SlotId::Main).unwrap();
        main.create(PASSWORD, "FAKE Person", 1).unwrap();
        main.lock();
        match restore_target(&store, "main") {
            Ok(RestoreTarget::Named(named)) => assert!(Arc::ptr_eq(named.arc(), main)),
            _ => panic!("Main is a vault"),
        }
        match restore_target(&store, " SECOND ") {
            Ok(RestoreTarget::Named(named)) => {
                assert!(Arc::ptr_eq(named.arc(), slots.store_of(second).unwrap()))
            }
            _ => panic!("Second is a vault's username"),
        }
        assert!(matches!(
            restore_target(&store, "nobody"),
            Ok(RestoreTarget::Unknown)
        ));

        // The default vault set aside, another vault there: the backup takes the default's place,
        // under a username no other vault has.
        let emptied = tempfile::tempdir().unwrap();
        let mut registry = Registry::with_main(HashCost::TEST).unwrap();
        let second = registry.add_extra("Second").unwrap();
        registry.save(emptied.path()).unwrap();
        let (store, slots) = open(emptied.path());
        let other = slots.store_of(second).unwrap();
        other.create(PASSWORD, "FAKE Person", 1).unwrap();
        other.lock();
        assert!(matches!(
            restore_target(&store, "second"),
            Err(VaultError::AlreadyExists)
        ));
        assert!(matches!(
            restore_target(&store, "Alex"),
            Ok(RestoreTarget::First)
        ));
    }

    #[test]
    fn the_restore_confirmation_says_what_would_be_lost() {
        // Only these human-copy assertions ignore Fluent's FSI/PDI. The
        // production warning must still isolate its inserted values.
        let human_copy = |text: String| text.replace(['\u{2068}', '\u{2069}'], "");
        let preview = |replaces, differs| RestorePreview {
            replaces,
            differs_from_this_device: differs,
            document_count: 3,
            left_out: 0,
            cloud_ai_consent: false,
            fingerprint: [0; 32],
        };
        assert!(restore_warning(&preview(RestoreReplaces::Nothing, false)).is_none());
        let other = restore_warning(&preview(RestoreReplaces::OtherVault, false)).unwrap();
        assert!(other.contains(&format!(
            "\u{2068}{}\u{2069}",
            UiLocale::En.documents(3).unwrap()
        )));
        let other = human_copy(other);
        assert!(
            other.contains("is not the vault this backup was made from")
                && other.contains("3 documents")
        );
        let unreadable =
            human_copy(restore_warning(&preview(RestoreReplaces::Unreadable, false)).unwrap());
        assert!(
            unreadable.contains("cannot tell")
                && unreadable.contains("sets the vault on this device aside")
        );
        let changed =
            human_copy(restore_warning(&preview(RestoreReplaces::SameVault, true)).unwrap());
        assert!(changed.contains("may not be the same as") && changed.contains("passphrase"));
        assert!(changed.contains("could not be read"));
        let same =
            human_copy(restore_warning(&preview(RestoreReplaces::SameVault, false)).unwrap());
        assert!(same.contains("the same 3 documents"));
        // Nothing is erased (#71): every warning says the vault is kept.
        for warning in [&other, &unreadable, &changed, &same] {
            assert!(warning.contains(SET_ASIDE_KEPT), "{warning}");
            assert!(
                !warning.contains("erase") && !warning.contains("cannot be undone"),
                "{warning}"
            );
        }
        // Starting again names who can still open the vault set aside, and
        // how to remove it here: its folder on a computer.
        let folder =
            std::path::Path::new("/home/FAKE/.local/share/ca.carlos.mycarlos/vault-home/set-aside");
        let warning = set_aside_vault_warning(folder);
        assert!(warning.contains(&format!("\u{2068}{}\u{2069}", folder.display())));
        let warning = human_copy(warning);
        assert!(warning.contains(SET_ASIDE_KEPT));
        assert!(!warning.contains("erase"));
        assert!(warning.contains("someone else may know your passphrase, they can still open it"));
        assert!(warning.ends_with(&format!(
            "close myCarlos and delete its folder in {}.",
            folder.display()
        )));
    }

    #[test]
    fn a_restore_pick_can_be_checked_before_it_is_used() {
        let picks = PendingPicks::default();
        let path = || tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.mycarlosbackup".into());
        let pick = picks.restores.store(picks.session(), path());
        // Inspecting leaves it for the restore; the restore uses it up.
        for _ in 0..2 {
            assert!(picks
                .restores
                .peek_within(pick, picks.session(), RESTORE_PICK_TTL)
                .is_some());
        }
        assert!(picks
            .restores
            .take_within(pick, picks.session(), RESTORE_PICK_TTL)
            .is_some());
        assert!(picks
            .restores
            .peek_within(pick, picks.session(), RESTORE_PICK_TTL)
            .is_none());
        // An unlock or a lock in between ends it.
        let pick = picks.restores.store(picks.session(), path());
        picks.clear();
        assert!(picks
            .restores
            .take_within(pick, picks.session(), RESTORE_PICK_TTL)
            .is_none());
    }

    #[test]
    fn a_pick_is_only_used_for_the_request_it_was_opened_for() {
        let picks = PendingPicks::default();
        let path = || tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into());
        let temp = tempfile::tempdir().unwrap();
        let (store, profile_id) = unlocked_store(&temp);
        let target = store.ensure_import_allowed(profile_id).unwrap();
        let request = ImportRequest {
            profile_id,
            folder_ids: vec![Uuid::new_v4()],
        };

        for other in [
            ImportRequest {
                profile_id: Uuid::new_v4(),
                ..request.clone()
            },
            ImportRequest {
                folder_ids: Vec::new(),
                ..request.clone()
            },
        ] {
            let pick_id =
                picks.store_import(picks.session(), request.clone(), target, vec![path()]);
            assert!(matches!(
                picks.take_import(pick_id, &other),
                Err(VaultError::Invalid)
            ));
            // The refused request still spent the pick.
            assert!(matches!(
                picks.take_import(pick_id, &request),
                Err(VaultError::NotFound)
            ));
        }

        let record_id = Uuid::new_v4();
        let pick_id = picks.store_export(picks.session(), record_id, path());
        assert!(matches!(
            picks.take_export(pick_id, Uuid::new_v4()),
            Err(VaultError::Invalid)
        ));
        assert!(matches!(
            picks.take_export(pick_id, record_id),
            Err(VaultError::NotFound)
        ));
    }

    #[test]
    fn mobile_imports_are_named_after_the_file_not_the_uri() {
        let named = |value: &str| {
            import_display_name(
                &tauri_plugin_fs::FilePath::Url(value.parse().unwrap()),
                None,
            )
        };
        assert_eq!(
            named("file:///private/var/mobile/Inbox/My%20Report.pdf"),
            "My Report.pdf"
        );
        // Only a document id is split at a colon; a file name keeps its own.
        assert_eq!(
            named("file:///private/var/mobile/Inbox/Scan%2010%3A30.pdf"),
            "Scan 10:30.pdf"
        );
        // Android document ids embed the storage path in one encoded segment.
        assert_eq!(
            named("content://com.android.externalstorage.documents/document/primary%3ADocuments%2Flabs.pdf"),
            "labs.pdf"
        );
        assert_eq!(
            named("content://com.android.externalstorage.documents/document/primary%3ADocuments%2FScan%2010%3A30.pdf"),
            "Scan 10:30.pdf"
        );
        // An opaque provider id is not a name worth showing or exporting.
        assert_eq!(
            named("content://com.android.providers.downloads.documents/document/msf%3A31"),
            "Imported document.pdf"
        );
        // A dot inside an opaque id does not make it a file name.
        assert_eq!(
            named("content://com.example.cloud.documents/document/acc%3D1%3Bdoc%3Dv1.4f9a"),
            "Imported document.pdf"
        );
        assert_eq!(
            import_display_name(
                &tauri_plugin_fs::FilePath::Path("/home/jamie/FAKE.pdf".into()),
                None
            ),
            "/home/jamie/FAKE.pdf"
        );
    }

    #[test]
    fn a_picked_video_is_recognised_from_the_name_the_provider_gave_not_the_display_name() {
        let tail =
            |value: &str| picked_name_tail(&tauri_plugin_fs::FilePath::Url(value.parse().unwrap()));
        // An Android document id that ends in a video extension is a video, though the document
        // import would call it "Imported document.pdf".
        let clip =
            "content://com.android.externalstorage.documents/document/primary%3AMovies%2Fclip.mp4";
        assert_eq!(tail(clip), "clip.mp4");
        assert_eq!(
            import_display_name(&tauri_plugin_fs::FilePath::Url(clip.parse().unwrap()), None),
            "Imported document.pdf"
        );
        assert!(is_video_name(&tail(clip)));
        // A video among documents is therefore refused, not sent down the document path.
        let pdf = "content://com.android.externalstorage.documents/document/primary%3ADocuments%2Flabs.pdf";
        assert_eq!(route_pick(&[tail(clip), tail(pdf)]), None);
        assert_eq!(route_pick(&[tail(clip)]), Some(true));
        // An opaque id says nothing: it is not a video, so it stays on the document path as before.
        let opaque = "content://com.android.providers.downloads.documents/document/msf%3A31";
        assert_eq!(tail(opaque), "31");
        assert_eq!(route_pick(&[tail(opaque)]), Some(false));
        // Desktop paths and file URLs are their own names.
        assert!(is_video_name(&picked_name_tail(
            &tauri_plugin_fs::FilePath::Path("/home/x/CLIP.MOV".into())
        )));
        assert!(is_video_name(&tail(
            "file:///private/var/mobile/Inbox/My%20Clip.m4v"
        )));
    }

    #[test]
    fn a_video_with_no_name_in_its_android_id_is_called_a_video_not_a_document() {
        let named = |value: &str| {
            video_import_display_name(
                &tauri_plugin_fs::FilePath::Url(value.parse().unwrap()),
                None,
            )
        };
        assert_eq!(
            named("content://com.android.externalstorage.documents/document/primary%3AMovies%2Fclip.mp4"),
            "clip.mp4"
        );
        assert_eq!(
            named("content://com.android.providers.downloads.documents/document/msf%3A31"),
            "Imported video.mp4"
        );
        assert_eq!(
            named("file:///private/var/mobile/Inbox/My%20Clip.mov"),
            "My Clip.mov"
        );
        assert_eq!(
            video_import_display_name(
                &tauri_plugin_fs::FilePath::Path("/home/x/clip.mp4".into()),
                None
            ),
            "/home/x/clip.mp4"
        );
    }

    #[test]
    fn the_providers_own_name_routes_and_names_an_opaque_android_pick() {
        let url = |value: &str| tauri_plugin_fs::FilePath::Url(value.parse().unwrap());
        let opaque = url("content://com.android.providers.downloads.documents/document/msf%3A31");
        let tail = picked_name_tail(&opaque);
        assert_eq!(tail, "31");
        // The provider's name wins over the tail of the id.
        assert_eq!(routing_name(&tail, Some("clip.mp4")), "clip.mp4");
        // No answer, or none that can be used, is as before.
        assert_eq!(routing_name(&tail, None), "31");
        for unusable in [
            "",
            "   ",
            "noextension",
            ".pdf",
            "trailing.",
            "a/b.mp4",
            "a\\b.mp4",
            "line\nbreak.mp4",
            "nul\0.mp4",
            // Direction controls that make a name read as another one.
            "clip\u{202E}4pm.mp4",
            "clip\u{202A}.mp4",
            "clip\u{202D}.mp4",
            "clip\u{2066}.mp4",
            "clip\u{2069}.mp4",
            "clip\u{200E}.mp4",
            "clip\u{200F}.mp4",
            "clip\u{061C}.mp4",
            // The invisible characters the vault's stored names drop too (one predicate): the
            // zero-width ones, the byte order mark, the line and paragraph separators and the word
            // joiner.
            "clip\u{200B}.mp4",
            "clip\u{200C}.mp4",
            "clip\u{200D}.mp4",
            "\u{FEFF}clip.mp4",
            "clip\u{2028}.mp4",
            "clip\u{2029}.mp4",
            "clip\u{2060}.mp4",
        ] {
            assert_eq!(routing_name(&tail, Some(unusable)), "31", "{unusable:?}");
        }
        let too_long = format!("{}.mp4", "x".repeat(MAX_PROVIDED_NAME_CHARS));
        assert_eq!(routing_name(&tail, Some(&too_long)), "31");
        let longest = format!("{}.mp4", "x".repeat(MAX_PROVIDED_NAME_CHARS - 4));
        assert_eq!(routing_name(&tail, Some(&longest)), longest);
        // Surrounding space is not part of the name; a space or a dot inside it is.
        assert_eq!(
            routing_name(&tail, Some("  FAKE Scan 10.30.pdf ")),
            "FAKE Scan 10.30.pdf"
        );

        // The routing: an opaque id that the provider calls a video is that video, and a PDF
        // beside it is a refused mix, as for ids that carry their names.
        let route = |picks: &[(&tauri_plugin_fs::FilePath, Option<&str>)]| {
            let names: Vec<String> = picks
                .iter()
                .map(|(path, provided)| routing_name(&picked_name_tail(path), *provided))
                .collect();
            route_pick(&names)
        };
        assert_eq!(route(&[(&opaque, Some("clip.mp4"))]), Some(true));
        assert_eq!(route(&[(&opaque, None)]), Some(false));
        let other = url("content://com.android.providers.downloads.documents/document/msf%3A32");
        assert_eq!(
            route(&[(&opaque, Some("clip.mp4")), (&other, Some("labs.pdf"))]),
            None
        );
        assert_eq!(
            route(&[(&opaque, Some("movie.mov")), (&other, Some("b.m4v"))]),
            None
        );
        assert_eq!(route(&[(&opaque, Some("labs.pdf"))]), Some(false));

        // The stored name is the provider's, not a stand-in.
        assert_eq!(
            video_import_display_name(&opaque, Some("clip.mp4")),
            "clip.mp4"
        );
        assert_eq!(
            video_import_display_name(&opaque, None),
            "Imported video.mp4"
        );
        // A name that is not a video's still gets the stand-in for a video import.
        assert_eq!(
            video_import_display_name(&opaque, Some("labs.pdf")),
            "Imported video.mp4"
        );
        assert_eq!(
            import_display_name(&opaque, Some("FAKE labs.pdf")),
            "FAKE labs.pdf"
        );
        assert_eq!(import_display_name(&opaque, None), "Imported document.pdf");
        // Only what the picker offers is kept as a document's name.
        assert_eq!(
            import_display_name(&opaque, Some("photo.heic")),
            "Imported document.pdf"
        );
        // A desktop path is its own name (only an Android `content://` pick is ever asked).
        assert_eq!(
            import_display_name(
                &tauri_plugin_fs::FilePath::Path("/home/x/FAKE.pdf".into()),
                None
            ),
            "/home/x/FAKE.pdf"
        );
    }

    #[test]
    fn the_routing_and_the_stored_name_drop_exactly_the_same_hidden_characters() {
        // Every character there is: the routing accepts a provider's name that holds it exactly
        // when the vault's one predicate does not name it (a path separator never), and the store
        // drops it exactly when that predicate names it. So a character the routing lets through
        // is never one the store then silently drops (the two filters used to differ).
        for code in 0..=0x10_FFFF_u32 {
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            let name = format!("a{c}b.mp4");
            let routed = routing_name("31", Some(&name));
            if vault::is_hidden_name_char(c) || c == '/' || c == '\\' {
                assert_eq!(routed, "31", "U+{code:04X} must not route");
            } else {
                assert_eq!(routed, name, "U+{code:04X} must route");
            }
            if vault::is_hidden_name_char(c) {
                assert_eq!(
                    vault::sanitize_basename(&name),
                    "ab.mp4",
                    "U+{code:04X} must be dropped from a stored name"
                );
            }
        }
    }

    #[test]
    fn only_an_opaque_id_is_asked_what_its_file_is_called() {
        // An id's tail that already names a file (a stem and an extension) needs no question; the
        // tail of an opaque document id ("msf:31" leaves "31") does.
        for named in ["clip.mp4", "FAKE Scan 10.30.pdf", "a.b", "photo.jpeg"] {
            assert!(has_stem_and_extension(named), "{named}");
        }
        for opaque in ["31", "", ".pdf", "name.", "msf", "raw:", "noextension"] {
            assert!(!has_stem_and_extension(opaque), "{opaque:?}");
        }
    }

    fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(future)
    }

    #[test]
    fn a_whole_pick_asks_its_providers_within_one_budget_not_one_each() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        // Six files, a provider that needs 250 ms for each, and a budget of 400 ms in all: the old
        // rule (a limit per file) would spend 6 x 250 ms; the budget spends about 400 ms and the
        // files after it are not asked at all.
        let asked = AtomicUsize::new(0);
        let started = Instant::now();
        let names = block_on(ask_names_within(
            6,
            |_| true,
            Duration::from_millis(400),
            Duration::from_secs(3),
            |index| {
                asked.fetch_add(1, Ordering::SeqCst);
                async move {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    Some(format!("clip{index}.mp4"))
                }
            },
        ));
        let spent = started.elapsed();
        assert_eq!(names.len(), 6);
        // The first answered in time; the second ran out of budget; the rest were never asked.
        assert_eq!(names[0].as_deref(), Some("clip0.mp4"));
        assert!(names[1..].iter().all(Option::is_none), "{names:?}");
        assert!(asked.load(Ordering::SeqCst) <= 3, "asked {asked:?}");
        assert!(spent < Duration::from_millis(1200), "spent {spent:?}");
    }

    #[test]
    fn one_slow_question_is_cut_at_its_own_limit_and_a_spent_budget_asks_nothing() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        // Each question is cut at `each`, however much of the budget is left.
        let started = Instant::now();
        let names = block_on(ask_names_within(
            3,
            |_| true,
            Duration::from_secs(30),
            Duration::from_millis(60),
            |_| async {
                tokio::time::sleep(Duration::from_secs(10)).await;
                Some("never.mp4".to_owned())
            },
        ));
        assert_eq!(names, vec![None, None, None]);
        assert!(started.elapsed() < Duration::from_secs(3));
        // A budget that is already spent asks nobody.
        let asked = AtomicUsize::new(0);
        let names = block_on(ask_names_within(
            4,
            |_| true,
            Duration::ZERO,
            Duration::from_secs(3),
            |_| {
                asked.fetch_add(1, Ordering::SeqCst);
                async { Some("late.mp4".to_owned()) }
            },
        ));
        assert_eq!(names, vec![None, None, None, None]);
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        // Only the files `askable` says are asked, and each one only once.
        let asked = AtomicUsize::new(0);
        let names = block_on(ask_names_within(
            4,
            |index| index % 2 == 1,
            Duration::from_secs(5),
            Duration::from_secs(3),
            |index| {
                asked.fetch_add(1, Ordering::SeqCst);
                async move { Some(format!("n{index}.mp4")) }
            },
        ));
        assert_eq!(
            names,
            vec![None, Some("n1.mp4".into()), None, Some("n3.mp4".into())]
        );
        assert_eq!(asked.load(Ordering::SeqCst), 2);
    }

    #[cfg(all(unix, desktop))]
    #[test]
    fn local_import_rejects_symbolic_links() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("record.pdf");
        let link = temp.path().join("selected.pdf");
        std::fs::write(&target, b"%PDF-synthetic").unwrap();
        symlink(&target, &link).unwrap();

        assert_eq!(
            vault::open_picked_read(&link).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn profile_rename_payload_identifies_the_person_and_refuses_identity_fields() {
        let id = Uuid::new_v4();
        let request: RenameProfileRequest = serde_json::from_value(serde_json::json!({
            "profileId": id, "displayName": "FAKE Corrected"
        }))
        .unwrap();
        assert_eq!(request.profile_id, id);
        assert_eq!(request.display_name, "FAKE Corrected");
        for invalid in [
            serde_json::json!({"profileId":"not-a-uuid", "displayName":"FAKE Corrected"}),
            serde_json::json!({"folderId":id,"displayName":"FAKE Corrected"}),
            serde_json::json!({"profileId":id,"displayName":"FAKE Corrected","fullName":"FAKE Identity"}),
            serde_json::json!({"profileId":id,"displayName":"FAKE Corrected","birthDate":"2000-01-01"}),
        ] {
            assert!(serde_json::from_value::<RenameProfileRequest>(invalid).is_err());
        }
    }

    #[test]
    fn production_webview_configuration_has_no_development_network_access() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let security = &config["app"]["security"];
        let production_csp = security["csp"].as_str().unwrap();
        assert!(!production_csp.contains("ws:"));
        for directive in [
            "object-src 'none'",
            "frame-src 'none'",
            "worker-src 'none'",
            "base-uri 'none'",
            "form-action 'none'",
        ] {
            assert!(production_csp.contains(directive));
        }
        // Stored videos play from the app's own scheme and nowhere else (#359).
        for csp in [production_csp, security["devCsp"].as_str().unwrap()] {
            assert!(csp.contains("media-src 'self' mycarlos-video:;"));
            assert!(csp.contains("connect-src ") && csp.contains(" ipc:"));
            let connect = csp
                .split(';')
                .find(|d| d.trim_start().starts_with("connect-src"))
                .unwrap();
            assert!(
                !connect.contains("mycarlos-video"),
                "scripts may not fetch videos"
            );
            // #690: Linux, macOS and iOS reach IPC and videos through the schemes themselves. There
            // `http://ipc.localhost` is not the app: it is whatever listens on this machine's port 80.
            assert!(!csp.contains("localhost"), "{csp}");
        }
        // Windows and Android show the schemes as `http://<scheme>.localhost` (the webview's
        // custom-protocol workaround), so only their overlays add those two origins, and nothing else.
        let with_http_origins = |csp: &str| {
            csp.replacen("ipc:", "ipc: http://ipc.localhost", 1)
                .replacen(
                    "mycarlos-video:",
                    "mycarlos-video: http://mycarlos-video.localhost",
                    1,
                )
        };
        for overlay in [
            include_str!("../tauri.windows.conf.json"),
            include_str!("../tauri.android.conf.json"),
        ] {
            let overlay: serde_json::Value = serde_json::from_str(overlay).unwrap();
            let added = &overlay["app"]["security"];
            for policy in ["csp", "devCsp"] {
                assert_eq!(
                    added[policy].as_str().unwrap(),
                    with_http_origins(security[policy].as_str().unwrap()),
                    "{policy}"
                );
            }
        }
        assert!(security["devCsp"].as_str().unwrap().contains("ws://*:1421"));
        assert_eq!(security["freezePrototype"], true);
        assert_eq!(config["build"]["removeUnusedCommands"], true);

        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        // build.rs declares the app commands, so this list is the only thing
        // that lets the renderer call them. It must cover exactly the registered
        // commands and must never grant a plugin (`plugin:permission`) scope.
        let permissions: Vec<&str> = capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|permission| permission.as_str().unwrap())
            .collect();
        let library = include_str!("lib.rs");
        let build_script = include_str!("../build.rs");
        let command_marker = ["#[tauri", "::command]"].concat();
        // A command whose feature is switched off in the screens stays declared, compiled and
        // tested, but is granted only while its flag in src/ai/features.ts is on (with
        // removeUnusedCommands, Tauri then leaves it out of the handler). The flag and the grant
        // change together.
        // Each switched-off command with the flag in features.ts that switches it on.
        const SWITCHABLE: &[(&str, &str)] = &[("ai_explain", "AI_EXPLAIN_ENABLED")];
        let features = include_str!("../../src/ai/features.ts");
        let mut not_granted = 0;
        for &(command, flag) in SWITCHABLE {
            let on = features.contains(&format!("export const {flag}: boolean = true;"));
            let off = features.contains(&format!("export const {flag}: boolean = false;"));
            assert!(on != off, "{flag} must be a plain true or false constant");
            let grant = format!("allow-{}", command.replace('_', "-"));
            let granted = permissions.contains(&grant.as_str());
            assert_eq!(
                granted, on,
                "{grant} must be granted exactly when {flag} is on"
            );
            assert!(library.contains(&format!("fn {command}(")));
            assert!(build_script.contains(&format!("\"{command}\"")));
            not_granted += usize::from(!granted);
        }
        // The several-vaults screen (#357 PR 5) calls these two, so they are granted with it.
        for command in ["vault_unlock_named", "vault_add_vault"] {
            let grant = format!("allow-{}", command.replace('_', "-"));
            assert!(
                permissions.contains(&grant.as_str()),
                "{grant} is granted with the several-vaults screen (#357 PR 5)"
            );
        }
        // Registered and compiled, but not granted by the default capability until a screen
        // needs them (least privilege); the Windows-only minimize grant lives separately.
        const WITHHELD: &[&str] = &[
            // Finding and naming vaults the registry does not list (#357 4c-2): the lock screen
            // no longer offers it (Ben, 30 Nov: a vault is opened by typing its name).
            "vault_find_other_vaults",
            "vault_name_found_vaults",
            // Minimize lifecycle RPCs are granted only by windows-minimize.json.
            "vault_minimize_lock_state",
            "vault_minimize_lock_ack",
        ];
        for &command in WITHHELD {
            let grant = format!("allow-{}", command.replace('_', "-"));
            assert!(
                !permissions.contains(&grant.as_str()),
                "{grant} is not in the default capability"
            );
            assert!(library.contains(&format!("fn {command}(")));
            assert!(build_script.contains(&format!("\"{command}\"")));
            not_granted += 1;
        }
        assert_eq!(
            permissions.len() + not_granted,
            library.matches(&command_marker).count()
        );
        let windows_minimize: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/windows-minimize.json")).unwrap();
        assert_eq!(
            windows_minimize["platforms"],
            serde_json::json!(["windows"])
        );
        assert_eq!(windows_minimize["windows"], serde_json::json!(["main"]));
        assert_eq!(
            windows_minimize["permissions"],
            serde_json::json!([
                "allow-vault-minimize-lock-state",
                "allow-vault-minimize-lock-ack"
            ])
        );
        for permission in permissions {
            assert!(!permission.contains(':'));
            let command = permission.strip_prefix("allow-").unwrap().replace('-', "_");
            assert!(library.contains(&format!("fn {command}(")));
            assert!(
                library.contains(&format!("    {command},\n"))
                    || library.contains(&format!("    {command}\n"))
            );
            assert!(build_script.contains(&format!("\"{command}\"")));
        }
    }

    /// The speed check saves under the key the reader's question looks it up by (a mismatch once
    /// made a result that was never found again on a computer with five or more cores).
    #[test]
    fn a_measured_speed_is_found_again_by_the_question_that_reads_it() {
        let temp = tempfile::tempdir().unwrap();
        let store = local_model::Store::new(temp.path().join("models"), local_model::CATALOG);
        let sha = local_model::CATALOG[0].sha256;
        assert_eq!(recorded_speed_for(&store, sha), None);
        let speed = speed_check::Speed {
            prompt_milli_tps: 9_000,
            answer_milli_tps: 2_500,
        };
        // `ai_speed_check` saves through `keep_speed`; `ai_model_speed` reads through
        // `recorded_speed_for`: the same key, whatever the cores.
        assert!(keep_speed(&store, sha, speed, 1));
        assert_eq!(recorded_speed_for(&store, sha), Some(speed));
        assert_eq!(speed_threads(), model_runtime::threads());
        // Another model's speed is not this one's.
        assert_eq!(recorded_speed_for(&store, &"cd".repeat(32)), None);
    }

    /// Every command's `State<..>` parameter must be something the app manages: a command asking for
    /// a type nobody manages panics ("state not managed") the first time it is called, and
    /// nothing at build time says so (#393 made the vault `StoreHandle`; commands merged after it from
    /// branches that began before it still asked for `Arc<VaultStore>`, #421). Each managed type is
    /// listed here with the text in the app's `.setup` closure that manages it, so the list cannot
    /// drift from the code in either direction: a new type fails until it is added WITH its evidence,
    /// and a removed `manage` fails its evidence.
    ///
    /// Reads every source file under `src/` (a command in a module is found, not only one in
    /// `lib.rs`), accepts `#[tauri::command(..)]` with arguments, and every spelling of the type:
    /// `State<'_, T>`, `State<'a, T>`, `State<T>` and `tauri::State<..>`. The older, narrower scan of
    /// the VaultStore type is `no_source_file_takes_or_manages_the_store_directly` in
    /// `vault_source.rs`, and `scripts/vault-store-handle-codemod.py` rewrites what that one finds.
    #[test]
    fn the_named_unlock_command_is_registered_and_granted_with_its_screen() {
        // Least privilege (#357 PR 4b) withheld `vault_unlock_named` until a screen needed it; the
        // several-vaults screen (PR 5) does, so it is granted now, and the renderer's own call is
        // pinned in `src/vaultBridgeCommands.test.ts`.
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let permissions: Vec<&str> = capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|permission| permission.as_str().unwrap())
            .collect();
        assert!(
            permissions.contains(&"allow-vault-unlock-named"),
            "the screen's unlock by name needs its grant"
        );
        assert!(include_str!("../build.rs").contains("\"vault_unlock_named\""));
        assert!(include_str!("lib.rs").contains("async fn vault_unlock_named("));
    }

    #[test]
    fn every_command_that_opens_or_makes_a_vault_asks_the_backup_exclusion_first() {
        // iOS keeps the data folder out of device backups, and no vault may be created or opened
        // while that cannot be set (#422). The lock screen's sign-in is `vault_unlock_named`, so it
        // is on the list with the others (#562 review).
        let library = include_str!("lib.rs");
        let production = library.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
        for command in [
            "vault_create",
            "vault_unlock",
            "vault_unlock_named",
            "vault_recover",
            "vault_restore",
            "vault_add_vault",
        ] {
            let start = format!("async fn {command}(");
            let body = production
                .split_once(start.as_str())
                .unwrap_or_else(|| panic!("{command} exists"))
                .1
                // Built here so that this text is not itself counted as a command.
                .split_once(["#[tauri", "::command]"].concat().as_str())
                .unwrap_or_else(|| panic!("a command follows {command}"))
                .0;
            let code: String = body
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                code.contains("backup_exclusion::ensure()"),
                "{command} must call backup_exclusion::ensure() before it opens or makes a vault"
            );
        }
    }

    #[test]
    fn a_refused_add_sends_the_screen_back_to_the_default_vault_in_both_error_arms() {
        // An add from an open vault locks it natively before it creates anything. Whatever then
        // refuses (the create, the registry, a busy vault) must not leave the lock screen on that
        // vault (#562 review).
        let library = include_str!("lib.rs");
        let production = library.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
        let body = production
            .split_once("async fn vault_add_vault(")
            .unwrap()
            .1
            .split_once("/// \"Find my other vaults\"")
            .unwrap()
            .0;
        let code: String = body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let failed = code.find("Ok(Err(error)) =>").unwrap();
        let panicked = code.find("Err(_) =>").unwrap();
        let first = code[failed..].find("send_screen_to_default(").unwrap() + failed;
        let second = code[panicked..].find("send_screen_to_default(").unwrap() + panicked;
        // Each arm sends the screen back before it returns its refusal.
        assert!(first < code[failed..].find("return Err(").unwrap() + failed);
        assert!(second < code[panicked..].find("return Err(").unwrap() + panicked);
    }

    #[test]
    fn a_named_unlock_and_an_add_refuse_what_finishes_after_the_window_closed() {
        let library = include_str!("lib.rs");
        let production = library.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
        for command in ["vault_unlock_named", "vault_add_vault"] {
            let start = format!("async fn {command}(");
            let body = production
                .split_once(start.as_str())
                .unwrap()
                .1
                .split_once(["#[tauri", "::command]"].concat().as_str())
                .unwrap()
                .0;
            assert!(
                body.contains("desktop_background::opening_epoch()")
                    && body.contains("refuse_moved_unlock_closed_meanwhile("),
                "{command} must close a late unlock (#206) and send the screen back to the default"
            );
        }
    }

    #[test]
    fn a_failed_named_unlock_never_reaches_the_notice_keys() {
        // `vault_unlock_named` follows an unlock with `after_open`, which deletes the notice keys of
        // every OTHER vault. That must happen only once the unlock SUCCEEDED, so a wrong attempt,
        // an unknown name or a refusal leaves every vault's keys alone. The notice-key store is a
        // process-wide singleton that a unit test cannot install, so this guards the structure (the
        // `?` on the unlock comes before the only call); PR 5 makes the keys per vault and adds the
        // behavior test.
        let library = include_str!("lib.rs");
        let production = library.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
        let body = production
            .split_once("async fn vault_unlock_named(")
            .expect("the command exists")
            .1
            // Built here so that this text is not itself counted as a command by the capability test.
            .split_once(["#[tauri", "::command]"].concat().as_str())
            .expect("another command follows it")
            .0;
        let unlocked = body
            .find(".await?;")
            .expect("the unlock's failure is returned with `?`");
        let follow_up = body.find("after_open(").expect("a success follows up");
        assert!(unlocked < follow_up, "after_open runs only after the `?`");
        assert!(
            !body[..unlocked].contains("notice_key") && !body[..unlocked].contains("after_open"),
            "nothing before the unlock's `?` may touch the notice keys"
        );
        assert_eq!(body.matches("after_open(").count(), 1);
    }

    #[test]
    fn every_state_a_command_asks_for_is_managed_by_the_setup() {
        const MANAGED: &[(&str, &str)] = &[
            ("StoreHandle", "app.manage::<StoreHandle>(store)"),
            (
                "Arc<AttemptThrottle>",
                "app.manage(Arc::new(AttemptThrottle::new(",
            ),
            ("Arc<local_model::Store>", "app.manage(models)"),
            (
                "Arc<ModelAddActive>",
                "app.manage(Arc::new(ModelAddActive::default()))",
            ),
            (
                "Arc<PendingPicks>",
                "app.manage(Arc::new(PendingPicks::default()))",
            ),
            ("Arc<ReceivedFiles>", ".manage(Arc::clone(&received))"),
            (
                "Arc<CloudSession>",
                concat!(
                    "let session = Arc::new(cloud_ai::commands::CloudSession::default());",
                    "cloud_ai::install(Arc::clone(&session)); app.manage(session);",
                ),
            ),
        ];
        let library = include_str!("lib.rs");
        let startup = library.split_once("\n#[cfg(test)]\nmod tests {").unwrap().0;
        // The evidence must be in `run()`, which builds the app and its setup (ReceivedFiles is
        // managed on the builder, before the setup closure, so files a start-up callback takes are not
        // lost): a `manage` elsewhere (a test app, a helper) does not make the real app manage a type.
        let run_text = startup.split_once("pub fn run() {").unwrap().1;
        let setup: String = run_text
            .split_once(".invoke_handler(")
            .unwrap()
            .0
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        for (state, evidence) in MANAGED {
            let evidence: String = evidence.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(
                setup.contains(&evidence),
                "{state} is no longer managed by run(): {evidence}"
            );
        }

        let mut asked = Vec::new();
        let mut folders = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(folder) = folders.pop() {
            for item in std::fs::read_dir(&folder).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    // Not the tests: they define commands and apps of their own.
                    for state in command_state_types(production_part(&source)) {
                        asked.push((path.display().to_string(), state));
                    }
                }
            }
        }
        assert!(
            asked.len() > 100,
            "the scan found only {} state parameters",
            asked.len()
        );
        for (file, state) in &asked {
            assert!(
                MANAGED.iter().any(|(managed, _)| managed == state),
                "{file}: a command asks for State<{state}>, which the setup does not manage: it \
                 would panic \"state not managed\" when called"
            );
        }
    }

    #[test]
    fn the_state_scan_reads_every_spelling_and_ignores_what_is_not_a_command() {
        // The marker is assembled here so this text is not itself counted as a command.
        let marker = ["#[tauri", "::command]"].concat();
        let source = "\
            @cmd@\n\
            async fn a(picks: State<'_, Arc<ModelAddActive>>, x: u8) {}\n\
            @cmdopen@(rename_all = \"snake_case\")]\n\
            fn b(picks: tauri::State<'a, Arc<PendingPicks>>) {}\n\
            @cmd@\n\
            fn c(\n    one: State<Arc<ReceivedFiles>>,\n    two: tauri::State<'_,\n        Arc<local_model::Store>,\n    >,\n) {}\n\
            @cmd@\n\
            fn d<T: Send>(value: T) {}\n\
            fn helper(state: State<'_, NotACommand>) {}\n"
            .replace("@cmd@", &marker)
            .replace("@cmdopen@", marker.trim_end_matches(']'));
        assert_eq!(
            command_state_types(&source),
            vec![
                "Arc<ModelAddActive>",
                "Arc<PendingPicks>",
                "Arc<ReceivedFiles>",
                "Arc<local_model::Store>"
            ]
        );
    }

    /// `source` up to its main test module (`#[cfg(test)]` then `mod tests {`). Smaller inline test
    /// modules before it are kept, so a command in one is read too.
    fn production_part(source: &str) -> &str {
        source
            .split_once("\n#[cfg(test)]\nmod tests {")
            .map_or(source, |(head, _)| head)
    }

    /// The `State<..>` types in the parameters of every command function (the Tauri command attribute) in `source`.
    fn command_state_types(source: &str) -> Vec<String> {
        let mut found = Vec::new();
        for part in source.split("#[tauri::command").skip(1) {
            // The attribute may carry arguments: `#[tauri::command(rename_all = "..")]`.
            let Some(after_attribute) = part.find(']').map(|at| &part[at + 1..]) else {
                continue;
            };
            let Some(fn_at) = after_attribute.find("fn ") else {
                continue;
            };
            let signature = &after_attribute[fn_at..];
            let Some(open) = signature.find('(') else {
                continue;
            };
            let mut depth = 0usize;
            let mut close = None;
            for (index, c) in signature[open..].char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(open + index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close else { continue };
            let params: String = signature[open + 1..close]
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            for (at, _) in params.match_indices("State<") {
                // A word ending in `State` (`SomeState<..>`) is not Tauri's.
                if params[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let mut rest = &params[at + "State<".len()..];
                // An optional lifetime first: `'_,` or `'a,`.
                if rest.starts_with('\'') {
                    let Some(comma) = rest.find(',') else {
                        continue;
                    };
                    rest = &rest[comma + 1..];
                }
                let mut depth = 1usize;
                let mut end = rest.len();
                for (index, c) in rest.char_indices() {
                    match c {
                        '<' => depth += 1,
                        '>' => {
                            depth -= 1;
                            if depth == 0 {
                                end = index;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                // A trailing comma inside the generics (`Arc<X>,>`) is not part of the type.
                found.push(rest[..end].trim_end_matches(',').to_owned());
            }
        }
        found
    }

    /// The cloud AI commands (#72) live in `cloud_ai/commands.rs`, compiled only with the `cloud-ai`
    /// feature. Each is declared in build.rs (so its permission exists in every build), granted by
    /// `capabilities/cloud-ai.json` and never by default.json, and registered here behind the feature.
    #[test]
    fn the_cloud_ai_commands_are_declared_granted_and_registered_together() {
        let commands_source = include_str!("cloud_ai/commands.rs");
        let build_script = include_str!("../build.rs");
        let library = include_str!("lib.rs");
        let cloud: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/cloud-ai.json")).unwrap();
        let default: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let granted: Vec<&str> = cloud["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|permission| permission.as_str().unwrap())
            .collect();
        let marker = ["#[tauri", "::command]\npub(crate) async fn "].concat();
        let names: Vec<&str> = commands_source
            .split(&marker)
            .skip(1)
            .map(|rest| rest.split('(').next().unwrap())
            .collect();
        assert_eq!(names.len(), 9, "{names:?}");
        assert_eq!(granted.len(), names.len());
        for name in names {
            let permission = format!("allow-{}", name.replace('_', "-"));
            assert!(granted.contains(&permission.as_str()), "{name}");
            assert!(build_script.contains(&format!("\"{name}\"")), "{name}");
            assert!(
                library.contains(&format!(
                    "#[cfg(feature = \"cloud-ai\")]\n            cloud_ai::commands::{name},\n"
                )),
                "{name}"
            );
            // Never granted by default: a build with the feature off has no cloud grant to widen.
            assert!(!default["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p.as_str() == Some(permission.as_str())));
        }
        // The window the grant is for is the one window.
        assert_eq!(cloud["windows"], serde_json::json!(["main"]));
    }

    #[test]
    fn a_model_add_report_clears_only_the_run_it_reported() {
        let active = Arc::new(ModelAddActive::default());
        let mut running = ModelAddReport::new(&active, "download");
        running.progress(5, 10);
        // A second click, refused as busy before any progress, leaves it be.
        drop(ModelAddReport::new(&active, "download"));
        assert_eq!(
            active.get(),
            Some(ModelAddNow {
                kind: "download",
                done: 5,
                index: None,
                total: 10
            })
        );
        drop(running);
        assert_eq!(active.get(), None);
    }

    #[test]
    fn model_selection_accepts_only_an_index_without_paths_or_unknown_fields() {
        let chosen: ModelIndexRequest =
            serde_json::from_value(serde_json::json!({"index": 1})).unwrap();
        assert_eq!(chosen.index, 1);
        for value in [
            serde_json::json!({"index": -1}),
            serde_json::json!({"index": 0.5}),
            serde_json::json!({"index": "1"}),
            serde_json::json!({"path": "/FAKE/model.gguf"}),
            serde_json::json!({"index": 1, "path": "/FAKE/model.gguf"}),
            serde_json::json!({"index": 1, "sha256": "arbitrary"}),
        ] {
            assert!(serde_json::from_value::<ModelIndexRequest>(value).is_err());
        }
    }

    #[test]
    fn model_add_metadata_keeps_the_download_row_but_picker_checks_stay_global() {
        let active = ModelAddActive::default();
        let mut report = ModelAddReport::new(&active, "download");
        report.index = Some(1);
        report.progress(5, 10);
        let snapshot = active.get().unwrap();
        assert_eq!(snapshot.index, Some(1));
        let encoded = serde_json::to_value(snapshot).unwrap();
        assert_eq!(encoded["index"], 1);
        assert_eq!(encoded["done"], 5);
        drop(ModelAddReport::new(&active, "check"));
        assert_eq!(active.get(), Some(snapshot));
        drop(report);
        assert_eq!(active.get(), None);

        let mut picked = ModelAddReport::new(&active, "check");
        picked.progress(2, 20);
        let check = serde_json::to_value(active.get().unwrap()).unwrap();
        assert!(check.get("index").is_none());
        let legacy = serde_json::to_value(ModelAddProgress {
            done: 2,
            total: 20,
            index: None,
        })
        .unwrap();
        assert_eq!(legacy, serde_json::json!({"done": 2, "total": 20}));
        let indexed = serde_json::to_value(ModelAddProgress {
            done: 5,
            total: 10,
            index: Some(1),
        })
        .unwrap();
        assert_eq!(
            indexed,
            serde_json::json!({"done": 5, "total": 10, "index": 1})
        );
    }

    #[test]
    fn model_add_admission_stays_held_until_completion_is_emitted() {
        use std::sync::mpsc;
        use std::time::Duration;

        let active = Arc::new(ModelAddActive::default());
        let (progress_tx, progress_rx) = mpsc::channel();
        let (finish_work_tx, finish_work_rx) = mpsc::channel();
        let (ending_tx, ending_rx) = mpsc::channel();
        let (finish_emit_tx, finish_emit_rx) = mpsc::channel();
        let worker_active = Arc::clone(&active);
        let worker = std::thread::spawn(move || {
            worker_active.run(
                "download",
                |report| {
                    report.progress(5, 10);
                    progress_tx.send(()).unwrap();
                    finish_work_rx
                        .recv_timeout(Duration::from_secs(10))
                        .unwrap();
                    ModelAddOutcome::of(local_model::ModelError::Network)
                },
                |ended| {
                    assert_eq!(ended.outcome, "network");
                    // Store::download has returned and the report has dropped,
                    // but the old completion has not finished being emitted.
                    assert_eq!(worker_active.get(), None);
                    ending_tx.send(()).unwrap();
                    finish_emit_rx
                        .recv_timeout(Duration::from_secs(10))
                        .unwrap();
                },
            )
        });

        progress_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let progress = active.get();
        assert_eq!(
            active
                .run(
                    "check",
                    |_| panic!("a Busy attempt must not start work or publish progress"),
                    |_| panic!("a Busy attempt must not emit completion"),
                )
                .outcome,
            "busy"
        );
        assert_eq!(active.get(), progress);

        finish_work_tx.send(()).unwrap();
        ending_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(
            active
                .run(
                    "check",
                    |_| panic!("the old completion must be emitted before a new add"),
                    |_| panic!("a Busy attempt must not emit completion"),
                )
                .outcome,
            "busy"
        );
        assert_eq!(active.get(), None);
        finish_emit_tx.send(()).unwrap();
        assert_eq!(worker.join().unwrap().outcome, "network");

        let mut completed = false;
        let next = active.run(
            "check",
            |report| {
                report.progress(2, 20);
                assert_eq!(
                    active.get(),
                    Some(ModelAddNow {
                        kind: "check",
                        index: None,
                        done: 2,
                        total: 20,
                    })
                );
                ModelAddOutcome::of(local_model::ModelError::Cancelled)
            },
            |ended| {
                assert_eq!(active.get(), None);
                assert_eq!(ended.outcome, "cancelled");
                completed = true;
            },
        );
        assert_eq!(next.outcome, "cancelled");
        assert!(completed);
    }

    #[test]
    fn model_add_refused_before_progress_emits_no_completion() {
        let active = ModelAddActive::default();
        let outcome = active.run(
            "download",
            |_| ModelAddOutcome::of(local_model::ModelError::Busy),
            |_| panic!("a store refusal before progress must not emit completion"),
        );
        assert_eq!(outcome.outcome, "busy");
        assert_eq!(active.get(), None);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn arbitrary_ipc_payloads_never_panic_during_deserialization(
            payload in prop::collection::vec(any::<u8>(), 0..8192),
        ) {
            let _ = serde_json::from_slice::<CreateVaultRequest>(&payload);
            let _ = serde_json::from_slice::<PassphraseRulesRequest>(&payload);
            let _ = serde_json::from_slice::<PassphraseRequest>(&payload);
            let _ = serde_json::from_slice::<ChangePassphraseRequest>(&payload);
            let _ = serde_json::from_slice::<RecoverRequest>(&payload);
            let _ = serde_json::from_slice::<BackupWriteRequest>(&payload);
            let _ = serde_json::from_slice::<BackupPickRequest>(&payload);
            let _ = serde_json::from_slice::<RestoreRequest>(&payload);
            let _ = serde_json::from_slice::<ConfirmRecoveryKeyRequest>(&payload);
            let _ = serde_json::from_slice::<NameRequest>(&payload);
            let _ = serde_json::from_slice::<RenameProfileRequest>(&payload);
            let _ = serde_json::from_slice::<FolderRequest>(&payload);
            let _ = serde_json::from_slice::<UpdateFolderRequest>(&payload);
            let _ = serde_json::from_slice::<AssignFoldersRequest>(&payload);
            let _ = serde_json::from_slice::<AssignFoldersBatchRequest>(&payload);
            let _ = serde_json::from_slice::<ImportRequest>(&payload);
            let _ = serde_json::from_slice::<MoveToPersonRequest>(&payload);
            let _ = serde_json::from_slice::<ViewPageRequest>(&payload);
            let _ = serde_json::from_slice::<ExportRequest>(&payload);
            let _ = serde_json::from_slice::<PhotoRequest>(&payload);
            let _ = serde_json::from_slice::<UnlockPdfRequest>(&payload);
            let _ = serde_json::from_slice::<RecordIdRequest>(&payload);
            let _ = serde_json::from_slice::<HideUnavailableRequest>(&payload);
            let _ = serde_json::from_slice::<ResetRequest>(&payload);
        }
    }
}

#[cfg(test)]
mod historical_identifier_export_tests {
    use super::*;

    #[test]
    fn native_text_export_refuses_a_former_name_and_unverifiable_history_without_writing() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("FAKE-vault");
        let destination = temp.path().join("FAKE-export.txt");
        let store = Arc::new(VaultStore::new(root.clone()));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Zorvana", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let record = store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: "FAKE.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.7 FAKE source".to_vec())),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        store.rename_profile(profile, "FAKE Neralis", 3).unwrap();
        let picks = Arc::new(PendingPicks::default());
        let ticket = picks.store_text(
            picks.session(),
            TextTicket {
                record_id: record,
                cut_after_page: None,
                truncated: false,
                pages_missing: false,
                last_index: Some(0),
                page_count: 1,
                pages_digest: pages_digest([(0, "Zorvana")]),
            },
        );
        let pick_id = picks.store_text_export(
            picks.session(),
            record,
            tauri_plugin_fs::FilePath::Path(destination.clone()),
        );
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(picks)
            .build(production_context())
            .unwrap();
        let request = || TextExportPickedRequest {
            record_id: record,
            ticket,
            pick_id,
            text: "Zorvana".to_owned(),
            kept: vec![],
        };
        // The current label alone must not reject the unique former token.
        let current_only = vec!["FAKE Neralis".to_owned()];
        assert!(text_recheck::identifier_hits("Zorvana", &current_only, &[]).is_empty());
        assert!(!text_recheck::identifier_hits("Neralis", &current_only, &[]).is_empty());
        let outcome = tauri::async_runtime::block_on(vault_export_text_picked(
            app.state(),
            app.state(),
            request(),
            None,
        ))
        .unwrap_or_else(|_| panic!("FAKE healthy history must permit the identifier check"));
        assert!(!outcome.saved);
        assert_eq!(outcome.hits.len(), 1);
        assert_eq!((outcome.hits[0].start, outcome.hits[0].end), (0, 7));
        assert!(!destination.exists());

        // Only this disposable synthetic vault is damaged. The audit view may
        // retain checked fragments; a privacy check must not certify the gap.
        for entry in std::fs::read_dir(root.join("objects")).unwrap() {
            std::fs::write(entry.unwrap().path(), b"FAKE damaged ciphertext").unwrap();
        }
        assert!(tauri::async_runtime::block_on(vault_export_text_picked(
            app.state(),
            app.state(),
            request(),
            None,
        ))
        .is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn a_kept_medical_term_passes_copy_and_save_only_as_the_native_allow_list_reads_it() {
        let temp = tempfile::tempdir().unwrap();
        // A save may not write inside the vault's own folder, so the file goes to another one.
        let elsewhere = tempfile::tempdir().unwrap();
        let destination = elsewhere.path().join("FAKE-export.txt");
        let store = Arc::new(VaultStore::new(temp.path().join("FAKE-vault")));
        // The profile's own surname is also the eponym's name word.
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Graves", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let record = store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: "FAKE.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.7 FAKE source".to_vec())),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        let picks = Arc::new(PendingPicks::default());
        let ticket = picks.store_text(
            picks.session(),
            TextTicket {
                record_id: record,
                cut_after_page: None,
                truncated: false,
                pages_missing: false,
                last_index: Some(0),
                page_count: 1,
                pages_digest: pages_digest([(0, "FAKE a")]),
            },
        );
        let pick_id = picks.store_text_export(
            picks.session(),
            record,
            tauri_plugin_fs::FilePath::Path(destination.clone()),
        );
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(picks)
            .build(production_context())
            .unwrap();
        let text = "History of Graves' disease. Graves' son drove.";
        let copy = |kept: Vec<text_recheck::Hit>| {
            tauri::async_runtime::block_on(vault_export_text_copy(
                app.state(),
                app.state(),
                TextExportCopyRequest {
                    record_id: record,
                    ticket,
                    text: text.to_owned(),
                    kept,
                },
                None,
            ))
            .unwrap_or_else(|_| panic!("a refusal is an outcome, not an error"))
        };
        let range = |start, end| text_recheck::Hit { start, end };
        // Nothing kept: both standing surnames are refused, as before.
        assert_eq!(copy(vec![]).hits.len(), 2);
        // The patient kept "Graves' disease" (11..26): that one passes, "Graves' son" does not.
        let partly = copy(vec![range(11, 26)]);
        assert!(partly.approved.is_none());
        assert_eq!(
            partly
                .hits
                .iter()
                .map(|h| (h.start, h.end))
                .collect::<Vec<_>>(),
            [(28, 34)]
        );
        // A page's claim over a place that is no phrase of the native list spares nothing.
        assert_eq!(copy(vec![range(28, 39)]).hits.len(), 2);
        // Both kept as phrases of the list: only a text whose every hit is such a phrase passes.
        let only_term = "History of Graves' disease.";
        let approved = tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            TextExportCopyRequest {
                record_id: record,
                ticket,
                text: only_term.to_owned(),
                kept: vec![range(11, 26)],
            },
            None,
        ))
        .unwrap_or_else(|_| panic!("copy"));
        assert!(approved.hits.is_empty());
        assert!(approved.approved.unwrap().contains("Graves' disease"));
        // Save takes the same decision and writes the file.
        let saved = tauri::async_runtime::block_on(vault_export_text_picked(
            app.state(),
            app.state(),
            TextExportPickedRequest {
                record_id: record,
                ticket,
                pick_id,
                text: only_term.to_owned(),
                kept: vec![range(11, 26)],
            },
            None,
        ))
        .unwrap_or_else(|error| panic!("save: {}", error.code));
        assert!(saved.saved && saved.hits.is_empty());
        assert!(std::fs::read_to_string(&destination)
            .unwrap()
            .contains("Graves' disease"));
    }

    #[test]
    fn native_text_copy_gives_the_saved_file_or_the_same_refusal_and_never_writes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("FAKE-vault");
        let destination = temp.path().join("FAKE-export.txt");
        let store = Arc::new(VaultStore::new(root));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Zorvana", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let record = store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: "FAKE.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.7 FAKE source".to_vec())),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        let picks = Arc::new(PendingPicks::default());
        let ticket = picks.store_text(
            picks.session(),
            TextTicket {
                record_id: record,
                // A cut document: the cut line is part of the file, so part of the copy.
                cut_after_page: Some(2),
                truncated: true,
                pages_missing: false,
                last_index: Some(1),
                page_count: 3,
                pages_digest: pages_digest([(0, "FAKE a"), (1, "FAKE b")]),
            },
        );
        let pick_id = picks.store_text_export(
            picks.session(),
            record,
            tauri_plugin_fs::FilePath::Path(destination.clone()),
        );
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(picks)
            .build(production_context())
            .unwrap();
        let copy = |text: &str| TextExportCopyRequest {
            record_id: record,
            ticket,
            text: text.to_owned(),
            kept: vec![],
        };

        // A vault identifier still standing: refused with the ranges Save gives, nothing approved.
        let refused = tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            copy("Zorvana"),
            None,
        ))
        .unwrap_or_else(|_| panic!("a refusal is an outcome, not an error"));
        assert!(refused.approved.is_none());
        assert_eq!(refused.hits.len(), 1);
        assert_eq!((refused.hits[0].start, refused.hits[0].end), (0, 7));
        // The same refusal a save gives, over the same text.
        let save_refused = tauri::async_runtime::block_on(vault_export_text_picked(
            app.state(),
            app.state(),
            TextExportPickedRequest {
                record_id: record,
                ticket,
                pick_id,
                text: "Zorvana".to_owned(),
                kept: vec![],
            },
            None,
        ))
        .unwrap_or_else(|_| panic!("a refusal is an outcome, not an error"));
        assert!(!save_refused.saved);
        assert_eq!(
            save_refused
                .hits
                .iter()
                .map(|hit| (hit.start, hit.end))
                .collect::<Vec<_>>(),
            refused
                .hits
                .iter()
                .map(|hit| (hit.start, hit.end))
                .collect::<Vec<_>>()
        );
        assert!(!destination.exists());
        // A text over the size limit is an error for both, before the ticket is looked at.
        let too_large = "x".repeat(MAX_EXPORT_TEXT_BYTES + 1);
        assert!(tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            copy(&too_large),
            None,
        ))
        .is_err());

        // A clean text: the copy is the file a save writes (both build it with
        // `compose_export_text`, here with the cut line of this ticket), and a copy does not use
        // up the ticket: a second copy works.
        let clean = "plain text with no identifier.";
        let approved = tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            copy(clean),
            None,
        ))
        .unwrap_or_else(|_| panic!("a clean text is approved"))
        .approved
        .expect("approved");
        assert_eq!(
            approved,
            compose_export_text(UiLocale::default(), clean, Some(2))
                .unwrap_or_else(|_| { panic!("the file text composes") })
        );
        assert!(approved.contains(clean));
        assert!(approved.ends_with('\n'));
        assert!(!destination.exists(), "a copy writes no file");
        assert!(tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            copy(clean),
            None,
        ))
        .unwrap_or_else(|_| panic!("the ticket survives a copy"))
        .approved
        .is_some());
        // A lock ends the ticket: a copy after it is refused, as a save is.
        store.lock();
        assert!(tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            copy(clean),
            None,
        ))
        .is_err());
        // An unknown ticket is refused as it is for a save.
        assert!(tauri::async_runtime::block_on(vault_export_text_copy(
            app.state(),
            app.state(),
            TextExportCopyRequest {
                record_id: record,
                ticket: Uuid::new_v4(),
                text: clean.to_owned(),
                kept: vec![],
            },
            None,
        ))
        .is_err());
    }

    #[test]
    fn profile_details_ipc_distinguishes_omission_clear_and_invalid_null() {
        let profile = Uuid::new_v4();
        let request = |details| serde_json::json!({"profileId":profile,"details":details,"today":"2026-11-09"});
        let omitted: ProfileDetailsRequest =
            serde_json::from_value(request(serde_json::json!({}))).unwrap();
        assert!(omitted.details.previous_full_names.is_none());
        let cleared: ProfileDetailsRequest =
            serde_json::from_value(request(serde_json::json!({"previousFullNames":[]}))).unwrap();
        assert_eq!(cleared.details.previous_full_names, Some(vec![]));
        assert!(serde_json::from_value::<ProfileDetailsRequest>(request(
            serde_json::json!({"previousFullNames":null})
        ))
        .is_err());
    }

    #[test]
    fn native_text_export_refuses_a_previous_full_name_and_unverifiable_history_without_writing() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("FAKE-vault");
        let destination = temp.path().join("FAKE-export.txt");
        let store = Arc::new(VaultStore::new(root.clone()));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Zorvana", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let record = store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: "FAKE.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.7 FAKE source".to_vec())),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        store.rename_profile(profile, "FAKE Neralis", 3).unwrap();
        // The baseline uses every authoritative current, historical and delivery
        // source. This canary must depend only on the explicit previous-name list.
        let baseline = store.known_identifiers(record).unwrap();
        assert!(
            text_recheck::identifier_hits("Velorina", &baseline.names, &baseline.birth_dates)
                .is_empty()
        );
        assert!(
            !text_recheck::identifier_hits("Neralis", &baseline.names, &baseline.birth_dates)
                .is_empty()
        );
        let now = 1_792_713_600_000;
        store
            .update_profile_details(
                profile,
                vault::ProfileDetails {
                    previous_full_names: Some(vec!["FAKE Velorina Tersovan".into()]),
                    ..Default::default()
                },
                &vault::utc_date_text(now),
                now,
            )
            .unwrap();
        let picks = Arc::new(PendingPicks::default());
        let ticket = picks.store_text(
            picks.session(),
            TextTicket {
                record_id: record,
                cut_after_page: None,
                truncated: false,
                pages_missing: false,
                last_index: Some(0),
                page_count: 1,
                pages_digest: pages_digest([(0, "Velorina")]),
            },
        );
        let pick_id = picks.store_text_export(
            picks.session(),
            record,
            tauri_plugin_fs::FilePath::Path(destination.clone()),
        );
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(picks)
            .build(production_context())
            .unwrap();
        let request = || TextExportPickedRequest {
            record_id: record,
            ticket,
            pick_id,
            text: "Velorina".to_owned(),
            kept: vec![],
        };
        let with_previous = store.known_identifiers(record).unwrap();
        let hits = text_recheck::identifier_hits(
            "Velorina",
            &with_previous.names,
            &with_previous.birth_dates,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].start, hits[0].end), (0, 8));
        let outcome = tauri::async_runtime::block_on(vault_export_text_picked(
            app.state(),
            app.state(),
            request(),
            None,
        ))
        .unwrap_or_else(|_| panic!("FAKE healthy history must permit the identifier check"));
        assert!(!outcome.saved);
        assert_eq!(outcome.hits.len(), 1);
        assert_eq!((outcome.hits[0].start, outcome.hits[0].end), (0, 8));
        assert!(!destination.exists());

        // Only this disposable synthetic vault is damaged. The audit view may
        // retain checked fragments; a privacy check must not certify the gap.
        for entry in std::fs::read_dir(root.join("objects")).unwrap() {
            std::fs::write(entry.unwrap().path(), b"FAKE damaged ciphertext").unwrap();
        }
        assert!(tauri::async_runtime::block_on(vault_export_text_picked(
            app.state(),
            app.state(),
            request(),
            None,
        ))
        .is_err());
        assert!(!destination.exists());
    }
}

#[cfg(test)]
mod navigation_startup_tests {
    use super::*;

    #[test]
    fn startup_replays_only_allowed_navigation_after_installation() {
        let bundled = Url::parse("http://tauri.localhost/").unwrap();
        let outside = Url::parse("https://example.invalid/").unwrap();
        let mut startup = NavigationStartup::default();
        assert!(!startup.permit(&bundled, true));
        assert!(!startup.permit(&outside, false));
        assert_eq!(startup.arm(), Some(bundled.clone()));
        assert!(startup.permit(&bundled, true));
        assert!(!startup.permit(&outside, false));
        assert_eq!(startup.arm(), None);
    }

    #[test]
    fn startup_handles_navigation_queued_until_after_installation() {
        let mut startup = NavigationStartup::default();
        assert_eq!(startup.arm(), None);
        assert!(startup.permit(&Url::parse("http://tauri.localhost/").unwrap(), true));
    }
}

#[cfg(test)]
mod photo_command_tests {
    use super::tests::unlocked_store;
    use super::*;
    use std::io::{Cursor, Write};

    const PASSWORD: &str = "river-azimuth-cobalt-sparrow-934";
    /// What Chromium's canvas encodes (photo.rs tests, testdata/README.md).
    const CANVAS: &[u8] = include_bytes!("../testdata/canvas-photo.jpg");

    /// The canvas JPEG with an Exif block holding a FAKE GPS position after its
    /// JFIF header, as a phone camera's file would have.
    fn tagged() -> Vec<u8> {
        let payload = b"Exif\0\0MM\0\x2a\0\0\0\x08FAKE GPSLatitude 43/1 39/1 12/1 N";
        let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
        [
            &CANVAS[..20],
            &[0xff, 0xe1, length[0], length[1]][..],
            payload,
            &CANVAS[20..],
        ]
        .concat()
    }

    fn target(profile: &str, folders: &str, name: &str) -> Vec<u8> {
        format!(r#"{{"profileId":{profile},"folderIds":{folders},"name":{name}}}"#).into_bytes()
    }

    /// A photo request as the camera window frames it.
    fn framed(target: &[u8], jpeg: &[u8]) -> Vec<u8> {
        let length = u32::try_from(target.len()).unwrap().to_be_bytes();
        [&length[..], target, jpeg].concat()
    }

    fn exported(store: &VaultStore, record: Uuid) -> Vec<u8> {
        let mut bytes = Vec::new();
        store.export(record, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn the_target_says_where_a_photo_goes_and_its_name() {
        let profile = Uuid::new_v4();
        let folder = Uuid::new_v4();
        let id = format!("\"{profile}\"");
        let target_of = |folders: &str, name: &str| photo_target(&target(&id, folders, name));
        assert_eq!(
            target_of(
                &format!("[\"{folder}\"]"),
                "\"Photo, 17 Oct 2026, 3.05 PM.jpg\""
            )
            .unwrap(),
            PhotoTarget {
                profile_id: profile,
                folder_ids: vec![folder],
                name: "Photo, 17 Oct 2026, 3.05 PM.jpg".to_owned(),
            }
        );
        // No folder: My records. Any name in UTF-8.
        let my_records = target_of("[]", "\"Zdjęcie.JPG\"").unwrap();
        assert!(my_records.folder_ids.is_empty());
        assert_eq!(my_records.name, "Zdjęcie.JPG");

        let many = format!(
            "[{}]",
            vec![format!("\"{folder}\""); vault::MAX_FOLDER_ASSIGNMENTS + 1].join(",")
        );
        for (case, json) in [
            ("no profile", target("\"\"", "[]", "\"Photo.jpg\"")),
            (
                "a profile that is not an id",
                target("\"FAKE\"", "[]", "\"Photo.jpg\""),
            ),
            (
                "a folder that is not an id",
                target(&id, "[\"FAKE\"]", "\"Photo.jpg\""),
            ),
            (
                "more folders than a document can be in",
                target(&id, &many, "\"Photo.jpg\""),
            ),
            ("no .jpg", target(&id, "[]", "\"Photo.png\"")),
            ("only .jpg", target(&id, "[]", "\".jpg\"")),
            ("only spaces before .jpg", target(&id, "[]", "\"  .jpg\"")),
            ("a space at the start", target(&id, "[]", "\" Photo.jpg\"")),
            ("text after .jpg", target(&id, "[]", "\"Photo.jpg \"")),
            (
                "a field it does not know",
                format!(r#"{{"profileId":{id},"folderIds":[],"name":"Photo.jpg","x":1}}"#)
                    .into_bytes(),
            ),
            (
                "a field missing",
                format!(r#"{{"profileId":{id},"name":"Photo.jpg"}}"#).into_bytes(),
            ),
            (
                "not UTF-8",
                [&target(&id, "[]", "\"Photo")[..], b"\xff.jpg\"}"].concat(),
            ),
            ("not JSON", b"FAKE".to_vec()),
        ] {
            assert!(
                matches!(photo_target(&json), Err(VaultError::Invalid)),
                "{case}"
            );
        }
    }

    #[test]
    fn a_photo_request_is_its_target_then_the_jpeg() {
        let profile = Uuid::new_v4();
        let json = target(&format!("\"{profile}\""), "[]", "\"Photo.jpg\"");
        let (got, jpeg) = split_photo_request(&framed(&json, CANVAS)).ok().unwrap();
        assert_eq!(got.profile_id, profile);
        assert_eq!(*jpeg, CANVAS);
        let code = |request: &[u8]| split_photo_request(request).err().unwrap().code;
        // Too short for its length, a length over the bound, a length past
        // the end: the framing is wrong.
        assert_eq!(code(&[0, 0, 1]), "photo_body");
        let over = u32::try_from(MAX_PHOTO_TARGET_BYTES + 1)
            .unwrap()
            .to_be_bytes();
        assert_eq!(code(&[&over[..], &json].concat()), "photo_body");
        assert_eq!(code(&[0, 0, 1, 0, b'{']), "photo_body");
        // The target itself is wrong.
        assert_eq!(code(&framed(b"FAKE", CANVAS)), "photo_target");
        // The JPEG over its own limit.
        let large = vec![0_u8; photo::MAX_PHOTO_BYTES + 1];
        assert_eq!(code(&framed(&json, &large)), "not_a_photo");
    }

    #[test]
    fn a_saved_photo_is_cleaned_and_stored_as_an_import_in_the_open_folder() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let folder = store.create_folder(profile, None, "FAKE Cards", 2).unwrap();
        let photo = Zeroizing::new(tagged());
        let outcome = save_photo(
            &store,
            PhotoTarget {
                profile_id: profile,
                folder_ids: vec![folder],
                name: "Photo, 17 Oct 2026, 3.05 PM.jpg".to_owned(),
            },
            photo,
        )
        .unwrap();
        assert_eq!(outcome.imported.len(), 1);
        let snapshot = store.snapshot().unwrap();
        let record = &snapshot.records[0];
        assert_eq!(record.id, outcome.imported[0]);
        assert_eq!(record.display_name, "Photo, 17 Oct 2026, 3.05 PM.jpg");
        assert_eq!(record.folder_ids, [folder]);
        // The vault's format is unchanged: a photo is an import like any other.
        assert_eq!(record.source_label, "Manual import — unverified");
        assert_eq!(record.media_type, "application/octet-stream");
        let stored = exported(&store, record.id);
        assert_eq!(stored, *photo::clean_jpeg(CANVAS).unwrap());
        assert_eq!(record.plaintext_size, stored.len() as u64);
        assert!(!stored.windows(4).any(|window| window == b"Exif"));
        assert!(!stored.windows(4).any(|window| window == b"FAKE"));

        // The same photo again is a duplicate, as an import would be.
        let again = save_photo(
            &store,
            PhotoTarget {
                profile_id: profile,
                folder_ids: Vec::new(),
                name: "Photo, 17 Oct 2026, 3.06 PM.jpg".to_owned(),
            },
            Zeroizing::new(CANVAS.to_vec()),
        )
        .unwrap();
        assert!(again.imported.is_empty());
        assert_eq!(
            again.skipped_duplicates,
            ["Photo, 17 Oct 2026, 3.06 PM.jpg"]
        );
    }

    /// A phone picture, as a test sample: the canvas JPEG (FAKE) with, after its JFIF header, an
    /// Exif block holding a make, an orientation of 6 (turned a quarter) and a pointer to a GPS
    /// block, and a comment with text.
    fn phone_picture() -> Vec<u8> {
        let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
        // IFD0 at 8: Make (ASCII, at 50), Orientation (SHORT) 6, GPSInfo (LONG, at 62).
        tiff.extend_from_slice(&[0, 3]);
        tiff.extend_from_slice(&[0x01, 0x0f, 0, 2, 0, 0, 0, 12, 0, 0, 0, 50]);
        tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
        tiff.extend_from_slice(&[0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 62]);
        tiff.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(tiff.len(), 50);
        tiff.extend_from_slice(b"FAKE Phone\0\0");
        // The GPS IFD: LatitudeRef "N".
        tiff.extend_from_slice(&[0, 1, 0, 1, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0, 0, 0, 0, 0]);
        let mut exif = b"Exif\0\0".to_vec();
        exif.extend_from_slice(&tiff);
        let segment = |code: u8, payload: &[u8]| {
            let mut bytes = vec![0xff, code];
            bytes.extend_from_slice(&(payload.len() as u16 + 2).to_be_bytes());
            bytes.extend_from_slice(payload);
            bytes
        };
        // Past the JFIF header (20 bytes with the start marker) and before the rest.
        let mut bytes = CANVAS[..20].to_vec();
        bytes.extend(segment(0xe1, &exif));
        bytes.extend(segment(0xfe, b"FAKE comment: taken at home %PDF-1.7"));
        bytes.extend_from_slice(&CANVAS[20..]);
        bytes
    }

    #[test]
    fn a_picture_the_patient_picks_is_cleaned_on_import_and_stored_clean() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let picture = phone_picture();
        assert!(picture.windows(10).any(|w| w == b"FAKE Phone"));
        let outcome = store
            .import(
                profile,
                Vec::new(),
                vec![ImportSource {
                    display_name: "IMG_0042.jpg".to_owned(),
                    reader: require_supported_file(Box::new(std::io::Cursor::new(picture)))
                        .unwrap(),
                }],
                now_ms(),
            )
            .unwrap();
        assert_eq!(outcome.imported.len(), 1);
        let record = store.snapshot().unwrap().records[0].clone();
        assert_eq!(record.display_name, "IMG_0042.jpg");
        assert_eq!(record.media_type, "application/octet-stream");
        let stored = exported(&store, record.id);
        // Place, device, comment (and the "%PDF-" in it, which must not make this a PDF) are gone;
        // the orientation is kept, in a block built here.
        for gone in [&b"FAKE Phone"[..], b"FAKE comment", b"%PDF-", b"\x88\x25"] {
            assert!(!stored.windows(gone.len()).any(|w| w == gone), "{gone:?}");
        }
        assert!(stored
            .windows(8)
            .any(|w| w == [b'E', b'x', b'i', b'f', 0, 0, b'M', b'M']));
        assert_eq!(&stored[..2], [0xff, 0xd8]);
        // What the picture view shows is the same cleaned picture.
        let shown = view_photo(&store, record.id).unwrap();
        let bytes = BASE64
            .decode(shown.strip_prefix("data:image/jpeg;base64,").unwrap())
            .unwrap();
        assert_eq!(bytes, stored);
        assert_eq!(record.plaintext_size, stored.len() as u64);
    }

    #[test]
    fn a_file_that_is_not_a_clean_jpeg_is_refused_before_anything_is_staged() {
        let refused =
            |bytes: Vec<u8>| require_supported_file(Box::new(std::io::Cursor::new(bytes))).err();
        // Not a picture or a PDF at all: a GIF (even named .jpg), HEIC, a truncated file of
        // nothing, plain text.
        for other in [
            b"GIF89a FAKE".to_vec(),
            b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec(),
            Vec::new(),
            b"FAKE".to_vec(),
        ] {
            assert!(matches!(refused(other), Some(VaultError::NotPdf)));
        }
        // Starts as a JPEG but is not a whole baseline or progressive picture: cut short, or
        // only the start.
        let whole = phone_picture();
        for bad in [
            whole[..whole.len() - 2].to_vec(),
            whole[..200].to_vec(),
            vec![0xff, 0xd8, 0xff],
        ] {
            assert!(matches!(refused(bad), Some(VaultError::NotPhoto)));
        }
        // Over a photo's size: refused, however it starts.
        let mut huge = vec![0xff, 0xd8, 0xff, 0xe0];
        huge.resize(photo::MAX_PHOTO_BYTES + 10, 0);
        assert!(matches!(refused(huge), Some(VaultError::NotPhoto)));
    }

    /// A PNG as a patient might bring it, as a test sample: a 2 by 2 picture with, after its
    /// header, text with a FAKE place, time and camera, an Exif block and a time chunk, and bytes
    /// after its end.
    fn dirty_png() -> Vec<u8> {
        use crate::photo_png::tests::{chunk, file, header, pixels};
        let mut bytes = file(&[
            header(2, 2, 8, 2),
            chunk(b"tEXt", b"Location\0FAKE place 51.05,-114.07"),
            chunk(b"zTXt", b"Comment\0\0FAKE camera Phone X"),
            chunk(b"eXIf", b"MM\0*\0\0\0\x08FAKE Make GPS"),
            chunk(b"tIME", &[7, 234, 11, 25, 12, 30, 0]),
            chunk(b"IDAT", &pixels()),
            chunk(b"IEND", &[]),
        ]);
        bytes.extend_from_slice(b"FAKE hidden after the end");
        bytes
    }

    #[test]
    fn a_png_the_patient_picks_is_cleaned_on_import_stored_clean_and_named_png() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let picture = dirty_png();
        let (kind, reader) =
            open_supported_file(Box::new(std::io::Cursor::new(picture.clone()))).unwrap();
        assert_eq!(kind, Some(photo::PictureKind::Png));
        // A name with no suffix of its own gets the one of what it is, and a name that has it
        // keeps it.
        let (a, b) = (
            picture_import_name("Screenshot 2026-11-25".to_owned(), kind),
            picture_import_name("Screenshot.PNG".to_owned(), kind),
        );
        assert_eq!(
            (a.as_str(), b.as_str()),
            ("Screenshot 2026-11-25.png", "Screenshot.PNG")
        );
        let outcome = store
            .import(
                profile,
                Vec::new(),
                vec![ImportSource {
                    display_name: a,
                    reader,
                }],
                now_ms(),
            )
            .unwrap();
        assert_eq!(outcome.imported.len(), 1);
        let record = store.snapshot().unwrap().records[0].clone();
        assert_eq!(record.display_name, "Screenshot 2026-11-25.png");
        let stored = exported(&store, record.id);
        for gone in [
            &b"FAKE"[..],
            b"Location",
            b"tEXt",
            b"zTXt",
            b"eXIf",
            b"tIME",
            b"hidden",
        ] {
            assert!(!stored.windows(gone.len()).any(|w| w == gone), "{gone:?}");
        }
        assert_eq!(&stored[..8], &crate::photo_png::PNG_SIGNATURE);
        // The vault knows it is a picture, which kind, and shows exactly what it stored.
        assert_eq!(
            photo_kind(&store, record.id).unwrap(),
            Some(photo::PictureKind::Png)
        );
        let shown = view_photo(&store, record.id).unwrap();
        let bytes = BASE64
            .decode(shown.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert_eq!(bytes, stored);
        // A rename keeps a PNG a `.png`, and refuses a suffix that says another kind.
        rename_document(&store, record.id, "Letter.png").unwrap();
        for wrong in ["Letter.jpg", "Letter.jpeg", "Letter", ".png", "Letter.pdf"] {
            assert!(
                matches!(
                    rename_document(&store, record.id, wrong),
                    Err(VaultError::Invalid)
                ),
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_picture_shared_while_locked_is_sealed_and_comes_out_of_the_inbox_cleaned_and_named() {
        // The sealed inbox (#420) adapted to pictures (#492): a JPEG or PNG shared while myCarlos
        // is locked is sealed like a PDF, and imported through the same check and cleaning as one
        // received while unlocked, so what is stored carries no place, time or camera.
        let vault_id = Uuid::from_u128(0x11);
        let keys = sealed_inbox::InboxKeys::derive(&[7_u8; 32], vault_id).unwrap();
        // The same list as the import test above: the make, the comment (and the "%PDF-" in it),
        // and the GPS tag. Not "Exif": the cleaned JPEG keeps an orientation-only Exif block.
        let jpeg_secrets: &[&[u8]] = &[
            b"FAKE Phone",
            b"FAKE comment",
            b"taken at home",
            b"%PDF-",
            b"\x88\x25",
        ];
        let png_secrets: &[&[u8]] = &[b"FAKE", b"Location", b"tEXt", b"zTXt", b"eXIf", b"tIME"];
        for (name, expected_name, picture, secrets) in [
            ("IMG_0042", "IMG_0042.jpg", phone_picture(), jpeg_secrets),
            ("Screenshot", "Screenshot.png", dirty_png(), png_secrets),
        ] {
            let contains =
                |bytes: &[u8], part: &[u8]| bytes.windows(part.len()).any(|window| window == part);
            for secret in secrets {
                assert!(contains(&picture, secret), "the fixture lacks {secret:?}");
            }
            let temp = tempfile::tempdir().unwrap();
            let folder = inbox_folder::InboxFolder::new(temp.path(), vault_id);
            let sealed = folder
                .seal(
                    keys.public(),
                    Box::new(std::io::Cursor::new(picture.clone())),
                    name,
                    sealed_inbox::Source::Shared,
                    Some(picture.len() as u64),
                    1_800_000_000,
                    &|| false,
                )
                .unwrap();
            let bad = Arc::new(Mutex::new(std::collections::HashSet::new()));
            let mut source = open_sealed_source(
                temp.path(),
                vault_id,
                &keys,
                sealed.item_id,
                name.to_owned(),
                &bad,
            )
            .unwrap();
            let mut cleaned = Vec::new();
            std::io::Read::read_to_end(&mut source.reader, &mut cleaned).unwrap();
            assert_ne!(
                cleaned, picture,
                "{name}: the picture came out as it went in"
            );
            for secret in secrets {
                assert!(
                    !contains(&cleaned, secret),
                    "{name}: {secret:?} is still there"
                );
            }
            assert_eq!(source.display_name, expected_name);
            assert!(
                bad.lock().unwrap().is_empty(),
                "{name}: a good item was marked bad"
            );
        }
    }

    #[test]
    fn a_png_that_is_damaged_animated_or_too_large_is_refused_before_anything_is_staged() {
        use crate::photo_png::tests::{chunk, file, header, plain};
        let refused =
            |bytes: Vec<u8>| require_supported_file(Box::new(std::io::Cursor::new(bytes))).err();
        let whole = dirty_png();
        let mut animated = plain();
        animated.insert(1, chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]));
        let mut huge = plain();
        huge[0] = header(60_000, 60_000, 8, 2);
        let mut no_data = plain();
        no_data.remove(1);
        for bad in [
            whole[..whole.len() - 30].to_vec(),
            whole[..20].to_vec(),
            b"\x89PNG\r\n\x1a\n".to_vec(),
            file(&animated),
            file(&huge),
            file(&no_data),
        ] {
            assert!(matches!(refused(bad), Some(VaultError::NotPhoto)));
        }
        // Over a photo's size, however it starts.
        let mut over = file(&plain());
        over.resize(photo::MAX_PHOTO_BYTES + 10, 0);
        assert!(matches!(refused(over), Some(VaultError::NotPhoto)));
    }

    #[test]
    fn a_picture_is_named_for_what_it_is_and_never_as_a_pdf() {
        use photo::PictureKind::{Jpeg, Png};
        let named = |name: &str, kind| picture_import_name(name.to_owned(), kind);
        // A PDF's name is not touched.
        assert_eq!(named("Scan", None), "Scan");
        assert_eq!(named("Letter.pdf", None), "Letter.pdf");
        for (name, kind, want) in [
            ("IMG_1.jpg", Some(Jpeg), "IMG_1.jpg"),
            ("IMG_1.JPEG", Some(Jpeg), "IMG_1.JPEG"),
            ("IMG_1", Some(Jpeg), "IMG_1.jpg"),
            ("shot.png", Some(Jpeg), "shot.png.jpg"),
            ("shot.png", Some(Png), "shot.png"),
            ("shot.jpg", Some(Png), "shot.jpg.png"),
            ("shot", Some(Png), "shot.png"),
            (".png", Some(Png), ".png.png"),
            ("Imported document.pdf", Some(Png), "Imported picture.png"),
            ("Imported document.pdf", Some(Jpeg), "Imported picture.jpg"),
        ] {
            assert_eq!(named(name, kind), want, "{name}");
        }
    }

    #[test]
    fn a_pdf_still_streams_in_as_it_is_and_a_jpeg_is_never_taken_for_one() {
        // A picture with "%PDF-" in its first bytes is a picture (cleaned), never a PDF kept raw.
        let mut sneaky = vec![0xff, 0xd8, 0xff, 0xfe, 0, 12];
        sneaky.extend_from_slice(b"%PDF-1.7 FA");
        assert!(matches!(
            require_supported_file(Box::new(std::io::Cursor::new(sneaky))).err(),
            Some(VaultError::NotPhoto)
        ));
        // A PDF whose own bytes include a JPEG later on is still a PDF, unchanged.
        let mut pdf = b"%PDF-1.7\n".to_vec();
        pdf.extend_from_slice(CANVAS);
        let mut kept = Vec::new();
        std::io::Read::read_to_end(
            &mut require_supported_file(Box::new(std::io::Cursor::new(pdf.clone()))).unwrap(),
            &mut kept,
        )
        .unwrap();
        assert_eq!(kept, pdf);
    }

    #[test]
    fn native_localization_generated_photo_names_survive_store_reopen_exactly() {
        for locale in [
            UiLocale::En,
            UiLocale::Fr,
            UiLocale::Es,
            UiLocale::Pl,
            UiLocale::PtBr,
            UiLocale::ZhCn,
            UiLocale::ZhTw,
        ] {
            let temp = tempfile::tempdir().unwrap();
            let (store, profile) = unlocked_store(&temp);
            let name = locale
                .render_raw(
                    MessageId::InterfacePhotoName,
                    &[("date", "Oct 17, 2026"), ("time", "3.05 PM")],
                )
                .unwrap();
            assert!(!name.chars().any(|c| matches!(c, '\u{2066}'..='\u{2069}')));
            let json = serde_json::to_vec(&serde_json::json!({
                "profileId": profile, "folderIds": [], "name": name,
            }))
            .unwrap();
            let target = photo_target(&json).unwrap();
            assert_eq!(target.name.as_bytes(), name.as_bytes());
            let outcome = save_photo(&store, target, Zeroizing::new(CANVAS.to_vec())).unwrap();
            assert_eq!(outcome.imported.len(), 1);
            store.lock();
            store.unlock(PASSWORD).unwrap();
            let snapshot = store.snapshot().unwrap();
            let record = snapshot
                .records
                .iter()
                .find(|r| r.id == outcome.imported[0])
                .unwrap();
            assert_eq!(record.display_name.as_bytes(), name.as_bytes());
            assert_eq!(
                exported(&store, record.id),
                *photo::clean_jpeg(CANVAS).unwrap()
            );
        }
    }

    #[test]
    fn a_photo_that_is_not_a_jpeg_or_a_locked_vault_saves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let target = || PhotoTarget {
            profile_id: profile,
            folder_ids: Vec::new(),
            name: "Photo.jpg".to_owned(),
        };
        for bytes in [
            b"%PDF-1.7 FAKE".to_vec(),
            CANVAS[..CANVAS.len() - 2].to_vec(),
            Vec::new(),
        ] {
            assert!(matches!(
                save_photo(&store, target(), Zeroizing::new(bytes)),
                Err(VaultError::NotPhoto)
            ));
        }
        assert!(store.snapshot().unwrap().records.is_empty());
        store.lock();
        assert!(matches!(
            save_photo(&store, target(), Zeroizing::new(CANVAS.to_vec())),
            Err(VaultError::Locked)
        ));
    }

    #[test]
    fn renaming_a_photo_keeps_its_jpeg_type_and_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let outcome = save_photo(
            &store,
            PhotoTarget {
                profile_id: profile,
                folder_ids: Vec::new(),
                name: "Photo.jpg".to_owned(),
            },
            Zeroizing::new(CANVAS.to_vec()),
        )
        .unwrap();
        let id = outcome.imported[0];
        let before = exported(&store, id);
        for name in [
            "Holiday.png",
            "Holiday.pdf",
            "Holiday",
            ".jpg",
            "../Holiday.jpg",
            "Holiday\\scan.jpg",
        ] {
            assert!(
                matches!(rename_document(&store, id, name), Err(VaultError::Invalid)),
                "{name:?}"
            );
            assert_eq!(store.export_name(id).unwrap(), "Photo.jpg");
        }
        for name in ["Holiday.jpg", "Holiday.JPG", "Holiday.jpeg", "Holiday.JPEG"] {
            rename_document(&store, id, name).unwrap();
            assert_eq!(store.export_name(id).unwrap(), name);
            assert_eq!(exported(&store, id), before);
        }
    }

    #[test]
    fn photo_rename_checks_bytes_without_changing_other_document_rules() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let ids = store
            .import(
                profile,
                Vec::new(),
                vec![
                    ImportSource {
                        display_name: "Legacy photo.png".to_owned(),
                        reader: Box::new(Cursor::new(CANVAS.to_vec())),
                    },
                    ImportSource {
                        display_name: "Other.jpg".to_owned(),
                        reader: Box::new(Cursor::new(b"ordinary non-JPEG file")),
                    },
                    ImportSource {
                        display_name: "Letter.pdf".to_owned(),
                        reader: Box::new(Cursor::new(b"%PDF-1.7 FAKE")),
                    },
                ],
                2,
            )
            .unwrap()
            .imported;
        assert!(matches!(
            rename_document(&store, ids[0], "New.png"),
            Err(VaultError::Invalid)
        ));
        rename_document(&store, ids[0], "Repaired.jpg").unwrap();
        assert_eq!(exported(&store, ids[0]), CANVAS);
        rename_document(&store, ids[1], "Other.png").unwrap();
        rename_document(&store, ids[2], "Renamed.pdf").unwrap();
        assert!(matches!(
            rename_document(&store, ids[2], "Renamed.png"),
            Err(VaultError::Invalid)
        ));
    }

    #[test]
    fn an_unknown_unreadable_file_keeps_its_metadata_only_rename_policy() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let id = store
            .import(
                profile,
                Vec::new(),
                vec![ImportSource {
                    display_name: "Other.txt".to_owned(),
                    reader: Box::new(Cursor::new(b"ordinary non-JPEG file")),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        // Only the document stops authenticating; its history remains intact.
        // Existing metadata-only renames do not decrypt its contents.
        let path = vault::record_object_path_for_test(&store, id);
        let mut bytes = std::fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(path, bytes).unwrap();
        assert!(is_photo(&store, id).is_err());
        store.rename_record(id, "Other.before").unwrap();
        rename_document(&store, id, "Other.png").unwrap();
        assert_eq!(
            store.snapshot().unwrap().records[0].display_name,
            "Other.png"
        );
    }

    #[test]
    fn the_photo_view_goes_by_the_bytes_and_drops_their_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let sources = vec![
            // A JPEG renamed with no extension is still a photo.
            ImportSource {
                display_name: "FAKE insurance card".to_owned(),
                reader: Box::new(Cursor::new(tagged())),
            },
            ImportSource {
                display_name: "FAKE results.jpg".to_owned(),
                reader: Box::new(Cursor::new(b"%PDF-1.7 FAKE results".to_vec())),
            },
            ImportSource {
                display_name: "FAKE cut off.jpg".to_owned(),
                reader: Box::new(Cursor::new(CANVAS[..CANVAS.len() - 2].to_vec())),
            },
        ];
        let ids = store
            .import(profile, Vec::new(), sources, 2)
            .unwrap()
            .imported;

        let url = view_photo(&store, ids[0]).unwrap();
        let shown = BASE64
            .decode(url.strip_prefix("data:image/jpeg;base64,").unwrap())
            .unwrap();
        // Shown as a picture the patient brought is: the canvas photo's plain colour profile
        // stays, the tagged Exif (place) does not.
        assert_eq!(shown, *photo::clean_picture(CANVAS).unwrap());
        assert!(!shown.windows(3).any(|w| w == b"GPS"));
        // What is stored is not changed by viewing it.
        assert_eq!(exported(&store, ids[0]), tagged());

        for id in &ids[1..] {
            assert!(matches!(view_photo(&store, *id), Err(VaultError::NotPhoto)));
        }
        assert!(matches!(
            view_photo(&store, Uuid::new_v4()),
            Err(VaultError::NotFound)
        ));
        store.lock();
        assert!(matches!(
            view_photo(&store, ids[0]),
            Err(VaultError::Locked)
        ));
    }

    #[test]
    fn the_details_check_reads_only_a_files_first_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let files: [(&str, Vec<u8>); 5] = [
            ("FAKE insurance card", tagged()),
            ("FAKE results.jpg", b"%PDF-1.7 FAKE results".to_vec()),
            ("FAKE two bytes", vec![0xff, 0xd8]),
            ("FAKE empty", Vec::new()),
            ("FAKE cut off", CANVAS[..CANVAS.len() - 2].to_vec()),
        ];
        let sources = files
            .iter()
            .map(|(name, bytes)| ImportSource {
                display_name: (*name).to_owned(),
                reader: Box::new(Cursor::new(bytes.clone())),
            })
            .collect();
        let ids = store
            .import(profile, Vec::new(), sources, 2)
            .unwrap()
            .imported;
        let checked: Vec<bool> = ids
            .iter()
            .map(|id| is_photo(&store, *id).unwrap())
            .collect();
        // A JPEG with no extension is a photo; a PDF named ".jpg" is not.
        assert_eq!(checked, [true, false, false, false, true]);
        // The check goes by the first bytes only: the view checks the rest.
        assert!(matches!(
            view_photo(&store, ids[4]),
            Err(VaultError::NotPhoto)
        ));
        assert!(matches!(
            is_photo(&store, Uuid::new_v4()),
            Err(VaultError::NotFound)
        ));
        store.lock();
        assert!(matches!(is_photo(&store, ids[0]), Err(VaultError::Locked)));

        // It stops the export once it has three bytes.
        let mut start = FileStartN::<3>::default();
        assert_eq!(start.write(&[0xff]).unwrap(), 1);
        assert!(start.write(&[0xd8, 0xff, 0xe0, 0x00]).is_err());
        assert!(start.complete());
        assert_eq!(start.bytes, photo::JPEG_START);
    }

    #[test]
    fn the_photo_buffer_stops_at_the_first_bytes_that_are_not_a_jpeg_or_past_the_cap() {
        let mut pdf = PhotoBuffer::default();
        assert!(pdf.write(b"%PDF-1.7").is_err());
        assert!(pdf.refused);
        // One byte at a time, as far as the bytes go.
        let mut jpeg = PhotoBuffer::default();
        for byte in &CANVAS[..3] {
            assert_eq!(jpeg.write(&[*byte]).unwrap(), 1);
        }
        let mut wrong_third = PhotoBuffer::default();
        assert!(wrong_third.write(&[0xff, 0xd8]).is_ok());
        assert!(wrong_third.write(&[0x00]).is_err());
        assert!(wrong_third.refused);

        let mut large = PhotoBuffer::default();
        let chunk = vec![0_u8; 1024 * 1024];
        large.write_all(&CANVAS[..3]).unwrap();
        while large.bytes.len() + chunk.len() <= photo::MAX_PHOTO_BYTES {
            large.write_all(&chunk).unwrap();
        }
        assert!(!large.refused);
        let room = photo::MAX_PHOTO_BYTES - large.bytes.len();
        large.write_all(&chunk[..room]).unwrap();
        assert_eq!(large.bytes.len(), photo::MAX_PHOTO_BYTES);
        assert!(large.write(&[0]).is_err());
        assert!(large.refused);
    }

    #[test]
    fn a_photo_arrives_as_raw_bytes_or_as_postmessage_numbers() {
        use tauri::ipc::InvokeBody;
        let jpeg = vec![0xff_u8, 0xd8, 0xff, 0x00, 0x10];
        // The custom protocol: the raw body.
        assert_eq!(
            *photo_bytes_within(&InvokeBody::Raw(jpeg.clone()), 8)
                .ok()
                .unwrap(),
            jpeg
        );
        // postMessage (Android always, Windows after a fallback): numbers.
        let numbers = InvokeBody::Json(serde_json::json!([255, 216, 255, 0, 16]));
        assert_eq!(*photo_bytes_within(&numbers, 8).ok().unwrap(), jpeg);
        // Over the limit either way: refused before anything is copied.
        for body in [
            InvokeBody::Raw(vec![0; 9]),
            InvokeBody::Json(serde_json::json!([0, 0, 0, 0, 0, 0, 0, 0, 0])),
        ] {
            assert_eq!(
                photo_bytes_within(&body, 8).unwrap_err().code,
                "not_a_photo"
            );
        }
        // Anything else is not a photo's bytes.
        for body in [
            serde_json::json!([256]),
            serde_json::json!([-1]),
            serde_json::json!([1.5]),
            serde_json::json!(["ff"]),
            serde_json::json!({ "0": 255 }),
            serde_json::json!(null),
        ] {
            assert_eq!(
                photo_bytes_within(&InvokeBody::Json(body), 8)
                    .unwrap_err()
                    .code,
                "photo_body"
            );
        }
    }

    #[test]
    fn an_explained_sentence_must_be_from_pages_shown_for_that_document() {
        let shown = ShownPages::default();
        let (here, other, session) = (Uuid::from_u128(1), Uuid::from_u128(2), 7);
        let accepts = |session: u64, record: Uuid, term: &str, context: &str| {
            shown
                .accept(session, record, term, context)
                .map(|sentence| sentence.to_string())
        };
        shown.note(
            &|| session,
            session,
            here,
            0,
            "FAKE Patient\n  has a   fake\tcondition. Next sentence.",
            "FAKE Patient has a fake condition. Next sentence.",
        );
        // As the reader cuts it from the page, with the page's own line breaks and spacing: what
        // comes back is the sentence collapsed, which is what is asked and filed.
        assert_eq!(
            accepts(session, here, "fake", "has a fake condition.").as_deref(),
            Some("has a fake condition.")
        );
        assert_eq!(
            accepts(
                session,
                here,
                "FAKE condition",
                "FAKE Patient\nhas a   fake condition."
            )
            .as_deref(),
            Some("FAKE Patient has a fake condition.")
        );
        assert_eq!(
            accepts(session, here, "next", "  Next sentence.  ").as_deref(),
            Some("Next sentence.")
        );
        // The term may be typed in another case, or across the page's line break.
        assert!(accepts(session, here, "HAS A FAKE", "has a fake condition.").is_some());
        assert!(accepts(session, here, "fake\n condition", "has a fake condition.").is_some());
        // Nothing to mislead with: an empty sentence, whatever the term.
        assert_eq!(accepts(session, here, "anything", "").as_deref(), Some(""));
        assert_eq!(
            accepts(session, here, "anything", " \n ").as_deref(),
            Some("")
        );
        // A Greek capital sigma at the end of a word folds as the reader folds it (to σ), so a
        // term found on the page is not refused for the context's final-sigma form.
        shown.note(
            &|| session,
            session,
            other,
            0,
            "ΟΔΥΣΣΕΑΣ ΟΔΥΣΣΕΑΣ.",
            "ΟΔΥΣΣΕΑΣ ΟΔΥΣΣΕΑΣ.",
        );
        assert!(accepts(session, other, "οδυσσεασ", "ΟΔΥΣΣΕΑΣ ΟΔΥΣΣΕΑΣ.").is_some());
        shown.forget_record(other);
        // A sentence that does not hold the term is refused, though it is the page's own.
        assert!(accepts(session, here, "pneumonia", "has a fake condition.").is_none());
        // Words the pages never held, a sentence stitched from two, another document's pages, and
        // another session's.
        assert!(accepts(session, here, "fake", "has a different fake condition.").is_none());
        assert!(accepts(session, here, "fake", "fake condition. Another sentence.").is_none());
        assert!(accepts(
            session,
            here,
            "fake",
            "has a fake condition. Next sentence. And more."
        )
        .is_none());
        assert!(accepts(session, other, "fake", "has a fake condition.").is_none());
        assert!(accepts(session + 1, here, "fake", "has a fake condition.").is_none());
        // The page's text is checked as it is: case matters in the sentence.
        assert!(accepts(session, here, "fake", "HAS A FAKE CONDITION.").is_none());
        // A page shown again replaces itself; another session's pages go on a new note.
        shown.note(
            &|| session,
            session,
            here,
            0,
            "FAKE changed page.",
            "FAKE changed page.",
        );
        assert!(accepts(session, here, "fake", "has a fake condition.").is_none());
        assert!(accepts(session, here, "changed", "FAKE changed page.").is_some());
        shown.note(
            &|| session + 1,
            session + 1,
            here,
            1,
            "FAKE next session.",
            "FAKE next session.",
        );
        assert!(accepts(session, here, "changed", "FAKE changed page.").is_none());
        assert!(accepts(session + 1, here, "next", "FAKE next session.").is_some());
        // A document hidden, and a lock, forget what was shown.
        shown.forget_record(here);
        assert!(accepts(session + 1, here, "next", "FAKE next session.").is_none());
        shown.note(
            &|| session + 1,
            session + 1,
            here,
            1,
            "FAKE again.",
            "FAKE again.",
        );
        shown.clear();
        assert!(accepts(session + 1, here, "again", "FAKE again.").is_none());
    }

    #[test]
    fn a_page_shown_after_a_lock_has_ended_its_session_is_not_remembered() {
        let shown = ShownPages::default();
        let record = Uuid::from_u128(4);
        // The page was drawn in session 5; by the time it is noted the vault is in session 6.
        shown.note(&|| 6, 5, record, 0, "FAKE late page.", "FAKE late page.");
        assert!(shown.list().is_empty());
        assert!(shown.accept(5, record, "late", "FAKE late page.").is_none());
        assert!(shown.accept(6, record, "late", "FAKE late page.").is_none());
        // Through the real path: a clear ends the session first, so a note after it is dropped.
        let picks = PendingPicks::default();
        let before = picks.session();
        picks.clear();
        let page = ViewedPage {
            page_count: 1,
            width: 1,
            height: 1,
            image: String::new(),
            text: "FAKE page text".into(),
            readable_text: "FAKE page text".into(),
        };
        picks.note_shown_page(before, record, 0, &page);
        assert!(picks
            .explain_context(before, record, "page", "FAKE page text")
            .is_none());
        assert!(picks
            .explain_context(picks.session(), record, "page", "FAKE page text")
            .is_none());
        picks.note_shown_page(picks.session(), record, 0, &page);
        assert!(picks
            .explain_context(picks.session(), record, "page", "FAKE page text")
            .is_some());
        // Hiding the document forgets its pages.
        picks.forget_texts_for(record);
        assert!(picks
            .explain_context(picks.session(), record, "page", "FAKE page text")
            .is_none());
    }

    #[test]
    fn the_pages_shown_are_bounded_and_the_oldest_go_first() {
        let shown = ShownPages::default();
        let record = Uuid::from_u128(3);
        for page in 0..(MAX_SHOWN_PAGES as u32 + 5) {
            let text = format!("FAKE page number {page}.");
            shown.note(&|| 1, 1, record, page, &text, &text);
        }
        assert_eq!(shown.list().len(), MAX_SHOWN_PAGES);
        assert!(shown
            .accept(1, record, "number", "FAKE page number 0.")
            .is_none());
        assert!(shown
            .accept(1, record, "number", "FAKE page number 36.")
            .is_some());
        // Size is bounded too (in bytes), and the page just shown always stays.
        let big = "x".repeat(MAX_SHOWN_BYTES);
        shown.note(&|| 1, 1, record, 99, &big, "");
        assert_eq!(shown.list().len(), 1);
        assert!(shown.accept(1, record, "xx", "xxxx").is_some());
    }

    #[test]
    fn explaining_for_a_document_checks_its_sentence_against_the_pages_shown_first() {
        let source = include_str!("lib.rs");
        let body = |command: &str| {
            let body = source.split(command).nth(1).unwrap();
            body[..body.find("\n}\n").unwrap()].to_owned()
        };
        // Before the model is asked anything, and before anything is kept, and what is asked
        // is the collapsed sentence.
        let explain = body("async fn ai_explain(");
        let checked = explain.find("explain_context(").unwrap();
        assert!(checked < explain.find("run_ai(").unwrap());
        assert!(explain.contains("request.context = std::mem::take(&mut *sentence)"));
        // What the reader is shown is noted only from a page native really drew.
        let view = body("async fn vault_view_page(");
        assert!(view.contains("note_shown_page("));
        assert!(view.find("note_shown_page(").unwrap() > view.find("ticket.is_current()").unwrap());
        // A hidden document is not drawn at all.
        assert!(view.contains("record.hidden.is_some()"));
        // Hiding a document, one or several, forgets its pages and stops a page being drawn.
        for command in [
            "async fn vault_hide_record(",
            "async fn vault_hide_unavailable_records(",
        ] {
            let hide = body(command);
            assert!(hide.contains("forget_texts_for("), "{command}");
            assert!(hide.contains("pdf_view::cancel_views()"), "{command}");
        }
    }

    #[test]
    fn one_received_file_that_is_gone_or_not_a_pdf_never_holds_back_the_others() {
        let source = || ImportSource {
            display_name: "FAKE.pdf".into(),
            reader: Box::new(std::io::empty()),
        };
        assert!(matches!(
            sort_received_open(Ok(source())),
            Ok(ReceivedOpen::Source(_))
        ));
        assert!(matches!(
            sort_received_open(Err(VaultError::NotPdf)),
            Ok(ReceivedOpen::NotPdf)
        ));
        // Moved or deleted while the vault was locked, no longer a regular file, or unreadable
        // (a dead `content://` grant, a refused permission, an I/O error): that file only.
        for gone in [
            VaultError::NotFound,
            VaultError::Invalid,
            VaultError::Storage,
        ] {
            assert!(matches!(
                sort_received_open(Err(gone)),
                Ok(ReceivedOpen::Unreadable)
            ));
        }
        // The vault failing is not the file's fault: the batch fails and every file keeps
        // waiting.
        for failure in [VaultError::Locked, VaultError::RecoveryMode] {
            assert!(sort_received_open(Err(failure)).is_err());
        }
    }

    /// A reader of one received file for the tests: its bytes, and optionally an error after the
    /// first read (a bad sector, a provider failing mid-stream).
    struct Bytes {
        data: std::io::Cursor<Vec<u8>>,
        fail_after_first: bool,
        read_once: bool,
        /// The first read is interrupted (and succeeds when tried again).
        interrupt_first: bool,
    }

    impl std::io::Read for Bytes {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.interrupt_first && !self.read_once {
                self.read_once = true;
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            if self.fail_after_first && self.read_once {
                return Err(std::io::Error::other("FAKE bad sector"));
            }
            self.read_once = true;
            let wanted = if self.fail_after_first {
                buf.len().min(8)
            } else {
                buf.len()
            };
            self.data.read(&mut buf[..wanted])
        }
    }

    // ----- the sealed inbox at unlock (#49 stage 3, part B) -----

    /// An unlocked vault, the app's data folder beside it, and the vault's inbox keys.
    fn sealed_world(
        temp: &tempfile::TempDir,
    ) -> (
        VaultStore,
        std::path::PathBuf,
        Uuid,
        sealed_inbox::InboxKeys,
    ) {
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Patient", 1).unwrap();
        let (vault_id, keys) = store.inbox_keys().unwrap();
        (store, temp.path().join("data"), vault_id, keys)
    }

    fn sealed_pdf(
        base: &std::path::Path,
        vault_id: Uuid,
        keys: &sealed_inbox::InboxKeys,
        name: &str,
    ) -> (sealed_inbox::ItemId, Vec<u8>) {
        let data = format!("%PDF-1.4 FAKE {name} {}", "x".repeat(3000)).into_bytes();
        let sealed = inbox_folder::InboxFolder::new(base, vault_id)
            .seal(
                keys.public(),
                Box::new(std::io::Cursor::new(data.clone())),
                name,
                sealed_inbox::Source::Shared,
                Some(data.len() as u64),
                now_ms() / 1000,
                &|| false,
            )
            .unwrap();
        (sealed.item_id, data)
    }

    /// What an unlock does for the inbox, against the real store: the pending items, offered in the
    /// received list as `reconcile_sealed_inbox` does.
    fn unlock_reconcile(store: &VaultStore, base: &std::path::Path) -> inbox_folder::UnlockReport {
        let unlock = store.begin_inbox_check().unwrap().unwrap();
        inbox_folder::InboxFolder::new(base, unlock.vault_id)
            .reconcile_at_unlock(&unlock.keys, now_ms() / 1000, &|id| {
                unlock.record_ids.contains(&id)
            })
            .unwrap()
    }

    fn sealed_file(item: sealed_inbox::ItemId, name: &str) -> (Uuid, received::ReceivedFile) {
        (
            Uuid::new_v4(),
            received::ReceivedFile {
                source: received::ReceivedSource::Inbox(item),
                name: name.to_owned(),
            },
        )
    }

    fn no_other_source(_: received::ReceivedFile) -> Result<ImportSource, VaultError> {
        Err(VaultError::NotFound)
    }

    #[test]
    fn a_sealed_item_is_added_to_shared_with_its_derived_id_and_deleted_only_after_the_commit() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, data) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        let report = unlock_reconcile(&store, &base);
        assert_eq!(report.pending.len(), 1);
        assert_eq!(report.pending[0].item_id, item);
        assert!(folder.item_path(&item).exists(), "kept until the commit");
        // The unlock changed nothing in the vault: no record, and no plaintext anywhere.
        assert!(store.snapshot().unwrap().records.is_empty());
        let outcome = accept_received_files(
            &store,
            Some(&base),
            vec![sealed_file(item, "FAKE letter.pdf")],
            no_other_source,
        )
        .unwrap();
        assert_eq!(outcome.imported.len(), 1);
        // The record is the vault's id for the item, in Shared with me, and holds the file.
        assert_eq!(outcome.imported[0], keys.record_id(&item));
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.records.len(), 1);
        assert_eq!(
            snapshot.records[0].profile_id,
            store.shared_profile().unwrap()
        );
        assert_eq!(snapshot.records[0].display_name, "FAKE letter.pdf");
        assert_eq!(exported(&store, snapshot.records[0].id), data);
        // And only now is the item gone.
        assert!(!folder.item_path(&item).exists());
    }

    #[test]
    fn a_crash_between_the_commit_and_the_delete_imports_once_and_deletes_at_the_next_unlock() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        let before_delete = std::fs::read(folder.item_path(&item)).unwrap();
        unlock_reconcile(&store, &base);
        accept_received_files(
            &store,
            Some(&base),
            vec![sealed_file(item, "FAKE letter.pdf")],
            no_other_source,
        )
        .unwrap();
        // The crash: the commit happened and the delete was lost.
        std::fs::write(folder.item_path(&item), &before_delete).unwrap();
        // The same confirmed item imported again (the list still held it): found already there.
        let again = accept_received_files(
            &store,
            Some(&base),
            vec![sealed_file(item, "FAKE letter.pdf")],
            no_other_source,
        )
        .unwrap();
        assert!(again.imported.is_empty());
        assert_eq!(again.skipped_duplicates.len(), 1);
        assert_eq!(
            store.snapshot().unwrap().records.len(),
            1,
            "once, not twice"
        );
        assert!(!folder.item_path(&item).exists(), "and now deleted");
        // At the next unlock the lost delete is caught by the record id alone.
        std::fs::write(folder.item_path(&item), &before_delete).unwrap();
        store.reopen_inbox_check();
        let report = unlock_reconcile(&store, &base);
        assert_eq!((report.already_imported, report.pending.len()), (1, 0));
        assert!(!folder.item_path(&item).exists());
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
    }

    #[test]
    fn not_now_keeps_the_sealed_items_and_remove_deletes_them() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        let waiting = received::ReceivedFiles::default();
        let offer = |waiting: &received::ReceivedFiles| {
            let report = unlock_reconcile(&store, &base);
            waiting.add_sealed(
                report
                    .pending
                    .iter()
                    .map(|p| (p.item_id, p.name.clone()))
                    .collect(),
            )
        };
        assert_eq!(offer(&waiting), 1);
        let listed = waiting.list();
        assert!(listed[0].needs_confirm && listed[0].sealed);
        // Not now: forgotten from the list, still in the folder, offered again at the next unlock
        // (and not twice at once).
        assert_eq!(waiting.forget(&[listed[0].id]), 1);
        assert!(folder.item_path(&item).exists());
        store.reopen_inbox_check();
        assert_eq!(offer(&waiting), 1);
        store.reopen_inbox_check();
        assert_eq!(offer(&waiting), 0, "already waiting");
        // Remove: forgotten and deleted, and not offered again.
        let id = waiting.list()[0].id;
        assert_eq!(
            remove_sealed_files(&store, &base, &waiting, &[id]).unwrap(),
            1
        );
        assert!(waiting.list().is_empty());
        assert!(!folder.item_path(&item).exists());
        store.reopen_inbox_check();
        assert_eq!(offer(&waiting), 0);
    }

    #[test]
    fn delete_acts_on_sealed_files_only_and_leaves_an_open_with_file_waiting() {
        let waiting = received::ReceivedFiles::default();
        let item = sealed_inbox::ItemId::random();
        assert_eq!(
            waiting.add_sealed(vec![(item, "FAKE kept.pdf".to_owned())]),
            1
        );
        // An "Open with" file waits in the same question.
        let opened = waiting
            .add_share(vec![received::ReceivedSource::Path(
                "/FAKE/opened.pdf".into(),
            )])
            .unwrap();
        let ids: Vec<Uuid> = waiting.list().iter().map(|file| file.id).collect();
        assert_eq!(ids.len(), 2);
        // The patient chose Delete with both in the list: only the sealed one is named, and
        // naming it forgets nothing (the caller forgets what it really deleted).
        let sealed_id = waiting.list().iter().find(|file| file.sealed).unwrap().id;
        assert_eq!(waiting.sealed_named(&ids), vec![(sealed_id, item)]);
        assert_eq!(waiting.list().len(), 2);
        assert_eq!(waiting.forget(&[sealed_id]), 1);
        let left = waiting.list();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, opened[0]);
        assert!(!left[0].sealed);
    }

    #[test]
    fn remove_is_refused_while_locked_and_changes_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        let waiting = received::ReceivedFiles::default();
        assert_eq!(
            waiting.add_sealed(vec![(item, "FAKE letter.pdf".to_owned())]),
            1
        );
        let ids: Vec<Uuid> = waiting.list().iter().map(|file| file.id).collect();
        // The lock came between the question and the answer.
        store.lock();
        assert!(matches!(
            remove_sealed_files(&store, &base, &waiting, &ids),
            Err(VaultError::Locked)
        ));
        // Nothing was forgotten and nothing deleted: the file is there, and still waiting.
        assert!(folder.item_path(&item).exists());
        assert_eq!(waiting.list().len(), 1);
        assert_eq!(waiting.sealed_named(&ids), vec![(ids[0], item)]);
    }

    #[test]
    fn a_vault_in_recovery_mode_neither_reconciles_nor_removes_nor_accepts_sealed_files() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        // An item that fails its checks, which a reconciliation would delete.
        let bad = folder
            .dir()
            .join(sealed_inbox::item_file_name(&sealed_inbox::ItemId([7; 16])));
        std::fs::write(&bad, b"FAKE not a sealed item").unwrap();
        let waiting = received::ReceivedFiles::default();
        assert_eq!(
            waiting.add_sealed(vec![(item, "FAKE letter.pdf".to_owned())]),
            1
        );
        let ids: Vec<Uuid> = waiting.list().iter().map(|file| file.id).collect();
        store.put_in_recovery_for_test();
        // No reconciliation: the check is refused, so nothing in the folder is touched.
        assert!(matches!(
            store.begin_inbox_check(),
            Err(VaultError::RecoveryMode)
        ));
        assert!(bad.exists(), "a bad item is not deleted in recovery mode");
        // No Remove: refused before anything is deleted or forgotten.
        assert!(matches!(
            remove_sealed_files(&store, &base, &waiting, &ids),
            Err(VaultError::RecoveryMode)
        ));
        assert!(folder.item_path(&item).exists());
        assert_eq!(waiting.sealed_named(&ids), vec![(ids[0], item)]);
        // No import: refused as recovery mode, and the item is neither deleted nor taken for an
        // unreadable file.
        let result = accept_received_files(
            &store,
            Some(&base),
            vec![sealed_file(item, "FAKE letter.pdf")],
            no_other_source,
        );
        assert!(matches!(result, Err(VaultError::RecoveryMode)));
        assert!(folder.item_path(&item).exists());
    }

    #[test]
    fn a_reconciliation_overtaken_by_a_move_to_another_vault_offers_nothing_there() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        // An item that does not open: the reconciliation removes it and counts it for the notice.
        let bad = folder
            .dir()
            .join(sealed_inbox::item_file_name(&sealed_inbox::ItemId([7; 16])));
        std::fs::write(&bad, b"FAKE not a sealed item").unwrap();
        let waiting = received::ReceivedFiles::default();
        // The list's mark is read for this vault's session, then the screen moves on (the move
        // clears the list) while the reconciliation runs.
        let clears = waiting.clears();
        waiting.clear();
        reconcile_sealed_inbox_at(|| Some(base.clone()), &store, &waiting, clears);
        // Nothing of this vault's is offered in the other session, not even its notice; the item
        // stays in the inbox for this vault's next unlock.
        assert!(waiting.list().is_empty());
        assert_eq!(waiting.take_notice().inbox_removed, 0);
        assert!(folder.item_path(&item).exists());
        // The control: a reconciliation in the same session offers the item by its name.
        store.reopen_inbox_check();
        reconcile_sealed_inbox_at(|| Some(base.clone()), &store, &waiting, waiting.clears());
        let listed = waiting.list();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].sealed);
        assert_eq!(listed[0].name, "FAKE letter.pdf");
    }

    #[test]
    fn a_delete_that_fails_is_an_error_and_not_a_count_and_its_file_keeps_waiting() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (good, _) = sealed_pdf(&base, vault_id, &keys, "FAKE good.pdf");
        let (stuck, _) = sealed_pdf(&base, vault_id, &keys, "FAKE stuck.pdf");
        let (gone, _) = sealed_pdf(&base, vault_id, &keys, "FAKE gone.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        // Nothing here removes a file by hand (#71: only `remove_owned_file` does, and clippy
        // refuses `std::fs::remove_*` even in a test): the conditions are made by moving files.
        // `stuck` cannot be deleted: its file is moved aside and a folder with something in it
        // stands where the file was, so that deleting the path fails.
        let aside = temp.path().join("stuck-item-aside");
        std::fs::rename(folder.item_path(&stuck), &aside).unwrap();
        std::fs::create_dir(folder.item_path(&stuck)).unwrap();
        std::fs::write(folder.item_path(&stuck).join("FAKE"), b"x").unwrap();
        // `gone` was taken away already by something else: that is not a failure.
        std::fs::rename(folder.item_path(&gone), temp.path().join("gone-item-aside")).unwrap();
        let waiting = received::ReceivedFiles::default();
        assert_eq!(
            waiting.add_sealed(vec![
                (good, "FAKE good.pdf".to_owned()),
                (stuck, "FAKE stuck.pdf".to_owned()),
                (gone, "FAKE gone.pdf".to_owned()),
            ]),
            3
        );
        let ids: Vec<Uuid> = waiting.list().iter().map(|file| file.id).collect();
        // The delete that failed is reported, not hidden and not counted ...
        assert!(matches!(
            remove_sealed_files(&store, &base, &waiting, &ids),
            Err(VaultError::Storage)
        ));
        // ... the others were done: the good one is deleted, the one already gone is forgotten ...
        assert!(!folder.item_path(&good).exists());
        // ... and only the one that could not be deleted is still waiting, to be asked about again.
        let left = waiting.list();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "FAKE stuck.pdf");
        assert!(left[0].sealed && folder.item_path(&stuck).exists());
        // Once it can be deleted (the folder moved out of the way, the file back in its place),
        // it is, and counted.
        std::fs::rename(folder.item_path(&stuck), temp.path().join("folder-aside")).unwrap();
        std::fs::rename(&aside, folder.item_path(&stuck)).unwrap();
        let ids: Vec<Uuid> = waiting.list().iter().map(|file| file.id).collect();
        assert_eq!(
            remove_sealed_files(&store, &base, &waiting, &ids).unwrap(),
            1
        );
        assert!(waiting.list().is_empty());
    }

    #[test]
    fn remove_counts_only_the_sealed_files_it_deleted_and_leaves_an_open_with_file_waiting() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE kept.pdf");
        let waiting = received::ReceivedFiles::default();
        assert_eq!(
            waiting.add_sealed(vec![(item, "FAKE kept.pdf".to_owned())]),
            1
        );
        let opened = waiting
            .add_share(vec![received::ReceivedSource::Path(
                "/FAKE/opened.pdf".into(),
            )])
            .unwrap();
        let ids: Vec<Uuid> = waiting.list().iter().map(|file| file.id).collect();
        assert_eq!(
            remove_sealed_files(&store, &base, &waiting, &ids).unwrap(),
            1
        );
        let left = waiting.list();
        assert_eq!((left.len(), left[0].id), (1, opened[0]));
        // Nothing named, nothing removed.
        assert_eq!(
            remove_sealed_files(&store, &base, &waiting, &[]).unwrap(),
            0
        );
        assert_eq!(waiting.list().len(), 1);
    }

    #[test]
    fn an_item_that_fails_a_check_part_way_is_named_deleted_and_adds_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (bad, _) = sealed_pdf(&base, vault_id, &keys, "FAKE bad.pdf");
        let (good, _) = sealed_pdf(&base, vault_id, &keys, "FAKE good.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        // A byte of the body is changed: the header and trailer still pass at unlock.
        let mut bytes = std::fs::read(folder.item_path(&bad)).unwrap();
        bytes[sealed_inbox::HEADER_LEN + 20] ^= 1;
        std::fs::write(folder.item_path(&bad), bytes).unwrap();
        let report = unlock_reconcile(&store, &base);
        assert_eq!(report.pending.len(), 2, "caught by the import, not before");
        let outcome = accept_received_files(
            &store,
            Some(&base),
            vec![
                sealed_file(bad, "FAKE bad.pdf"),
                sealed_file(good, "FAKE good.pdf"),
            ],
            no_other_source,
        )
        .unwrap();
        assert_eq!(outcome.unreadable, ["FAKE bad.pdf"]);
        assert_eq!(outcome.imported.len(), 1);
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
        assert!(!folder.item_path(&bad).exists(), "named and deleted");
        assert!(!folder.item_path(&good).exists());
    }

    #[test]
    fn a_failure_of_the_vault_keeps_every_sealed_item() {
        let temp = tempfile::tempdir().unwrap();
        let (store, base, vault_id, keys) = sealed_world(&temp);
        let (item, _) = sealed_pdf(&base, vault_id, &keys, "FAKE letter.pdf");
        let folder = inbox_folder::InboxFolder::new(&base, vault_id);
        unlock_reconcile(&store, &base);
        store.lock();
        let result = accept_received_files(
            &store,
            Some(&base),
            vec![sealed_file(item, "FAKE letter.pdf")],
            no_other_source,
        );
        assert!(matches!(result, Err(VaultError::Locked)));
        assert!(folder.item_path(&item).exists(), "nothing deleted");
    }

    #[test]
    fn a_record_id_brought_by_a_source_is_used_once_across_a_batch_and_the_vault() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile) = unlocked_store(&temp);
        let id = Uuid::new_v4();
        let source = |name: &str| ImportSource {
            display_name: name.to_owned(),
            reader: Box::new(std::io::Cursor::new(
                format!("%PDF-1.4 FAKE {name} {}", "y".repeat(2000)).into_bytes(),
            )),
        };
        // Twice in one batch (different content): the second is a duplicate by id.
        let outcome = store
            .import_from_with_ids(
                profile.into(),
                Vec::new(),
                vec![source("FAKE one.pdf"), source("FAKE two.pdf")],
                vec![Some(id), Some(id)],
                1,
                "manual",
            )
            .unwrap();
        assert_eq!(outcome.imported, [id]);
        assert_eq!(outcome.skipped_duplicates, ["FAKE two.pdf"]);
        // And again later: the id is a record of the vault, its source is never read.
        let outcome = store
            .import_from_with_ids(
                profile.into(),
                Vec::new(),
                vec![source("FAKE three.pdf")],
                vec![Some(id)],
                2,
                "manual",
            )
            .unwrap();
        assert!(outcome.imported.is_empty());
        assert_eq!(outcome.skipped_duplicates, ["FAKE three.pdf"]);
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
    }

    fn received_file(name: &str) -> (Uuid, received::ReceivedFile) {
        (
            Uuid::new_v4(),
            received::ReceivedFile {
                source: received::ReceivedSource::Path(format!("/FAKE/{name}").into()),
                name: name.to_owned(),
            },
        )
    }

    #[test]
    fn a_batch_adds_the_good_files_and_names_each_one_that_cannot_be_taken() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let files = vec![
            received_file("FAKE_first.pdf"),
            received_file("FAKE_not_a_pdf.jpg"),
            received_file("FAKE_gone.pdf"),
            received_file("FAKE_bad_sector.pdf"),
            received_file("FAKE_second.pdf"),
        ];
        let opened = std::cell::RefCell::new(Vec::new());
        let outcome = accept_received_batch(&store, files, |file| {
            opened.borrow_mut().push(file.name.clone());
            let bytes = |fail_after_first: bool| {
                Ok(ImportSource {
                    display_name: file.name.clone(),
                    reader: Box::new(Bytes {
                        data: std::io::Cursor::new(
                            format!("%PDF-1.4 FAKE {} {}", file.name, "x".repeat(4096))
                                .into_bytes(),
                        ),
                        fail_after_first,
                        read_once: false,
                        interrupt_first: false,
                    }),
                })
            };
            match file.name.as_str() {
                "FAKE_not_a_pdf.jpg" => Err(VaultError::NotPdf),
                "FAKE_gone.pdf" => Err(VaultError::NotFound),
                "FAKE_bad_sector.pdf" => bytes(true),
                _ => bytes(false),
            }
        })
        .unwrap();
        // Both good files were added, though one failed after the others had been read.
        assert_eq!(outcome.imported.len(), 2);
        assert_eq!(outcome.not_pdf, ["FAKE_not_a_pdf.jpg"]);
        assert_eq!(outcome.unreadable, ["FAKE_gone.pdf", "FAKE_bad_sector.pdf"]);
        assert!(outcome.skipped_duplicates.is_empty());
        let snapshot = store.snapshot().unwrap();
        let names: Vec<_> = snapshot
            .records
            .iter()
            .map(|record| record.display_name.as_str())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"FAKE_first.pdf") && names.contains(&"FAKE_second.pdf"));
        // The good files were opened again for the second attempt, the others not.
        let opened = opened.into_inner();
        assert_eq!(
            opened.iter().filter(|name| name.contains("first")).count(),
            2
        );
        assert_eq!(
            opened.iter().filter(|name| name.contains("gone")).count(),
            1
        );
    }

    /// A reader of a small PDF-looking file for the tests of the batch.
    fn small_source(name: &str, fail_after_first: bool, interrupt_first: bool) -> ImportSource {
        ImportSource {
            display_name: name.to_owned(),
            reader: Box::new(Bytes {
                data: std::io::Cursor::new(
                    format!("%PDF-1.4 FAKE {name} {}", "y".repeat(4096)).into_bytes(),
                ),
                fail_after_first,
                read_once: false,
                interrupt_first,
            }),
        }
    }

    #[test]
    fn two_files_that_fail_to_read_are_both_named_and_an_interrupted_read_is_not_a_failure() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let files = vec![
            received_file("FAKE_interrupted.pdf"),
            received_file("FAKE_bad_one.pdf"),
            received_file("FAKE_good.pdf"),
            received_file("FAKE_bad_two.pdf"),
        ];
        let outcome = accept_received_batch(&store, files, |file| {
            Ok(small_source(
                &file.name,
                file.name.contains("bad"),
                file.name.contains("interrupted"),
            ))
        })
        .unwrap();
        // The file whose read was interrupted once and then went on is added, not forgotten
        // because another file failed later.
        let names: Vec<_> = store
            .snapshot()
            .unwrap()
            .records
            .into_iter()
            .map(|record| record.display_name)
            .collect();
        assert_eq!(outcome.imported.len(), 2, "{names:?}");
        assert!(names.contains(&"FAKE_interrupted.pdf".to_owned()));
        assert!(names.contains(&"FAKE_good.pdf".to_owned()));
        assert_eq!(outcome.unreadable, ["FAKE_bad_one.pdf", "FAKE_bad_two.pdf"]);
    }

    #[test]
    fn a_read_that_failed_followed_by_a_vault_failure_fails_the_batch_whole() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        let files = vec![
            received_file("FAKE_bad.pdf"),
            received_file("FAKE_good.pdf"),
        ];
        let opened = std::cell::Cell::new(0);
        let outcome = accept_received_batch(&store, files, |file| {
            opened.set(opened.get() + 1);
            // The second attempt (after the bad file was named) finds the vault locked.
            if opened.get() == 3 {
                store.lock();
            }
            Ok(small_source(&file.name, file.name.contains("bad"), false))
        });
        assert!(matches!(outcome, Err(VaultError::Locked)));
    }

    #[test]
    fn a_batch_that_fails_for_the_vault_fails_whole_and_every_file_keeps_waiting() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "Jamie", 1).unwrap();
        store.lock();
        // Locked: nothing is opened, nothing is named, and the caller restores every file.
        let outcome = accept_received_batch(&store, vec![received_file("FAKE_a.pdf")], |_| {
            panic!("nothing is opened while the vault is locked")
        });
        assert!(matches!(outcome, Err(VaultError::Locked)));
        // Unlocked again, a vault error from the open itself also fails the batch.
        store.unlock(PASSWORD).unwrap();
        let outcome = accept_received_batch(
            &store,
            vec![received_file("FAKE_a.pdf"), received_file("FAKE_b.pdf")],
            |_| Err(VaultError::Locked),
        );
        assert!(matches!(outcome, Err(VaultError::Locked)));
        assert!(store.snapshot().unwrap().records.is_empty());
    }

    #[test]
    fn the_photo_commands_are_wired_as_the_renderer_calls_them() {
        let source = include_str!("lib.rs");
        let body = |command: &str| {
            let body = source.split(command).nth(1).unwrap();
            body[..body.find("\n}\n").unwrap()].to_owned()
        };
        let save = body("async fn vault_save_photo(");
        // The photo's bytes and its target come from the request as sent.
        assert!(save.contains("photo_request(request.body())"));
        assert!(!save.contains("headers()"));
        assert!(save.contains("run_blocking("));
        assert!(body("async fn vault_view_photo(").contains("run_blocking("));
        assert!(body("async fn vault_is_photo(").contains("run_blocking("));
        // The history says a saved photo came from the camera (#71).
        let saved = body("fn save_photo(");
        assert!(saved.contains("store.import_from("));
        assert!(saved.contains("\"camera\""));
    }

    // ---- video (#359) -------------------------------------------------------

    #[test]
    fn a_piece_of_video_is_decoded_only_within_its_limit() {
        let bytes = vec![7_u8; 1000];
        let text = BASE64.encode(&bytes);
        assert_eq!(*decode_video_piece(&text).unwrap(), bytes);
        assert!(decode_video_piece("").unwrap().is_empty());
        for bad in ["not base64!", "AAA", "====", "\u{0}"] {
            assert!(
                matches!(decode_video_piece(bad), Err(VaultError::Invalid)),
                "{bad:?}"
            );
        }
        // The largest piece goes through; one character more of text is refused
        // before it is decoded.
        let largest = BASE64.encode(vec![1_u8; vault::MAX_RECORDING_PIECE]);
        assert!(largest.len() <= MAX_VIDEO_PIECE_BASE64);
        assert_eq!(
            decode_video_piece(&largest).unwrap().len(),
            vault::MAX_RECORDING_PIECE
        );
        let too_long = "A".repeat(MAX_VIDEO_PIECE_BASE64 + 1);
        assert!(matches!(
            decode_video_piece(&too_long),
            Err(VaultError::Invalid)
        ));
    }

    #[test]
    fn the_video_requests_take_exactly_the_fields_they_name() {
        let id = Uuid::new_v4();
        let ok = |value: serde_json::Value| serde_json::from_value::<VideoAppendRequest>(value);
        assert!(ok(serde_json::json!({"recordingId": id, "sequence": 3, "data": "AAAA"})).is_ok());
        for bad in [
            serde_json::json!({"recordingId": id, "sequence": 3, "data": "AAAA", "path": "/x"}),
            serde_json::json!({"recordingId": id, "sequence": -1, "data": "AAAA"}),
            serde_json::json!({"recordingId": "nope", "sequence": 3, "data": "AAAA"}),
            serde_json::json!({"recordingId": id, "data": "AAAA"}),
        ] {
            assert!(ok(bad).is_err());
        }
        assert!(
            serde_json::from_value::<VideoStartRequest>(serde_json::json!({
                "profileId": id, "folderIds": [], "name": "FAKE clip.mp4"
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<VideoStartRequest>(serde_json::json!({
                "profileId": id, "folderIds": [], "name": "FAKE", "extra": 1
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<VideoRecoverRequest>(serde_json::json!({
                "recordingId": id, "keep": true
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<VideoRecoverRequest>(serde_json::json!({
                "recordingId": id
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<VideoCloseRequest>(serde_json::json!({
                "token": "x", "recordId": id
            }))
            .is_err()
        );
    }

    #[test]
    fn the_video_commands_are_wired_as_the_renderer_calls_them() {
        let source = include_str!("lib.rs");
        let body = |command: &str| {
            let body = source.split(command).nth(1).unwrap();
            body[..body.find("\n}\n").unwrap()].to_owned()
        };
        for command in [
            "async fn vault_video_start(",
            "async fn vault_video_pause(",
            "async fn vault_video_resume(",
            "async fn vault_video_stop(",
            "async fn vault_video_space(",
            "async fn vault_video_pending(",
            "async fn vault_video_recover(",
            "async fn vault_is_video(",
            "async fn vault_video_open(",
            "async fn vault_video_close(",
        ] {
            assert!(body(command).contains("run_blocking("), "{command}");
        }
        // A piece is decoded, with its limit checked, before the blocking work,
        // and numbered so a lost or repeated one is noticed.
        let append = body("async fn vault_video_append(");
        assert!(append.contains("decode_video_piece(&request.data)"));
        assert!(append.contains("recording_append_numbered("));
        assert!(append.contains("run_blocking("));
        // Playback hands out a token, never a path.
        let open = body("async fn vault_video_open(");
        assert!(open.contains("playback_open("));
        assert!(!open.contains("objects"));
    }

    #[test]
    fn a_record_is_a_video_when_its_file_starts_as_an_mp4_does() {
        use crate::mp4_stream::fake::{fragment, ftyp, moov};
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Person", 1).unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let id = store
            .recording_start(profile, vec![], "FAKE clip.mp4", 5)
            .unwrap();
        let movie = [ftyp(), moov(), fragment(1, 0, 0, 3000)].concat();
        store.recording_append(id, &movie).unwrap();
        let video = store.recording_stop(id, 6).unwrap().unwrap();
        assert!(is_video(&store, video).unwrap());
        // A photo, a PDF-like file and a tiny file are not, and neither is anything
        // else that carries `ftyp` where an MP4 does and was imported: an iPhone's
        // HEIC and AVIF photos, an M4A voice memo, a camera raw (CR3) and a PDF
        // with `ftyp` in the same place.
        let with_ftyp = |brand: &[u8; 4]| {
            let mut bytes = vec![0, 0, 0, 0x18];
            bytes.extend_from_slice(b"ftyp");
            bytes.extend_from_slice(brand);
            bytes.extend_from_slice(&[0; 12]);
            bytes
        };
        let mut pdf = b"%PDF".to_vec();
        pdf.extend_from_slice(b"ftyp FAKE junk, not an MP4");
        for (name, bytes) in [
            (
                "FAKE a.jpg",
                vec![0xff, 0xd8, 0xff, 0xe0, 0, 0x10, b'J', b'F', b'I', b'F'],
            ),
            ("FAKE b.pdf", b"%PDF-1.7 FAKE".to_vec()),
            ("FAKE c.txt", b"hi".to_vec()),
            ("FAKE d.heic", with_ftyp(b"heic")),
            ("FAKE e.avif", with_ftyp(b"avif")),
            ("FAKE f.m4a", with_ftyp(b"M4A ")),
            ("FAKE g.cr3", with_ftyp(b"crx ")),
            ("FAKE h.mov", with_ftyp(b"qt  ")),
            ("FAKE i.mp4 (picked, not recorded)", with_ftyp(b"isom")),
            ("FAKE j.pdf", pdf),
        ] {
            store
                .import(
                    profile,
                    vec![],
                    vec![ImportSource {
                        display_name: name.to_owned(),
                        reader: Box::new(std::io::Cursor::new(bytes)),
                    }],
                    9,
                )
                .unwrap();
        }
        let records = store.snapshot().unwrap().records;
        for record in records.iter().filter(|r| r.id != video) {
            assert!(
                !is_video(&store, record.id).unwrap(),
                "{}",
                record.display_name
            );
        }
        assert!(matches!(
            is_video(&store, Uuid::new_v4()),
            Err(VaultError::NotFound)
        ));
    }
}

#[cfg(test)]
mod locked_pdf_command_tests {
    use super::*;
    use pdf_unlock::{Outcome, Refusal};
    use std::io::Cursor;

    const PASSPHRASE: &str = "river-azimuth-cobalt-sparrow-934";
    /// The FAKE documents' password (tests/fixtures/locked-pdf/README.md).
    const DOCUMENT_PASSWORD: &str = "FAKE-portal-2026";

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/locked-pdf")
                .join(name),
        )
        .unwrap()
    }

    /// The helper's work, done here: the test binary is not myCarlos, so it
    /// cannot be started as the helper (tests/pdf_helper.rs starts the real one).
    fn in_process(pdf: &[u8], password: &str) -> Outcome {
        match pdf_unlock::unlock(pdf, password) {
            Ok(unlocked) => Outcome::Unlocked(unlocked),
            Err(refusal) => Outcome::Refused(refusal),
        }
    }

    /// A vault with one person and a folder, holding `name` made of `bytes`.
    fn stored(
        temp: &tempfile::TempDir,
        name: &str,
        bytes: Vec<u8>,
    ) -> (VaultStore, Uuid, Uuid, Uuid) {
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSPHRASE, "FAKE Patient", 1).unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let folder = store
            .create_folder(profile, None, "FAKE Letters", 2)
            .unwrap();
        let outcome = store
            .import(
                profile,
                vec![folder],
                vec![ImportSource {
                    display_name: name.to_owned(),
                    reader: Box::new(Cursor::new(bytes)),
                }],
                3,
            )
            .unwrap();
        (store, profile, folder, outcome.imported[0])
    }

    fn exported(store: &VaultStore, record: Uuid) -> Vec<u8> {
        let mut bytes = Vec::new();
        store.export(record, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn the_locked_original_keeps_its_extension_and_says_what_it_is() {
        assert_eq!(
            locked_original_name("FAKE Letter.pdf"),
            "FAKE Letter (locked original).pdf"
        );
        assert_eq!(
            locked_original_name("FAKE SCAN.PDF"),
            "FAKE SCAN (locked original).PDF"
        );
        assert_eq!(
            locked_original_name("FAKE Letter"),
            "FAKE Letter (locked original)"
        );
        assert_eq!(
            locked_original_name("Zdjęcie ąę.pdf"),
            "Zdjęcie ąę (locked original).pdf"
        );
        // A name already as long as a name can be: the words still fit.
        let long = format!("{}.pdf", "ł".repeat(vault::MAX_RECORD_NAME_LEN - 4));
        let original = locked_original_name(&long);
        assert_eq!(original.chars().count(), vault::MAX_RECORD_NAME_LEN);
        assert!(original.ends_with("ł (locked original).pdf"));
    }

    #[test]
    fn a_stored_pdf_is_found_locked_by_its_names_only() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile, _, locked) =
            stored(&temp, "FAKE Letter.pdf", fixture("text-aes256.pdf"));
        assert!(is_locked_pdf(&store, locked).unwrap());
        let open = store
            .import(
                profile,
                vec![],
                vec![ImportSource {
                    display_name: "FAKE Open.pdf".to_owned(),
                    reader: Box::new(Cursor::new(fixture("text-original.pdf"))),
                }],
                4,
            )
            .unwrap()
            .imported[0];
        assert!(!is_locked_pdf(&store, open).unwrap());
        assert!(matches!(
            is_locked_pdf(&store, Uuid::new_v4()),
            Err(VaultError::NotFound)
        ));
    }

    #[test]
    fn unlocking_adds_the_copy_and_keeps_the_original_renamed() {
        let temp = tempfile::tempdir().unwrap();
        let (store, profile, folder, locked) =
            stored(&temp, "FAKE Letter.pdf", fixture("text-aes256.pdf"));
        let unlocked = unlock_pdf(&store, locked, DOCUMENT_PASSWORD, in_process).unwrap();
        assert_eq!(unlocked.original_name, "FAKE Letter (locked original).pdf");
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.records.len(), 2);
        let copy = snapshot
            .records
            .iter()
            .find(|record| record.id == unlocked.record_id)
            .unwrap();
        let original = snapshot
            .records
            .iter()
            .find(|record| record.id == locked)
            .unwrap();
        // The copy takes the name, in the same person's records and folder.
        assert_eq!(copy.display_name, "FAKE Letter.pdf");
        assert_eq!(
            (copy.profile_id, &copy.folder_ids),
            (profile, &vec![folder])
        );
        assert_eq!(original.display_name, "FAKE Letter (locked original).pdf");
        assert_eq!(original.folder_ids, vec![folder]);
        // The original is as it came; the copy opens without a password.
        assert_eq!(exported(&store, locked), fixture("text-aes256.pdf"));
        assert!(!is_locked_pdf(&store, unlocked.record_id).unwrap());
        assert!(matches!(
            pdf_unlock::unlock(&exported(&store, unlocked.record_id), ""),
            Err(Refusal::NotEncrypted)
        ));

        // Unlocking the original again adds nothing, and keeps its name.
        assert!(matches!(
            unlock_pdf(&store, locked, DOCUMENT_PASSWORD, in_process),
            Err(VaultError::PdfAlreadyUnlocked)
        ));
        assert_eq!(store.snapshot().unwrap().records.len(), 2);
    }

    #[test]
    fn a_wrong_password_or_a_failed_helper_changes_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _, locked) = stored(&temp, "FAKE Letter.pdf", fixture("text-aes256.pdf"));
        let unchanged = |store: &VaultStore| {
            let snapshot = store.snapshot().unwrap();
            snapshot.records.len() == 1 && snapshot.records[0].display_name == "FAKE Letter.pdf"
        };
        assert!(matches!(
            unlock_pdf(&store, locked, "FAKE-wrong", in_process),
            Err(VaultError::PdfWrongPassword)
        ));
        assert!(unchanged(&store));
        for (outcome, expected) in [
            (Outcome::Refused(Refusal::NotEncrypted), "pdf_not_locked"),
            (Outcome::Refused(Refusal::TooLarge), "pdf_too_large"),
            (Outcome::Refused(Refusal::Damaged), "pdf_unlock_failed"),
            (Outcome::Refused(Refusal::Unsupported), "pdf_unlock_failed"),
            (Outcome::Failed, "pdf_unlock_failed"),
            (Outcome::Unavailable, "pdf_unlock_unavailable"),
            // Where the helper's sandbox cannot be set up (#63).
            (Outcome::NoSandbox, "pdf_unlock_no_sandbox"),
        ] {
            let error = unlock_pdf(&store, locked, DOCUMENT_PASSWORD, |_, _| outcome).unwrap_err();
            assert_eq!(PublicError::from(error).code, expected);
            assert!(unchanged(&store));
        }
        assert!(matches!(
            unlock_pdf(&store, Uuid::new_v4(), DOCUMENT_PASSWORD, in_process),
            Err(VaultError::NotFound)
        ));
    }

    /// A hidden document answers no per-document command (#763): the lock check does not say
    /// whether it is locked, and the unlock never gives it to the helper, so no visible unlocked
    /// copy of it is added and the hidden original keeps its name.
    #[test]
    fn a_hidden_locked_pdf_is_not_found_and_not_unlocked() {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _, locked) = stored(&temp, "FAKE Letter.pdf", fixture("text-aes256.pdf"));
        store.hide_record(locked, 4).unwrap();
        let helper_ran = std::cell::Cell::new(false);
        assert!(matches!(
            is_locked_pdf(&store, locked),
            Err(VaultError::NotFound)
        ));
        assert!(matches!(
            unlock_pdf(&store, locked, DOCUMENT_PASSWORD, |pdf, password| {
                helper_ran.set(true);
                in_process(pdf, password)
            }),
            Err(VaultError::NotFound)
        ));
        assert!(
            !helper_ran.get(),
            "a hidden document is never given to the helper"
        );
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.records.len(), 1);
        assert_eq!(snapshot.records[0].display_name, "FAKE Letter.pdf");
        assert!(snapshot.records[0].hidden.is_some());
    }

    #[test]
    fn a_locked_file_in_shared_with_me_is_unlocked_there() {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _, _) = stored(&temp, "FAKE Other.pdf", fixture("text-original.pdf"));
        let shared = store.shared_profile().unwrap();
        let locked = store
            .import(
                shared,
                vec![],
                vec![ImportSource {
                    display_name: "FAKE Referral.pdf".to_owned(),
                    reader: Box::new(Cursor::new(fixture("text-aes256.pdf"))),
                }],
                4,
            )
            .unwrap()
            .imported[0];
        let unlocked = unlock_pdf(&store, locked, DOCUMENT_PASSWORD, in_process).unwrap();
        let snapshot = store.snapshot().unwrap();
        let copy = snapshot
            .records
            .iter()
            .find(|record| record.id == unlocked.record_id)
            .unwrap();
        assert_eq!(copy.profile_id, shared);
        assert!(copy.folder_ids.is_empty());
    }

    #[test]
    fn unlocking_then_hiding_and_setting_aside_keeps_both_pdfs_and_their_history() {
        let temp = tempfile::tempdir().unwrap();
        let original = fixture("text-aes256.pdf");
        let (store, profile, folder, locked) = stored(&temp, "FAKE Letter.pdf", original.clone());
        let before = vault::history_events_for_test(&store).len();
        let unlocked = unlock_pdf(&store, locked, DOCUMENT_PASSWORD, in_process).unwrap();
        let copy = unlocked.record_id;
        assert_ne!(copy, locked);
        assert_eq!(exported(&store, locked), original);
        let copy_bytes = exported(&store, copy);
        assert!(copy_bytes.starts_with(b"%PDF-"));
        let events = vault::history_events_for_test(&store);
        assert_eq!(events.len(), before + 2);
        assert_eq!(events[before].event, history::HistoryEvent::Imported);
        assert_eq!(events[before].record_id, Some(copy));
        assert_eq!(events[before + 1].event, history::HistoryEvent::Renamed);
        assert_eq!(events[before + 1].record_id, Some(locked));
        store.hide_record(locked, 5).unwrap();
        store.hide_record(copy, 6).unwrap();
        assert!(store
            .snapshot()
            .unwrap()
            .records
            .iter()
            .all(|r| r.hidden.is_some()));
        store.unhide_record(copy).unwrap();
        let aside = store.set_aside_folder().unwrap();
        store.reset().unwrap();
        assert_eq!(store.status().unwrap(), vault::VaultStatus::Absent);
        let folders: Vec<_> = std::fs::read_dir(aside)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
            .collect();
        assert_eq!(folders.len(), 1);
        let recovered = VaultStore::new(folders[0].clone());
        recovered.unlock(PASSPHRASE).unwrap();
        let snapshot = recovered.snapshot().unwrap();
        assert_eq!(snapshot.records.len(), 2);
        let kept = snapshot.records.iter().find(|r| r.id == locked).unwrap();
        assert_eq!(kept.display_name, "FAKE Letter (locked original).pdf");
        assert!(kept.hidden.is_some());
        let readable = snapshot.records.iter().find(|r| r.id == copy).unwrap();
        assert!(readable.hidden.is_none());
        assert_eq!(
            (readable.profile_id, readable.folder_ids.clone()),
            (profile, vec![folder])
        );
        // The hidden original is kept but read by no command (#763) until it is unhidden.
        assert!(matches!(
            recovered.export(locked, std::io::sink()),
            Err(VaultError::NotFound)
        ));
        recovered.unhide_record(locked).unwrap();
        assert_eq!(exported(&recovered, locked), original);
        assert_eq!(exported(&recovered, copy), copy_bytes);
        let events = vault::history_events_for_test(&recovered); // Also verifies its pinned chain.
        assert!(events
            .iter()
            .any(|entry| entry.event == history::HistoryEvent::SetAside));
        for entry in events {
            let json = String::from_utf8(entry.canonical()).unwrap();
            assert!(!json.contains(DOCUMENT_PASSWORD) && !json.contains(PASSPHRASE));
        }
    }

    #[test]
    fn a_file_over_the_limit_is_not_read_whole() {
        let mut buffer = LimitedBuffer::new(4);
        assert!(std::io::Write::write_all(&mut buffer, b"%PDF").is_ok());
        assert!(std::io::Write::write_all(&mut buffer, b"-").is_err());
        assert!(buffer.over);
        assert_eq!(&buffer.bytes[..], b"%PDF");
    }

    #[test]
    fn the_unlock_commands_run_off_the_main_thread_and_wipe_the_password() {
        let source = include_str!("lib.rs");
        let body = |name: &str| {
            let start = source.find(name).unwrap();
            &source[start..start + source[start..].find("\n}\n").unwrap()]
        };
        let unlock = body("async fn vault_unlock_pdf(");
        assert!(unlock.contains("run_blocking("));
        assert!(unlock.contains("pdf_unlock::unlock_in_helper"));
        assert!(unlock.contains("Opening::new(store.idle())"));
        assert!(unlock.contains("Zeroizing::new(std::mem::take(&mut request.password))"));
        assert!(body("async fn vault_is_locked_pdf(").contains("run_blocking("));
        assert!(body("impl Drop for UnlockPdfRequest").contains("self.password.zeroize()"));
    }
}

#[cfg(test)]
mod native_localization_tests {
    use super::*;

    #[test]
    fn native_localization_confirmations_keep_cancel_and_action_distinct_in_every_locale() {
        for locale in [
            UiLocale::En,
            UiLocale::Fr,
            UiLocale::Es,
            UiLocale::Pl,
            UiLocale::PtBr,
            UiLocale::ZhCn,
            UiLocale::ZhTw,
        ] {
            for (keep, action) in [
                (
                    MessageId::NativeRecoveryKeep,
                    MessageId::NativeRecoveryReplace,
                ),
                (MessageId::NativeVaultKeep, MessageId::NativeRestoreReplace),
                (MessageId::NativeVaultKeep, MessageId::NativeSetAsideConfirm),
            ] {
                let (keep, action, cancel) = (
                    locale.text(keep).unwrap(),
                    locale.text(action).unwrap(),
                    locale.text(MessageId::NativeCancel).unwrap(),
                );
                assert!(native_labels_safe(&keep, &action, &cancel));
                assert!(agreed_natively(
                    &MessageDialogResult::Custom(action.to_owned()),
                    &action
                ));
                for refused in [
                    MessageDialogResult::Custom(keep.to_owned()),
                    MessageDialogResult::Custom(cancel.to_owned()),
                    MessageDialogResult::Cancel,
                    MessageDialogResult::Yes,
                    MessageDialogResult::No,
                    MessageDialogResult::Ok,
                ] {
                    assert!(!agreed_natively(&refused, &action));
                }
            }
        }
        for (keep, action, cancel) in [
            ("Keep", "Keep", "Cancel"),
            ("Keep", "Cancel", "Cancel"),
            ("Keep", "Yes", "Cancel"),
            ("Keep", "No", "Cancel"),
            ("Keep", "Ok", "Cancel"),
            (" ", "Go", "Cancel"),
            ("Keep", "\n", "Cancel"),
            ("Keep", "Go", " "),
        ] {
            assert!(!native_labels_safe(keep, action, cancel));
        }
    }

    #[test]
    fn the_save_location_check_and_passphrase_refusals_have_their_own_codes_and_words() {
        let generic = serde_json::to_value(PublicError::from(VaultError::Invalid)).unwrap();
        for (error, code, key) in [
            (
                VaultError::SaveLocationInsideVault,
                "save_location_inside_vault",
                "native.error.51",
            ),
            (
                VaultError::PackageNotVerified,
                "package_not_verified",
                "native.error.52",
            ),
            (
                VaultError::PassphraseControlCharacter,
                "passphrase_control_character",
                "native.error.53",
            ),
            (
                VaultError::HandoverNotPrepared,
                "handover_not_prepared",
                "native.error.54",
            ),
            (
                VaultError::HandoverTooLarge,
                "handover_too_large",
                "native.error.55",
            ),
            (
                VaultError::PickedFileNotRead,
                "picked_file_not_read",
                "native.error.56",
            ),
        ] {
            let value = serde_json::to_value(PublicError::from(error)).unwrap();
            assert_eq!(value["code"], code);
            assert_eq!(value["messageKey"], key);
            // Never the generic "Something you typed wasn't accepted" text (error 19).
            assert_ne!(value["message"], generic["message"], "{code}");
            assert!(value["message"].as_str().is_some_and(|s| !s.is_empty()));
        }
    }

    #[test]
    fn native_localization_preserves_ipc_fields_and_optional_omission_contract() {
        let base = serde_json::to_value(PublicError::from(VaultError::Storage)).unwrap();
        assert_eq!(base["code"], "storage");
        assert_eq!(base["messageKey"], "native.error.35");
        assert!(base["message"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(base.as_object().unwrap().len(), 3);
        for field in ["note", "noteKey", "recordId", "retryAfterMs"] {
            assert!(base.get(field).is_none());
        }
        let note = serde_json::to_value(
            PublicError::from(VaultError::Storage).of_backup(BackupDestination::ProviderEmptied),
        )
        .unwrap();
        assert_eq!(note["code"], "storage");
        assert_eq!(note["messageKey"], "native.error.03");
        assert_eq!(note["noteKey"], "native.backup.noteEmptied");
        assert!(note["note"].is_string());
        let waited = serde_json::to_value(PublicError::wait(0)).unwrap();
        assert_eq!(waited["code"], "too_many_attempts");
        assert_eq!(waited["retryAfterMs"], 0);
        let damaged =
            serde_json::to_value(PublicError::from(VaultError::DamagedDocument(Uuid::nil())))
                .unwrap();
        assert_eq!(damaged["recordId"], Uuid::nil().to_string());
        let fault =
            serde_json::to_value(PublicError::from(ui_text::UiTextError::Formatting)).unwrap();
        assert_eq!(fault["code"], "invalid");
        assert_eq!(fault["messageKey"], "language.error.formatting");
        assert_eq!(fault["message"], ui_text_ids::FORMATTING_FAILURE_EN);
    }

    #[test]
    fn native_localization_errors_retain_context_and_destination_warning_identities() {
        for error in [
            VaultError::Busy,
            VaultError::AlreadyExists,
            VaultError::Missing,
            VaultError::Locked,
            VaultError::InUse,
            VaultError::WrongPassphrase,
            VaultError::Corrupt,
            VaultError::NotFound,
            VaultError::Invalid,
            VaultError::AiResultsFull,
            VaultError::AiSummaryTooLarge,
            VaultError::WeakPassphrase,
            VaultError::PackagePassphraseTriesUsed,
            VaultError::SaveLocationInsideVault,
            VaultError::PackageNotVerified,
            VaultError::HandoverNotPrepared,
            VaultError::HandoverTooLarge,
            VaultError::PickedFileNotRead,
            VaultError::PassphraseControlCharacter,
            VaultError::LastVisibleProfile,
            VaultError::ImportBatchLimit,
            VaultError::NotPdf,
            VaultError::PdfLocked,
            VaultError::PdfNotLocked,
            VaultError::PdfAlreadyUnlocked,
            VaultError::PdfWrongPassword,
            VaultError::PdfUnlockFailed,
            VaultError::PdfUnlockUnavailable,
            VaultError::PdfUnlockNoSandbox,
            VaultError::PdfTooLarge,
            VaultError::PdfMobileTooLarge,
            VaultError::PdfViewFailed,
            VaultError::PdfViewUnavailable,
            VaultError::PdfViewNoSandbox,
            VaultError::NoSpace,
            VaultError::Storage,
            VaultError::Cancelled,
            VaultError::UnsupportedStorage,
            VaultError::RemovalChanged,
            VaultError::Unreadable,
            VaultError::RecoveryMode,
            VaultError::RecoveryKeyTypo,
            VaultError::BackupChanged,
            VaultError::BackupUnreadable,
            VaultError::WrongRecoveryKey,
            VaultError::BackupNotOpened,
            VaultError::DamagedDocument(Uuid::nil()),
            VaultError::NotPhoto,
            VaultError::RestoreUnfinished,
        ] {
            let text = PublicText::from(error);
            assert!(!UiLocale::En.text_key(text.message_key).unwrap().is_empty());
        }
        // Main's newer-format and portal errors resolve through the same catalogue.
        use crate::portal_link::LinkError;
        for error in [
            VaultError::NewerFormat,
            VaultError::BackupNewerFormat,
            VaultError::Portal(LinkError::Unavailable),
            VaultError::Portal(LinkError::InvalidPortal),
            VaultError::Portal(LinkError::InvalidCode),
            VaultError::Portal(LinkError::InvalidQr),
            VaultError::Portal(LinkError::InvalidDeviceName),
            VaultError::Portal(LinkError::InvalidResponse),
            VaultError::Portal(LinkError::Network),
            VaultError::Portal(LinkError::CodeRejected),
            VaultError::Portal(LinkError::ClinicKeysMissing),
            VaultError::Portal(LinkError::DeviceExists),
            VaultError::Portal(LinkError::Cancelled),
        ] {
            let text = PublicText::from(error);
            assert!(!UiLocale::En.text_key(text.message_key).unwrap().is_empty());
        }
        {
            use crate::portal_approval::{ApprovalReason, ApprovalState};
            for error in [
                VaultError::ApprovalTerminal(ApprovalState::Expired, None),
                VaultError::ApprovalTerminal(ApprovalState::Cancelled, None),
                VaultError::ApprovalTerminal(ApprovalState::Refused, None),
                VaultError::ApprovalTerminal(
                    ApprovalState::Refused,
                    Some(ApprovalReason::StaffRequired),
                ),
                VaultError::ApprovalRequestMissing,
                VaultError::ApprovalNeedsClinic,
                VaultError::PickupRefused,
            ] {
                let text = PublicText::from(error);
                assert!(!UiLocale::En.text_key(text.message_key).unwrap().is_empty());
            }
        }
        for destination in [
            BackupDestination::Path,
            BackupDestination::ProviderUntouched,
            BackupDestination::ProviderEmptied,
        ] {
            let error = PublicError::from(VaultError::Storage).of_backup(destination);
            assert!(!public_error_text(&error).is_empty());
            assert_eq!(error.message_key, "native.error.03");
            if let Some(note_key) = error.note_key {
                assert!(!UiLocale::En.text_key(note_key).unwrap().is_empty());
            }
            let json = serde_json::to_value(error).unwrap();
            assert_eq!(json["messageKey"], "native.error.03");
            assert_eq!(
                json.get("noteKey").is_some(),
                destination != BackupDestination::Path
            );
        }
        for error in [VaultError::WrongPassphrase, VaultError::WrongRecoveryKey] {
            let error = PublicError::from(error).of_restore();
            assert!(!public_error_text(&error).is_empty());
        }
        let waited = PublicError::wait(1234);
        assert!(!public_error_text(&waited).is_empty());
        assert_eq!(waited.retry_after_ms, Some(1234));
    }
}

#[cfg(test)]
mod event_permission_ipc_tests {
    use super::*;

    fn request(cmd: &str, body: serde_json::Value) -> tauri::webview::InvokeRequest {
        let local = if cfg!(any(windows, target_os = "android")) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: local.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        }
    }

    /// With the real generated capability authority (only the OS runtime is mocked), as the
    /// built app checks it: the main window may listen for every event the page listens to (the
    /// model download's, an AI answer's start for the idle lock, the native lock) and stop
    /// listening, may not emit, and no other window may listen.
    #[test]
    fn the_main_window_may_listen_for_events_and_may_not_emit() {
        let app = tauri::test::mock_builder()
            .build(production_context())
            .unwrap();
        let main = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let other = tauri::WebviewWindowBuilder::new(&app, "FAKE-ungranted", Default::default())
            .build()
            .unwrap();
        let listen = |event: &str| {
            request(
                "plugin:event|listen",
                serde_json::json!({ "event": event, "target": { "kind": "Any" }, "handler": 7 }),
            )
        };
        for event in [
            "ai-model-add-progress",
            "ai-model-add-ended",
            "ai-answer-started",
            "ai-answer-progress",
            VAULT_LOCKED,
        ] {
            let id = tauri::test::get_ipc_response(&main, listen(event))
                .unwrap_or_else(|refused| panic!("listen {event}: {refused}"))
                .deserialize::<serde_json::Value>()
                .unwrap();
            tauri::test::get_ipc_response(
                &main,
                request(
                    "plugin:event|unlisten",
                    serde_json::json!({ "event": event, "eventId": id }),
                ),
            )
            .unwrap_or_else(|refused| panic!("unlisten {event}: {refused}"));
        }
        let Err(refused) = tauri::test::get_ipc_response(&other, listen("ai-model-add-progress"))
        else {
            panic!("another window must not listen");
        };
        assert!(
            refused.as_str().unwrap().contains("not allowed"),
            "{refused}"
        );
        let Err(refused) = tauri::test::get_ipc_response(
            &main,
            request(
                "plugin:event|emit",
                serde_json::json!({ "event": "FAKE-page-event", "payload": null }),
            ),
        ) else {
            panic!("the page must not emit");
        };
        assert!(
            refused.as_str().unwrap().contains("not allowed"),
            "{refused}"
        );
    }
}

#[cfg(test)]
mod audit_history_ipc_tests {
    use super::*;

    fn request(url: &str) -> tauri::webview::InvokeRequest {
        tauri::webview::InvokeRequest {
            cmd: "vault_history".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().unwrap(),
            body: tauri::ipc::InvokeBody::default(),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        }
    }

    /// D129: a read that fails, as on a storage error, gives the fixed "could not be read and
    /// verified" error and never a damage warning; other errors (a lock, say) pass through.
    #[test]
    fn audit_history_turns_a_failed_read_into_history_unverified() {
        for error in [
            VaultError::Storage,
            VaultError::Corrupt,
            VaultError::Unreadable,
        ] {
            let Err(failure) = audit_history_result(Err(PublicError::from(error))) else {
                panic!("a failed read must stay a failure");
            };
            assert_eq!(failure.code, "history_unverified");
            assert_eq!(failure.message_key, "interface.history.error.unverified");
        }
        for (error, code) in [
            (
                VaultError::Locked,
                PublicError::from(VaultError::Locked).code,
            ),
            (
                VaultError::Cancelled,
                PublicError::from(VaultError::Cancelled).code,
            ),
        ] {
            let Err(failure) = audit_history_result(Err(PublicError::from(error))) else {
                panic!("a failed read must stay a failure");
            };
            assert_eq!(failure.code, code);
        }
    }

    /// D129: the warning's date is the last entry shown, and there is one only when the history
    /// is not complete and something is shown.
    #[test]
    fn audit_history_dates_the_warning_from_the_last_entry_shown() {
        let entries = || {
            vec![
                history::HistoryEntry::new(history::HistoryEvent::Created, 1_000),
                history::HistoryEntry::new(history::HistoryEvent::Unlocked, 2_000),
            ]
        };
        let later = || {
            vec![
                history::HistoryEntry::new(history::HistoryEvent::Imported, 5_000),
                history::HistoryEntry::new(history::HistoryEvent::Renamed, 6_000),
            ]
        };
        let shown = |entries, later, complete| {
            AuditHistory::from(vault::HistoryView {
                entries,
                later,
                complete,
                every_event_shown: complete,
                about_hidden_people: 0,
            })
        };
        let partial = shown(entries(), Vec::new(), false);
        assert!(!partial.complete);
        assert_eq!(partial.entries.len(), 2);
        assert_eq!(partial.checked_until_ms, Some(2_000));
        assert_eq!(partial.checked_from_ms, None);
        let whole = shown(entries(), Vec::new(), true);
        assert!(whole.complete);
        assert_eq!(whole.checked_until_ms, None);
        assert_eq!(whole.checked_from_ms, None);
        let nothing = shown(Vec::new(), Vec::new(), false);
        assert!(!nothing.complete && nothing.entries.is_empty());
        assert_eq!(nothing.checked_until_ms, None);
        // D146: a gap between the two checked ends is dated from both sides.
        let both = shown(entries(), later(), false);
        assert_eq!((both.entries.len(), both.later_entries.len()), (2, 2));
        assert_eq!(both.checked_until_ms, Some(2_000));
        assert_eq!(both.checked_from_ms, Some(5_000));
        let end_only = shown(Vec::new(), later(), false);
        assert_eq!(end_only.checked_until_ms, None);
        assert_eq!(end_only.checked_from_ms, Some(5_000));
    }

    /// Use the real generated production capability authority, not mock_context's
    /// empty/permissive authority. Only the OS runtime is mocked; vault I/O is real.
    #[test]
    fn audit_history_rpc_uses_the_main_window_capability_and_redacts_native_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("FAKE-vault");
        let store = Arc::new(VaultStore::new(root.clone()));
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .invoke_handler(tauri::generate_handler![vault_history])
            .build(production_context())
            .unwrap();
        let main = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let other = tauri::WebviewWindowBuilder::new(&app, "FAKE-ungranted", Default::default())
            .build()
            .unwrap();
        let local = if cfg!(any(windows, target_os = "android")) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        for (view, url) in [(&other, local), (&main, "https://example.invalid")] {
            let Err(denied) = tauri::test::get_ipc_response(view, request(url)) else {
                panic!("ungranted IPC must fail");
            };
            assert!(denied.as_str().unwrap().contains("not allowed"), "{denied}");
        }
        let Err(locked) = tauri::test::get_ipc_response(&main, request(local)) else {
            panic!("IPC must fail");
        };
        assert_eq!(locked["code"], "locked");
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Avery", 1)
            .unwrap();
        store.create_profile("FAKE Blake", 2).unwrap();
        let response = tauri::test::get_ipc_response(&main, request(local))
            .unwrap()
            .deserialize::<serde_json::Value>()
            .unwrap();
        // An intact history is complete, with no "checked until" time (D129).
        let top: std::collections::BTreeSet<_> = response
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            top,
            [
                "aboutHiddenPeople",
                "checkedFromMs",
                "checkedUntilMs",
                "complete",
                "entries",
                "everyEventShown",
                "laterEntries"
            ]
            .into()
        );
        assert_eq!(response["complete"], true);
        assert_eq!(response["everyEventShown"], true);
        assert!(response["checkedUntilMs"].is_null());
        let rows = &response["entries"];
        assert_eq!(rows[0]["event"], "created");
        assert!(rows[0]["name"].is_null());
        assert_eq!(rows[1]["event"], "profileCreated");
        assert_eq!(rows[1]["name"], "FAKE Blake");
        let keys: std::collections::BTreeSet<_> = rows[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "seq",
                "atMs",
                "app",
                "event",
                "name",
                "oldName",
                "from",
                "fromTotal",
                "to",
                "toTotal",
                "how",
                "place",
                "previousSession"
            ]
            .into_iter()
            .collect()
        );
        // Corrupt every encrypted object in this disposable synthetic vault. Its only history
        // piece no longer authenticates, so nothing is shown and the view is not complete (D129).
        for file in std::fs::read_dir(root.join("objects")).unwrap() {
            std::fs::write(file.unwrap().path(), b"FAKE damaged ciphertext").unwrap();
        }
        let damaged = tauri::test::get_ipc_response(&main, request(local))
            .unwrap()
            .deserialize::<serde_json::Value>()
            .unwrap();
        assert_eq!(
            damaged,
            serde_json::json!({
                "entries": [],
                "laterEntries": [],
                "complete": false,
                "checkedUntilMs": null,
                "checkedFromMs": null,
                "everyEventShown": false,
                "aboutHiddenPeople": 0
            })
        );
        store.lock();
        let Err(locked) = tauri::test::get_ipc_response(&main, request(local)) else {
            panic!("IPC must fail");
        };
        assert_eq!(locked["code"], "locked");
    }
}

#[cfg(test)]
mod page_boxes_command_tests {
    use super::*;
    use pdf_unlock::Refusal;
    use pdf_view::BoxesOutcome;

    #[test]
    fn the_answer_gives_fractions_or_none_with_why_and_refusals_as_for_a_page() {
        assert_eq!(
            PageBoxesAnswer::from_outcome(
                BoxesOutcome::Found(vec![[0, 6_553, 65_535, 13_107]]),
                false
            )
            .unwrap(),
            PageBoxesAnswer {
                rects: vec![[0.0, 6_553.0 / 65_535.0, 1.0, 13_107.0 / 65_535.0]],
                absent: None,
            }
        );
        let absent =
            PageBoxesAnswer::from_outcome(BoxesOutcome::Absent(page_boxes::Absent::Skewed), false)
                .unwrap();
        assert!(absent.rects.is_empty());
        assert_eq!(
            serde_json::to_value(&absent).unwrap(),
            serde_json::json!({"rects": [], "absent": "skewed"})
        );
        assert_eq!(
            serde_json::to_value(
                PageBoxesAnswer::from_outcome(BoxesOutcome::Found(vec![[1, 2, 3, 4]]), false)
                    .unwrap()
            )
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
            ["rects"]
        );
        for (outcome, given, error) in [
            (
                BoxesOutcome::Refused(Refusal::WrongPassword),
                true,
                VaultError::PdfWrongPassword,
            ),
            (
                BoxesOutcome::Refused(Refusal::WrongPassword),
                false,
                VaultError::PdfLocked,
            ),
            (
                BoxesOutcome::Refused(Refusal::NoSuchPage),
                false,
                VaultError::Invalid,
            ),
            (
                BoxesOutcome::Refused(Refusal::Damaged),
                false,
                VaultError::PdfViewFailed,
            ),
            (BoxesOutcome::Cancelled, false, VaultError::Cancelled),
            (BoxesOutcome::NoSandbox, false, VaultError::PdfViewNoSandbox),
            (BoxesOutcome::Failed, false, VaultError::PdfViewFailed),
        ] {
            assert_eq!(
                std::mem::discriminant(&PageBoxesAnswer::from_outcome(outcome, given).unwrap_err()),
                std::mem::discriminant(&error)
            );
        }
    }

    #[test]
    fn the_boxes_command_wipes_the_password_and_runs_off_the_main_thread() {
        let source = include_str!("lib.rs");
        let body = |name: &str| {
            let start = source.find(name).unwrap();
            &source[start..start + source[start..].find("\n}\n").unwrap()]
        };
        let command = body("async fn vault_page_boxes(");
        assert!(command.contains("run_blocking("));
        assert!(command.contains("pdf_view::ViewTicket::boxes()"));
        assert!(command.contains("pdf_view::boxes_in_helper("));
        assert!(body("impl Drop for PageBoxesRequest").contains("password.zeroize()"));
        assert!(source.contains("            vault_page_boxes,\n"));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod extraction_acceptance_tests;

// The demo letters' route, first half (manual, ignored): real FAKE PDFs through the document-text command.
#[cfg(all(test, target_os = "linux"))]
mod demo_pdf_route_tests;

/// The document-text and page-view commands' refusals, which come before anything is decrypted or
/// any helper is started: so they run without the PDF helper.
#[cfg(test)]
mod document_text_refusal_tests {
    use super::*;

    struct Fixture {
        _temp: tempfile::TempDir,
        app: tauri::App<tauri::test::MockRuntime>,
        store: Arc<VaultStore>,
        pdf: Uuid,
        not_pdf: Uuid,
    }

    /// A mock app over an unlocked FAKE vault holding a PDF and a text file.
    fn fixture() -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("FAKE-vault")));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Zorvana", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let source = |name: &str, bytes: &[u8]| vault::ImportSource {
            display_name: name.to_owned(),
            reader: Box::new(std::io::Cursor::new(bytes.to_vec())),
        };
        let imported = store
            .import(
                profile,
                vec![],
                vec![
                    source("FAKE letter.pdf", b"%PDF-1.7 FAKE letter"),
                    source("FAKE notes.txt", b"FAKE notes, not a PDF"),
                ],
                2,
            )
            .unwrap()
            .imported;
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(Arc::new(PendingPicks::default()))
            .build(production_context())
            .unwrap();
        Fixture {
            _temp: temp,
            app,
            store,
            pdf: imported[0],
            not_pdf: imported[1],
        }
    }

    /// The command's error code, or `None` when it answered.
    fn refused(
        fixture: &Fixture,
        record_id: Uuid,
        password: Option<String>,
    ) -> Option<&'static str> {
        tauri::async_runtime::block_on(vault_document_text(
            fixture.app.state(),
            fixture.app.state(),
            DocumentTextRequest {
                record_id,
                read_id: Uuid::new_v4(),
                password,
            },
        ))
        .err()
        .map(|error| error.code)
    }

    #[test]
    fn a_document_password_past_the_limit_is_refused_before_the_record_is_looked_up() {
        let fixture = fixture();
        let too_long = || Some("x".repeat(pdf_unlock::MAX_PASSWORD_BYTES + 1));
        // Before the lookup: an unknown record with that password is "invalid", not "not found".
        assert_eq!(
            refused(&fixture, Uuid::new_v4(), too_long()),
            Some("invalid")
        );
        assert_eq!(refused(&fixture, fixture.pdf, too_long()), Some("invalid"));
    }

    #[test]
    fn an_unknown_document_is_not_found() {
        let fixture = fixture();
        assert_eq!(refused(&fixture, Uuid::new_v4(), None), Some("not_found"));
    }

    #[test]
    fn a_text_file_is_not_a_pdf() {
        let fixture = fixture();
        assert_eq!(refused(&fixture, fixture.not_pdf, None), Some("not_pdf"));
    }

    #[test]
    fn a_hidden_document_is_not_found_whatever_it_is() {
        let fixture = fixture();
        fixture.store.hide_record(fixture.not_pdf, 3).unwrap();
        // Hidden is checked first: the hidden text file is not found, not "not a PDF".
        assert_eq!(refused(&fixture, fixture.not_pdf, None), Some("not_found"));
    }

    /// The page-view command's error code for page 0, or `None` when it answered.
    fn view_refused(
        fixture: &Fixture,
        record_id: Uuid,
        password: Option<String>,
    ) -> Option<&'static str> {
        tauri::async_runtime::block_on(vault_view_page(
            fixture.app.state(),
            fixture.app.state(),
            ViewPageRequest {
                record_id,
                page: 0,
                width: 800,
                password,
            },
        ))
        .err()
        .map(|error| error.code)
    }

    #[test]
    fn a_page_view_password_past_the_limit_is_refused_before_the_record_is_looked_up() {
        let fixture = fixture();
        let too_long = || Some("x".repeat(pdf_unlock::MAX_PASSWORD_BYTES + 1));
        assert_eq!(
            view_refused(&fixture, Uuid::new_v4(), too_long()),
            Some("invalid")
        );
        assert_eq!(
            view_refused(&fixture, fixture.pdf, too_long()),
            Some("invalid")
        );
    }

    #[test]
    fn a_page_of_an_unknown_document_is_not_found() {
        let fixture = fixture();
        assert_eq!(
            view_refused(&fixture, Uuid::new_v4(), None),
            Some("not_found")
        );
    }

    #[test]
    fn a_page_of_a_hidden_document_is_not_found() {
        let fixture = fixture();
        fixture.store.hide_record(fixture.pdf, 3).unwrap();
        assert_eq!(view_refused(&fixture, fixture.pdf, None), Some("not_found"));
    }

    /// The page-boxes command's error code for a span of page 0, or `None` when it answered.
    fn boxes_refused(
        fixture: &Fixture,
        record_id: Uuid,
        quoted: String,
        password: Option<String>,
    ) -> Option<&'static str> {
        tauri::async_runtime::block_on(vault_page_boxes(
            fixture.app.state(),
            PageBoxesRequest {
                record_id,
                page: 0,
                start: 0,
                end: 5,
                quoted,
                password,
            },
        ))
        .err()
        .map(|error| error.code)
    }

    #[test]
    fn a_boxes_request_with_a_quote_or_password_past_its_limit_is_refused_before_the_lookup() {
        let fixture = fixture();
        let long_quote = "x".repeat(page_boxes::MAX_SPAN_TEXT_BYTES + 1);
        let long_password = Some("x".repeat(pdf_unlock::MAX_PASSWORD_BYTES + 1));
        assert_eq!(
            boxes_refused(&fixture, Uuid::new_v4(), long_quote, None),
            Some("invalid")
        );
        assert_eq!(
            boxes_refused(&fixture, Uuid::new_v4(), "FAKE".to_owned(), long_password),
            Some("invalid")
        );
    }

    #[test]
    fn boxes_on_an_unknown_document_are_not_found() {
        let fixture = fixture();
        assert_eq!(
            boxes_refused(&fixture, Uuid::new_v4(), "FAKE".to_owned(), None),
            Some("not_found")
        );
    }
}

/// The commands that make, open and change a vault, and that hide what is in it, through the
/// command itself: what each leaves of the picks and read texts a session holds.
#[cfg(test)]
mod vault_command_tests {
    use super::*;

    const PASSPHRASE: &str = "river-azimuth-cobalt-sparrow-934";
    const NEW_PASSPHRASE: &str = "harbor-quartz-lantern-meadow-517";
    const WRONG_PASSPHRASE: &str = "wrong-FAKE-passphrase-for-nobody";

    struct Fixture {
        _temp: tempfile::TempDir,
        app: tauri::App<tauri::test::MockRuntime>,
        store: Arc<VaultStore>,
        picks: Arc<PendingPicks>,
    }

    /// A mock app over a FAKE vault folder: with an open vault holding "FAKE Zorvana", or empty.
    fn fixture(created: bool) -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("FAKE-vault")));
        if created {
            store.create(PASSPHRASE, "FAKE Zorvana", 1).unwrap();
        }
        let picks = Arc::new(PendingPicks::default());
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .manage(Arc::clone(&picks))
            .manage(Arc::new(AttemptThrottle::new(None)))
            .build(production_context())
            .unwrap();
        Fixture {
            _temp: temp,
            app,
            store,
            picks,
        }
    }

    fn code<T>(result: CommandResult<T>) -> Option<&'static str> {
        result.err().map(|error| error.code)
    }

    fn ok<T>(result: CommandResult<T>) -> T {
        result.unwrap_or_else(|error| panic!("refused: {}", error.code))
    }

    /// A restore pick in this session: it stands for every pick a new session ends.
    fn pick(fixture: &Fixture) -> Uuid {
        let path = tauri_plugin_fs::FilePath::Path("/FAKE/backup.mycarlosbackup".into());
        fixture.picks.restores.store(fixture.picks.session(), path)
    }

    fn pick_is_live(fixture: &Fixture, pick: Uuid) -> bool {
        fixture
            .picks
            .restores
            .peek_within(pick, fixture.picks.session(), RESTORE_PICK_TTL)
            .is_some()
    }

    fn person(fixture: &Fixture, name: &str) -> Uuid {
        let snapshot = fixture.store.snapshot().unwrap();
        snapshot
            .profiles
            .iter()
            .find(|profile| profile.display_name == name)
            .unwrap()
            .id
    }

    fn import(fixture: &Fixture, profile: Uuid, name: &str) -> Uuid {
        fixture
            .store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: name.to_owned(),
                    reader: Box::new(std::io::Cursor::new(
                        format!("%PDF-1.7 {name}").into_bytes(),
                    )),
                }],
                2,
            )
            .unwrap()
            .imported[0]
    }

    /// A document's text as the reader read it, kept for a later save.
    fn read_text(fixture: &Fixture, record_id: Uuid) -> Uuid {
        fixture.picks.store_text(
            fixture.picks.session(),
            TextTicket {
                record_id,
                cut_after_page: None,
                truncated: false,
                pages_missing: false,
                last_index: Some(0),
                page_count: 1,
                pages_digest: pages_digest([(0, "FAKE text")]),
            },
        )
    }

    fn create(fixture: &Fixture, person: &str) -> CommandResult<VaultSnapshot> {
        tauri::async_runtime::block_on(vault_create(
            fixture.app.state(),
            fixture.app.state(),
            fixture.app.state(),
            CreateVaultRequest {
                passphrase: PASSPHRASE.to_owned(),
                initial_profile_name: person.to_owned(),
                vault_name: None,
            },
        ))
    }

    #[test]
    fn creating_a_vault_opens_it_with_its_first_person_in_a_new_session() {
        let fixture = fixture(false);
        let pick = pick(&fixture);
        let snapshot = ok(create(&fixture, "FAKE Zorvana"));
        assert!(snapshot
            .profiles
            .iter()
            .any(|profile| profile.display_name == "FAKE Zorvana"));
        assert!(!pick_is_live(&fixture, pick));
    }

    #[test]
    fn creating_over_a_vault_is_refused_and_leaves_the_session_alone() {
        let fixture = fixture(true);
        let pick = pick(&fixture);
        assert_eq!(
            code(create(&fixture, "FAKE Neralis")),
            Some("already_exists")
        );
        assert!(pick_is_live(&fixture, pick));
        let snapshot = fixture.store.snapshot().unwrap();
        assert!(!snapshot
            .profiles
            .iter()
            .any(|profile| profile.display_name == "FAKE Neralis"));
    }

    fn unlock(fixture: &Fixture, passphrase: &str) -> CommandResult<VaultSnapshot> {
        tauri::async_runtime::block_on(vault_unlock(
            fixture.app.state(),
            fixture.app.state(),
            fixture.app.state(),
            PassphraseRequest {
                passphrase: passphrase.to_owned(),
            },
        ))
    }

    #[test]
    fn a_wrong_passphrase_leaves_the_vault_locked_and_the_session_alone() {
        let fixture = fixture(true);
        fixture.store.lock();
        let pick = pick(&fixture);
        assert_eq!(
            code(unlock(&fixture, WRONG_PASSPHRASE)),
            Some("wrong_passphrase")
        );
        assert!(pick_is_live(&fixture, pick));
        assert!(matches!(fixture.store.status(), Ok(VaultStatus::Locked)));
    }

    #[test]
    fn the_right_passphrase_opens_the_vault_in_a_new_session() {
        let fixture = fixture(true);
        fixture.store.lock();
        let pick = pick(&fixture);
        let snapshot = ok(unlock(&fixture, PASSPHRASE));
        assert!(snapshot
            .profiles
            .iter()
            .any(|profile| profile.display_name == "FAKE Zorvana"));
        assert!(!pick_is_live(&fixture, pick));
    }

    fn change_passphrase(fixture: &Fixture, current: &str) -> CommandResult<()> {
        tauri::async_runtime::block_on(vault_change_passphrase(
            fixture.app.state(),
            fixture.app.state(),
            ChangePassphraseRequest {
                current_passphrase: current.to_owned(),
                new_passphrase: NEW_PASSPHRASE.to_owned(),
            },
        ))
    }

    #[test]
    fn a_passphrase_change_with_a_wrong_current_one_is_refused_and_changes_nothing() {
        let fixture = fixture(true);
        assert_eq!(
            code(change_passphrase(&fixture, WRONG_PASSPHRASE)),
            Some("wrong_passphrase")
        );
        fixture.store.lock();
        fixture.store.unlock(PASSPHRASE).unwrap();
    }

    #[test]
    fn after_a_passphrase_change_only_the_new_one_opens_the_vault() {
        let fixture = fixture(true);
        ok(change_passphrase(&fixture, PASSPHRASE));
        fixture.store.lock();
        assert!(matches!(
            fixture.store.unlock(PASSPHRASE),
            Err(VaultError::WrongPassphrase)
        ));
        fixture.store.unlock(NEW_PASSPHRASE).unwrap();
    }

    #[test]
    fn hiding_a_document_forgets_its_read_text_and_no_other_documents() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let hidden = import(&fixture, zorvana, "FAKE letter.pdf");
        let kept = import(&fixture, zorvana, "FAKE results.pdf");
        let (hidden_text, kept_text) = (read_text(&fixture, hidden), read_text(&fixture, kept));
        ok(tauri::async_runtime::block_on(vault_hide_record(
            fixture.app.state(),
            fixture.app.state(),
            RecordIdRequest { record_id: hidden },
        )));
        assert!(fixture.picks.peek_text(hidden_text, hidden).is_err());
        assert!(fixture.picks.peek_text(kept_text, kept).is_ok());
        let snapshot = fixture.store.snapshot().unwrap();
        let record = snapshot.records.iter().find(|record| record.id == hidden);
        assert!(record.is_some_and(|record| record.hidden.is_some()));
    }

    fn hide_person(fixture: &Fixture, profile_id: Uuid) -> CommandResult<()> {
        tauri::async_runtime::block_on(vault_hide_profile(
            fixture.app.state(),
            fixture.app.state(),
            ProfileIdRequest { profile_id },
        ))
    }

    #[test]
    fn hiding_a_person_forgets_the_read_text_of_their_documents_only() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let neralis = fixture.store.create_profile("FAKE Neralis", 3).unwrap();
        let theirs = import(&fixture, neralis, "FAKE letter.pdf");
        let other = import(&fixture, zorvana, "FAKE results.pdf");
        let (their_text, other_text) = (read_text(&fixture, theirs), read_text(&fixture, other));
        ok(hide_person(&fixture, neralis));
        assert!(fixture.picks.peek_text(their_text, theirs).is_err());
        assert!(fixture.picks.peek_text(other_text, other).is_ok());
    }

    #[test]
    fn a_refused_hide_of_the_last_person_forgets_nothing() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let theirs = import(&fixture, zorvana, "FAKE letter.pdf");
        let text = read_text(&fixture, theirs);
        assert_eq!(
            code(hide_person(&fixture, zorvana)),
            Some("last_visible_profile")
        );
        assert!(fixture.picks.peek_text(text, theirs).is_ok());
    }

    #[allow(clippy::disallowed_methods)] // A simulated lost file, in a FAKE test vault.
    /// Two documents, then the second one's file is lost and the vault opened again: it opens
    /// read-only, with that document unavailable. Returns (the healthy one, the lost one).
    fn vault_with_a_lost_file(fixture: &Fixture) -> (Uuid, Uuid) {
        // The objects folder also holds the history's segments, and an import adds to the
        // history; a PDF also keeps its raw original as a second object. So no count of new files
        // is assumed: the lost document is made four times the largest segment's plaintext, every
        // new file at least that size is its own (its object and its kept original), and all of
        // them are removed. What is checked is the outcome.
        const LOST_BYTES: usize = 4 * history::SEGMENT_PLAINTEXT_BYTES;
        let zorvana = person(fixture, "FAKE Zorvana");
        let objects = fixture._temp.path().join("FAKE-vault").join("objects");
        let files = || -> std::collections::HashSet<std::ffi::OsString> {
            std::fs::read_dir(&objects)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect()
        };
        let healthy = import(fixture, zorvana, "FAKE results.pdf");
        let before = files();
        let mut letter = b"%PDF-1.7 FAKE letter ".to_vec();
        letter.resize(LOST_BYTES, b'x');
        let lost = fixture
            .store
            .import(
                zorvana,
                vec![],
                vec![vault::ImportSource {
                    display_name: "FAKE letter.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(letter)),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        let added: Vec<_> = files()
            .difference(&before)
            .filter(|name| {
                let size = std::fs::metadata(objects.join(name)).unwrap().len();
                size >= LOST_BYTES as u64
            })
            .cloned()
            .collect();
        assert!(!added.is_empty(), "the large document's files are found");
        fixture.store.lock();
        for name in &added {
            std::fs::remove_file(objects.join(name)).unwrap();
        }
        fixture.store.unlock(PASSPHRASE).unwrap();
        let snapshot = fixture.store.snapshot().unwrap();
        assert!(snapshot.recovery.is_some());
        let available = |id: Uuid| {
            snapshot
                .records
                .iter()
                .find(|record| record.id == id)
                .unwrap()
                .available
        };
        assert!(!available(lost), "the lost document is unavailable");
        assert!(available(healthy), "the other document is untouched");
        (healthy, lost)
    }

    #[test]
    fn hiding_the_damaged_documents_forgets_their_read_text_only() {
        let fixture = fixture(true);
        let (healthy, lost) = vault_with_a_lost_file(&fixture);
        let (lost_text, healthy_text) = (read_text(&fixture, lost), read_text(&fixture, healthy));
        let hidden = ok(tauri::async_runtime::block_on(
            vault_hide_unavailable_records(
                fixture.app.state(),
                fixture.app.state(),
                HideUnavailableRequest {
                    confirmed: vec![lost],
                    hidden_people_documents: 0,
                    hidden_folder_documents: 0,
                },
            ),
        ));
        assert_eq!(hidden, vec![lost]);
        assert!(fixture.picks.peek_text(lost_text, lost).is_err());
        assert!(fixture.picks.peek_text(healthy_text, healthy).is_ok());
        assert!(fixture.store.snapshot().unwrap().recovery.is_none());
    }

    #[test]
    fn changing_a_persons_details_ends_every_read_text_and_keeps_the_details() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let document = import(&fixture, zorvana, "FAKE letter.pdf");
        let text = read_text(&fixture, document);
        ok(tauri::async_runtime::block_on(
            vault_update_profile_details(
                fixture.app.state(),
                fixture.app.state(),
                ProfileDetailsRequest {
                    profile_id: zorvana,
                    details: vault::ProfileDetails {
                        full_name: Some("FAKE Zorvana Quillfeather".to_owned()),
                        birth_date: None,
                        previous_full_names: None,
                    },
                    today: vault::utc_date_text(now_ms()),
                },
            ),
        ));
        // The AI helper's re-check reads the details: a text read before them is not saved.
        assert!(fixture.picks.peek_text(text, document).is_err());
        let snapshot = fixture.store.snapshot().unwrap();
        let profile = snapshot.profiles.iter().find(|p| p.id == zorvana).unwrap();
        assert_eq!(
            profile.full_name.as_deref(),
            Some("FAKE Zorvana Quillfeather")
        );
    }

    #[test]
    fn a_recovery_key_is_shown_for_the_right_passphrase_only() {
        let fixture = fixture(true);
        let begin = |passphrase: &str| {
            tauri::async_runtime::block_on(vault_recovery_key_begin(
                fixture.app.state(),
                fixture.app.state(),
                PassphraseRequest {
                    passphrase: passphrase.to_owned(),
                },
            ))
        };
        assert_eq!(code(begin(WRONG_PASSPHRASE)), Some("wrong_passphrase"));
        let shown = ok(begin(PASSPHRASE));
        // The key the patient writes down is one the vault can read back.
        assert!(vault::decode_recovery_key(&shown.0).is_ok());
    }

    #[test]
    fn a_recovery_key_being_set_up_has_a_label_until_it_is_cancelled() {
        let fixture = fixture(true);
        let label =
            || tauri::async_runtime::block_on(vault_recovery_key_label(fixture.app.state()));
        let invalid = Some(PublicError::from(VaultError::Invalid).code);
        // None is being set up: there is no label to print.
        assert_eq!(code(label()), invalid);
        ok(tauri::async_runtime::block_on(vault_recovery_key_begin(
            fixture.app.state(),
            fixture.app.state(),
            PassphraseRequest {
                passphrase: PASSPHRASE.to_owned(),
            },
        )));
        assert!(!ok(label()).is_empty());
        ok(tauri::async_runtime::block_on(vault_recovery_key_cancel(
            fixture.app.state(),
        )));
        assert_eq!(code(label()), invalid);
        // Cancelling with none being set up, or with the vault locked, is not an error.
        ok(tauri::async_runtime::block_on(vault_recovery_key_cancel(
            fixture.app.state(),
        )));
        fixture.store.lock();
        ok(tauri::async_runtime::block_on(vault_recovery_key_cancel(
            fixture.app.state(),
        )));
    }

    /// The identity hint for a document: computers only (a phone answers none before reading).
    #[cfg(desktop)]
    fn shared_identity(
        fixture: &Fixture,
        record_id: Uuid,
    ) -> CommandResult<Option<document_identity::FoundIdentity>> {
        tauri::async_runtime::block_on(vault_shared_identity(fixture.app.state(), record_id))
    }

    #[cfg(desktop)]
    #[test]
    fn an_identity_hint_for_an_unknown_document_is_not_found() {
        let fixture = fixture(true);
        assert_eq!(
            code(shared_identity(&fixture, Uuid::new_v4())),
            Some("not_found")
        );
    }

    #[cfg(desktop)]
    #[test]
    fn a_persons_own_document_gets_no_identity_hint_and_is_not_read() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let document = import(&fixture, zorvana, "FAKE letter.pdf");
        // Only a document still in Shared with me gets a hint; this one is filed already.
        assert!(ok(shared_identity(&fixture, document)).is_none());
    }

    /// The erase-by-username dialog's words (#489), which its command (given the app) shows.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_set_aside_by_username_names_the_vault_as_typed_and_the_folder_of_every_vault() {
        let folder = std::path::Path::new("/home/FAKE/.local/share/ca.carlos.mycarlos/vault-home");
        let warning = set_aside_named_warning_in(folder, "FAKE Zorvana", UiLocale::En).unwrap();
        assert!(
            warning.contains("\u{2068}FAKE Zorvana\u{2069}"),
            "{warning}"
        );
        assert!(
            warning.contains(&format!("\u{2068}{}\u{2069}", folder.display())),
            "{warning}"
        );
        let plain = warning.replace(['\u{2068}', '\u{2069}'], "");
        assert!(plain.contains(SET_ASIDE_KEPT), "{warning}");
    }

    fn prepare_export(
        fixture: &Fixture,
        profile_id: Uuid,
        passphrase: Option<&str>,
    ) -> CommandResult<ProfileExportPrepared> {
        tauri::async_runtime::block_on(vault_profile_export_prepare(
            fixture.app.state(),
            fixture.app.state(),
            ProfileExportPrepareRequest {
                profile_id,
                include_history: false,
                passphrase: passphrase.map(str::to_owned),
            },
        ))
    }

    fn export_is_kept(fixture: &Fixture, export_id: Uuid) -> bool {
        fixture
            .picks
            .profile_exports
            .peek_within(export_id, fixture.picks.session(), TEXT_TICKET_TTL)
            .is_some()
    }

    #[test]
    fn a_person_export_without_a_passphrase_is_given_a_key_shown_once_and_kept_for_saving() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        import(&fixture, zorvana, "FAKE letter.pdf");
        let prepared = ok(prepare_export(&fixture, zorvana, None));
        assert!(prepared
            .generated_key
            .as_ref()
            .is_some_and(|key| !key.0.is_empty()));
        assert_eq!(prepared.summary.documents, 1);
        assert!(export_is_kept(&fixture, prepared.export_id));
    }

    #[test]
    fn the_vaults_own_passphrase_is_refused_for_a_person_export() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        assert_eq!(
            code(prepare_export(&fixture, zorvana, Some(PASSPHRASE))),
            Some("weak_passphrase")
        );
        // A passphrase of its own is taken, and no key is made for it.
        let prepared = ok(prepare_export(&fixture, zorvana, Some(NEW_PASSPHRASE)));
        assert!(prepared.generated_key.is_none());
        assert!(export_is_kept(&fixture, prepared.export_id));
    }

    #[test]
    fn a_person_is_made_with_the_details_given() {
        let fixture = fixture(true);
        let neralis = ok(tauri::async_runtime::block_on(vault_create_profile(
            fixture.app.state(),
            NameRequest {
                display_name: "FAKE Neralis".to_owned(),
                details: vault::ProfileDetails {
                    full_name: Some("FAKE Neralis Ostrowe".to_owned()),
                    birth_date: None,
                    previous_full_names: None,
                },
                today: None,
            },
        )));
        let snapshot = fixture.store.snapshot().unwrap();
        let profile = snapshot.profiles.iter().find(|p| p.id == neralis).unwrap();
        assert_eq!(profile.display_name, "FAKE Neralis");
        assert_eq!(profile.full_name.as_deref(), Some("FAKE Neralis Ostrowe"));
    }

    fn create_folder(
        fixture: &Fixture,
        profile_id: Uuid,
        parent_id: Option<Uuid>,
        name: &str,
    ) -> Uuid {
        ok(tauri::async_runtime::block_on(vault_create_folder(
            fixture.app.state(),
            FolderRequest {
                profile_id,
                parent_id,
                name: name.to_owned(),
            },
        )))
    }

    fn folder(fixture: &Fixture, folder_id: Uuid) -> vault::VaultFolder {
        let snapshot = fixture.store.snapshot().unwrap();
        snapshot
            .folders
            .into_iter()
            .find(|folder| folder.id == folder_id)
            .unwrap()
    }

    #[test]
    fn a_folder_is_made_inside_the_folder_given() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let letters = create_folder(&fixture, zorvana, None, "FAKE Letters");
        let older = create_folder(&fixture, zorvana, Some(letters), "FAKE Older");
        let made = folder(&fixture, older);
        assert_eq!((made.profile_id, made.parent_id), (zorvana, Some(letters)));
        assert_eq!(made.name, "FAKE Older");
    }

    #[test]
    fn a_folder_is_renamed_and_moved_by_its_update() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let letters = create_folder(&fixture, zorvana, None, "FAKE Letters");
        let older = create_folder(&fixture, zorvana, Some(letters), "FAKE Older");
        ok(tauri::async_runtime::block_on(vault_update_folder(
            fixture.app.state(),
            UpdateFolderRequest {
                folder_id: older,
                parent_id: None,
                name: "FAKE Archive".to_owned(),
            },
        )));
        let moved = folder(&fixture, older);
        assert_eq!(
            (moved.parent_id, moved.name.as_str()),
            (None, "FAKE Archive")
        );
    }

    #[test]
    fn renaming_a_person_ends_every_read_text_and_renames_them() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let document = import(&fixture, zorvana, "FAKE letter.pdf");
        let text = read_text(&fixture, document);
        ok(tauri::async_runtime::block_on(vault_rename_profile(
            fixture.app.state(),
            fixture.app.state(),
            RenameProfileRequest {
                profile_id: zorvana,
                display_name: "FAKE Neralis".to_owned(),
            },
        )));
        // The AI helper's re-check reads the name: a text read before it is not saved.
        assert!(fixture.picks.peek_text(text, document).is_err());
        assert_eq!(person(&fixture, "FAKE Neralis"), zorvana);
    }

    #[test]
    fn hiding_a_folder_forgets_the_read_text_of_the_documents_that_leave_with_it_only() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let letters = create_folder(&fixture, zorvana, None, "FAKE Letters");
        let filed = fixture
            .store
            .import(
                zorvana,
                vec![letters],
                vec![vault::ImportSource {
                    display_name: "FAKE letter.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.7 FAKE filed".to_vec())),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        let loose = import(&fixture, zorvana, "FAKE results.pdf");
        let (filed_text, loose_text) = (read_text(&fixture, filed), read_text(&fixture, loose));
        ok(tauri::async_runtime::block_on(vault_hide_folder(
            fixture.app.state(),
            fixture.app.state(),
            FolderIdRequest { folder_id: letters },
        )));
        assert!(fixture.picks.peek_text(filed_text, filed).is_err());
        assert!(fixture.picks.peek_text(loose_text, loose).is_ok());
    }

    fn record(fixture: &Fixture, record_id: Uuid) -> vault::VaultRecord {
        let snapshot = fixture.store.snapshot().unwrap();
        snapshot
            .records
            .into_iter()
            .find(|record| record.id == record_id)
            .unwrap()
    }

    #[test]
    fn unhiding_brings_back_that_document_only() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let (letter, results) = (
            import(&fixture, zorvana, "FAKE letter.pdf"),
            import(&fixture, zorvana, "FAKE results.pdf"),
        );
        fixture.store.hide_record(letter, 2).unwrap();
        fixture.store.hide_record(results, 3).unwrap();
        ok(tauri::async_runtime::block_on(vault_unhide_record(
            fixture.app.state(),
            RecordIdRequest { record_id: letter },
        )));
        assert!(record(&fixture, letter).hidden.is_none());
        assert!(record(&fixture, results).hidden.is_some());
    }

    #[test]
    fn restoring_a_person_or_a_folder_brings_back_that_one_only() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let quillon = fixture.store.create_profile("FAKE Quillon", 2).unwrap();
        let ostrava = fixture.store.create_profile("FAKE Ostrava", 2).unwrap();
        let letters = create_folder(&fixture, zorvana, None, "FAKE Letters");
        let scans = create_folder(&fixture, zorvana, None, "FAKE Scans");
        fixture.store.hide_profile(quillon, 2).unwrap();
        fixture.store.hide_profile(ostrava, 2).unwrap();
        fixture.store.hide_folder(letters, 3).unwrap();
        fixture.store.hide_folder(scans, 4).unwrap();
        // Nothing arrived for the person while hidden: there is nothing to offer back.
        let arrived = ok(tauri::async_runtime::block_on(vault_restore_profile(
            fixture.app.state(),
            ProfileIdRequest {
                profile_id: quillon,
            },
        )));
        assert!(arrived.is_empty());
        let snapshot = fixture.store.snapshot().unwrap();
        assert!(snapshot.profiles.iter().any(|p| p.id == quillon));
        assert!(!snapshot.profiles.iter().any(|p| p.id == ostrava));
        assert_eq!(snapshot.hidden_profiles.len(), 1);
        ok(tauri::async_runtime::block_on(vault_restore_folder(
            fixture.app.state(),
            FolderIdRequest { folder_id: letters },
        )));
        assert!(folder(&fixture, letters).hidden.is_none());
        let snapshot = fixture.store.snapshot().unwrap();
        assert!(!snapshot
            .folders
            .iter()
            .any(|f| f.id == scans && f.hidden.is_none()));
    }

    #[test]
    fn a_document_is_filed_in_the_folders_given_alone_or_with_others() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let letters = create_folder(&fixture, zorvana, None, "FAKE Letters");
        let scans = create_folder(&fixture, zorvana, None, "FAKE Scans");
        let (letter, results) = (
            import(&fixture, zorvana, "FAKE letter.pdf"),
            import(&fixture, zorvana, "FAKE results.pdf"),
        );
        ok(tauri::async_runtime::block_on(vault_assign_folders(
            fixture.app.state(),
            AssignFoldersRequest {
                record_id: letter,
                folder_ids: vec![letters],
            },
        )));
        assert_eq!(record(&fixture, letter).folder_ids, [letters]);
        assert!(record(&fixture, results).folder_ids.is_empty());
        ok(tauri::async_runtime::block_on(vault_assign_folders_batch(
            fixture.app.state(),
            AssignFoldersBatchRequest {
                record_ids: vec![letter, results],
                folder_ids: vec![scans],
            },
        )));
        for id in [letter, results] {
            assert!(record(&fixture, id).folder_ids.contains(&scans), "{id}");
        }
    }

    #[test]
    fn a_document_moves_to_the_person_and_folders_given() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let quillon = fixture.store.create_profile("FAKE Quillon", 2).unwrap();
        let theirs = create_folder(&fixture, quillon, None, "FAKE Letters");
        let letter = import(&fixture, zorvana, "FAKE letter.pdf");
        let moved = ok(tauri::async_runtime::block_on(vault_move_to_person(
            fixture.app.state(),
            MoveToPersonRequest {
                record_ids: vec![letter],
                profile_id: quillon,
                folder_ids: vec![theirs],
            },
        )));
        assert_eq!(moved.moved, [letter]);
        assert!(moved.already_there.is_empty());
        let now = record(&fixture, letter);
        assert_eq!((now.profile_id, now.folder_ids), (quillon, vec![theirs]));
    }

    #[test]
    fn saved_ai_answers_are_listed_newest_first_and_read_back_as_text_only() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let letter = import(&fixture, zorvana, "FAKE letter.pdf");
        let input = |term: Option<&str>| vault::AiResultInput {
            tool: if term.is_some() {
                vault::AiTool::Explain
            } else {
                vault::AiTool::Summary
            },
            lang: "en".to_owned(),
            term: term.map(str::to_owned),
            model_name: "FAKE model".to_owned(),
            model_sha256: "ab".repeat(32),
        };
        let older = fixture
            .store
            .save_ai_result(letter, input(None), b"{\"FAKE\":\"older\"}", 10)
            .unwrap();
        let newer = fixture
            .store
            .save_ai_result(
                letter,
                input(Some("FAKE term")),
                b"{\"FAKE\":\"newer\"}",
                20,
            )
            .unwrap();
        // Bytes that are not text: kept by the vault, but never shown as an answer.
        let broken = fixture
            .store
            .save_ai_result(letter, input(Some("FAKE other")), &[0xff, 0xfe, 0xfd], 5)
            .unwrap();
        let list = |record_id: Uuid| {
            tauri::async_runtime::block_on(vault_ai_results(
                fixture.app.state(),
                RecordIdRequest { record_id },
            ))
        };
        let read = |record_id: Uuid, result_id: Uuid| {
            tauri::async_runtime::block_on(vault_ai_result_read(
                fixture.app.state(),
                AiResultRequest {
                    record_id,
                    result_id,
                },
            ))
        };
        assert_eq!(
            ok(list(letter)).iter().map(|r| r.id).collect::<Vec<_>>(),
            vec![newer.id, older.id, broken.id]
        );
        assert_eq!(ok(read(letter, older.id)), "{\"FAKE\":\"older\"}");
        assert_eq!(ok(read(letter, newer.id)), "{\"FAKE\":\"newer\"}");
        assert_eq!(
            code(read(letter, broken.id)),
            Some(PublicError::from(VaultError::Corrupt).code)
        );
        let not_found = Some(PublicError::from(VaultError::NotFound).code);
        assert_eq!(code(read(letter, Uuid::new_v4())), not_found);
        assert_eq!(code(list(Uuid::new_v4())), not_found);
        fixture.store.lock();
        let locked = Some(PublicError::from(VaultError::Locked).code);
        assert_eq!(code(list(letter)), locked);
        assert_eq!(code(read(letter, older.id)), locked);
    }

    #[test]
    fn a_document_s_known_details_name_the_vault_s_people_and_need_it_open() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        fixture.store.create_profile("FAKE Quillon", 2).unwrap();
        let letter = import(&fixture, zorvana, "FAKE letter.pdf");
        let known = |record_id: Uuid| {
            tauri::async_runtime::block_on(vault_record_known_details(
                fixture.app.state(),
                RecordIdRequest { record_id },
            ))
        };
        let names = ok(known(letter)).names;
        assert!(names.iter().any(|name| name == "FAKE Zorvana"));
        assert!(names.iter().any(|name| name == "FAKE Quillon"));
        assert_eq!(
            code(known(Uuid::new_v4())),
            Some(PublicError::from(VaultError::NotFound).code)
        );
        fixture.store.lock();
        assert_eq!(
            code(known(letter)),
            Some(PublicError::from(VaultError::Locked).code)
        );
    }

    #[test]
    fn the_backup_size_grows_with_what_the_vault_holds_and_has_no_video_in_it() {
        let fixture = fixture(true);
        let size = || {
            ok(tauri::async_runtime::block_on(vault_backup_size(
                fixture.app.state(),
            )))
        };
        let before = size();
        assert!(before.total_bytes > 0);
        assert_eq!(before.without_videos_bytes, before.total_bytes);
        assert_eq!((before.video_bytes, before.video_count), (0, 0));
        let zorvana = person(&fixture, "FAKE Zorvana");
        import(&fixture, zorvana, "FAKE letter.pdf");
        let after = size();
        assert!(after.total_bytes > before.total_bytes);
        assert_eq!(after.without_videos_bytes, after.total_bytes);
        fixture.store.lock();
        assert_eq!(
            code(tauri::async_runtime::block_on(vault_backup_size(
                fixture.app.state()
            ))),
            Some(PublicError::from(VaultError::Locked).code)
        );
    }

    #[test]
    fn marking_documents_seen_takes_at_most_the_limit_and_needs_the_vault_open() {
        let fixture = fixture(true);
        let mark = |count: usize| {
            tauri::async_runtime::block_on(vault_mark_seen(
                fixture.app.state(),
                MarkSeenRequest {
                    record_ids: (0..count).map(|_| Uuid::new_v4()).collect(),
                },
            ))
        };
        ok(mark(new_marker::MAX_OPENED));
        assert_eq!(
            code(mark(new_marker::MAX_OPENED + 1)),
            Some(PublicError::from(VaultError::Invalid).code)
        );
        ok(tauri::async_runtime::block_on(vault_mark_all_seen(
            fixture.app.state(),
        )));
        fixture.store.lock();
        let locked = Some(PublicError::from(VaultError::Locked).code);
        assert_eq!(code(mark(1)), locked);
        assert_eq!(
            code(tauri::async_runtime::block_on(vault_mark_all_seen(
                fixture.app.state()
            ))),
            locked
        );
    }

    #[test]
    fn a_move_with_too_many_folders_is_refused_before_the_vault_is_asked() {
        let fixture = fixture(true);
        let zorvana = person(&fixture, "FAKE Zorvana");
        let letter = import(&fixture, zorvana, "FAKE letter.pdf");
        fixture.store.lock();
        let moved = |count: usize| {
            let request = MoveToPersonRequest {
                record_ids: vec![letter],
                profile_id: zorvana,
                folder_ids: (0..count).map(|_| Uuid::new_v4()).collect(),
            };
            match tauri::async_runtime::block_on(vault_move_to_person(fixture.app.state(), request))
            {
                Ok(_) => panic!("moved"),
                Err(error) => error.code,
            }
        };
        // One past the limit is refused as such, though the vault is locked; at the limit the
        // vault is asked, and it is locked.
        let invalid = PublicError::from(VaultError::Invalid).code;
        let locked = PublicError::from(VaultError::Locked).code;
        assert_ne!(invalid, locked);
        assert_eq!(moved(vault::MAX_FOLDER_ASSIGNMENTS + 1), invalid);
        assert_eq!(moved(vault::MAX_FOLDER_ASSIGNMENTS), locked);
    }

    #[test]
    fn the_vault_says_whether_it_is_there_and_open_and_shows_nothing_while_locked() {
        let absent = fixture(false);
        let status = |fixture: &Fixture| {
            ok(tauri::async_runtime::block_on(vault_status(
                fixture.app.state(),
            )))
        };
        assert!(matches!(status(&absent), VaultStatus::Absent));

        let fixture = fixture(true);
        assert!(matches!(status(&fixture), VaultStatus::Unlocked));
        let snapshot = ok(tauri::async_runtime::block_on(vault_snapshot(
            fixture.app.state(),
        )));
        assert!(snapshot
            .profiles
            .iter()
            .any(|p| p.display_name == "FAKE Zorvana"));
        let history = ok(tauri::async_runtime::block_on(vault_history(
            fixture.app.state(),
        )));
        assert!(history.complete && !history.entries.is_empty());

        fixture.store.lock();
        assert!(matches!(status(&fixture), VaultStatus::Locked));
        let locked = PublicError::from(VaultError::Locked).code;
        assert_eq!(
            code(tauri::async_runtime::block_on(vault_snapshot(
                fixture.app.state()
            ))),
            Some(locked)
        );
        // A locked vault's history is not "unverified": it is locked.
        assert_eq!(
            code(tauri::async_runtime::block_on(vault_history(
                fixture.app.state()
            ))),
            Some(locked)
        );
    }

    #[test]
    fn passphrase_rules_are_judged_only_before_a_vault_is_made() {
        let rules = |fixture: &Fixture, passphrase: &str, name: &str| {
            tauri::async_runtime::block_on(vault_passphrase_rules(
                fixture.app.state(),
                PassphraseRulesRequest {
                    passphrase: passphrase.to_owned(),
                    initial_profile_name: name.to_owned(),
                },
            ))
        };
        let absent = fixture(false);
        let good = ok(rules(&absent, PASSPHRASE, "FAKE Zorvana"));
        assert!(good.long_enough && good.not_a_name && good.hard_to_guess);
        let short = ok(rules(&absent, "abc", "FAKE Zorvana"));
        assert!(!short.long_enough);
        // A first person's name past any name's length is refused before it is judged.
        assert_eq!(
            code(rules(&absent, PASSPHRASE, &"x".repeat(481))),
            Some(PublicError::from(VaultError::Invalid).code)
        );
        assert!(ok(rules(&absent, PASSPHRASE, &"x".repeat(480))).long_enough);
        // Nothing was written by asking.
        assert!(matches!(absent.store.status(), Ok(VaultStatus::Absent)));

        let made = fixture(true);
        assert_eq!(
            code(rules(&made, PASSPHRASE, "FAKE Zorvana")),
            Some(PublicError::from(VaultError::AlreadyExists).code)
        );
    }
}

/// The two commands of "Find my other vaults" (#357 4c-2), against a scripted source of vaults:
/// what the search command hands the source and the device counter, and what it answers; what the
/// naming command forwards, and what it refuses before forwarding anything.
#[cfg(test)]
mod found_vault_command_tests {
    use super::*;
    use crate::throttle::{Attempt, Outcome};
    use crate::vault_registry::SlotId;
    use crate::vault_slots::{FindError, FoundVaults};
    use std::sync::Mutex;

    const FARM: &str = "6f1c1f9e-3b0a-4c39-9a51-2d4c8e7b1a20";

    /// What the scripted source does when it is searched.
    enum Search {
        /// One counted try, settled with `outcome`, then these slots and counts.
        Finds(Vec<SlotId>, usize, usize, Outcome),
        /// No try: the search fails with a storage error.
        Fails,
    }

    struct Script {
        store: Arc<VaultStore>,
        search: Search,
        passphrases: Mutex<Vec<String>>,
        named: Mutex<Vec<Vec<(SlotId, String)>>>,
    }

    struct Scripted(Arc<Script>);

    impl vault_source::VaultSource for Scripted {
        fn current(&self) -> &Arc<VaultStore> {
            &self.0.store
        }

        fn all(&self) -> Vec<Arc<VaultStore>> {
            vec![Arc::clone(&self.0.store)]
        }

        fn find_unlisted_vaults(
            &self,
            passphrase: &str,
            before_try: &mut dyn FnMut() -> Result<(), u64>,
            after_try: &mut dyn FnMut(Outcome),
        ) -> Result<FoundVaults, FindError> {
            self.0
                .passphrases
                .lock()
                .unwrap()
                .push(passphrase.to_owned());
            match &self.0.search {
                Search::Finds(found, not_opened, empty, outcome) => {
                    before_try().map_err(|left| FindError::Wait {
                        left,
                        found: FoundVaults::default(),
                    })?;
                    after_try(*outcome);
                    Ok(FoundVaults {
                        found: found.clone(),
                        not_opened: *not_opened,
                        empty: *empty,
                    })
                }
                Search::Fails => Err(FindError::Vault(VaultError::Storage)),
            }
        }

        fn register_found(&self, named: &[(SlotId, String)]) -> Result<(), VaultError> {
            self.0.named.lock().unwrap().push(named.to_vec());
            Ok(())
        }
    }

    fn ok<T>(result: CommandResult<T>) -> T {
        result.unwrap_or_else(|error| panic!("refused: {}", error.code))
    }

    fn refused<T>(result: CommandResult<T>) -> PublicError {
        match result {
            Ok(_) => panic!("not refused"),
            Err(error) => error,
        }
    }

    /// A mock app whose vaults are the script's, and a device counter with `wrong` wrong tries.
    fn scripted_app(
        temp: &tempfile::TempDir,
        search: Search,
        wrong: u32,
    ) -> (
        tauri::App<tauri::test::MockRuntime>,
        Arc<Script>,
        Arc<AttemptThrottle>,
    ) {
        let script = Arc::new(Script {
            store: Arc::new(VaultStore::new(temp.path().join("FAKE-vault"))),
            search,
            passphrases: Mutex::new(Vec::new()),
            named: Mutex::new(Vec::new()),
        });
        let throttle = Arc::new(AttemptThrottle::new(None));
        for _ in 0..wrong {
            throttle.failed(Attempt::Unlock, now_ms());
        }
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::new(Scripted(Arc::clone(&script))))
            .manage(Arc::clone(&throttle))
            .build(production_context())
            .unwrap();
        (app, script, throttle)
    }

    fn search(app: &tauri::App<tauri::test::MockRuntime>) -> CommandResult<FoundVaultsReply> {
        tauri::async_runtime::block_on(vault_find_other_vaults(
            app.state(),
            app.state(),
            FindVaultsRequest {
                passphrase: "FAKE-search-passphrase".to_owned(),
            },
        ))
    }

    fn name(
        app: &tauri::App<tauri::test::MockRuntime>,
        vaults: &[(&str, &str)],
    ) -> CommandResult<()> {
        tauri::async_runtime::block_on(vault_name_found_vaults(
            app.state(),
            NameFoundRequest {
                vaults: vaults
                    .iter()
                    .map(|(id, name)| NamedFoundVault {
                        id: (*id).to_owned(),
                        name: (*name).to_owned(),
                    })
                    .collect(),
            },
        ))
    }

    #[test]
    fn a_search_answers_the_ids_and_counts_it_found_and_a_vault_it_opens_keeps_the_guesses() {
        let temp = tempfile::tempdir().unwrap();
        let farm = SlotId::parse(FARM).unwrap();
        // One wrong try short of a wait; the search's own try opens a vault.
        let found = Search::Finds(vec![SlotId::Main, farm], 2, 1, Outcome::Right);
        let (app, script, throttle) = scripted_app(&temp, found, throttle::FREE_TRIES - 1);
        let reply = ok(search(&app));
        assert_eq!(reply.found, ["main", FARM]);
        assert_eq!((reply.not_opened, reply.empty), (2, 1));
        assert_eq!(
            *script.passphrases.lock().unwrap(),
            ["FAKE-search-passphrase"]
        );
        // Opening one of several vaults says nothing of the guesses at the others: the count is
        // as it was, so the next wrong try earns the wait (a cleared count would not).
        assert_eq!(throttle.wait(Attempt::Unlock, now_ms()), None);
        throttle.failed(Attempt::Unlock, now_ms());
        assert!(throttle.wait(Attempt::Unlock, now_ms()).is_some());
    }

    #[test]
    fn a_search_that_opens_nothing_stays_counted_as_a_wrong_try() {
        let temp = tempfile::tempdir().unwrap();
        let nothing = Search::Finds(vec![], 1, 0, Outcome::Wrong);
        let (app, _script, throttle) = scripted_app(&temp, nothing, throttle::FREE_TRIES - 1);
        let reply = ok(search(&app));
        assert!(reply.found.is_empty());
        assert_eq!((reply.not_opened, reply.empty), (1, 0));
        // The search's try was the last free one: the next must wait.
        assert!(throttle.wait(Attempt::Unlock, now_ms()).is_some());
    }

    #[test]
    fn a_search_the_counter_holds_off_is_a_wait_and_a_failed_one_is_the_vault_s_error() {
        let temp = tempfile::tempdir().unwrap();
        let held = Search::Finds(vec![SlotId::Main], 0, 0, Outcome::Right);
        let (app, script, throttle) = scripted_app(&temp, held, throttle::FREE_TRIES);
        let left = throttle.wait(Attempt::Unlock, now_ms()).unwrap();
        let error = refused(search(&app));
        assert_eq!(error.code, "too_many_attempts");
        let retry = error.retry_after_ms.unwrap();
        assert!(retry > 0 && retry <= left, "{retry} of {left}");
        assert_eq!(script.passphrases.lock().unwrap().len(), 1);

        let temp = tempfile::tempdir().unwrap();
        let (app, _script, _throttle) = scripted_app(&temp, Search::Fails, 0);
        let error = refused(search(&app));
        assert_eq!(error.code, PublicError::from(VaultError::Storage).code);
        assert_eq!(error.retry_after_ms, None);
    }

    #[test]
    fn naming_found_vaults_forwards_each_id_with_its_name_in_order() {
        let temp = tempfile::tempdir().unwrap();
        let (app, script, _throttle) = scripted_app(&temp, Search::Fails, 0);
        ok(name(&app, &[(FARM, "FAKE Farm"), ("main", "FAKE Home")]));
        assert_eq!(
            *script.named.lock().unwrap(),
            [vec![
                (SlotId::parse(FARM).unwrap(), "FAKE Farm".to_owned()),
                (SlotId::Main, "FAKE Home".to_owned()),
            ]]
        );
    }

    #[test]
    fn naming_refuses_a_misspelt_id_or_more_than_64_vaults_before_forwarding_any() {
        let temp = tempfile::tempdir().unwrap();
        let (app, script, _throttle) = scripted_app(&temp, Search::Fails, 0);
        let invalid = PublicError::from(VaultError::Invalid).code;
        // Each slot has one spelling: no capitals, no braces, nothing that is not a slot.
        for misspelt in [
            "MAIN".to_owned(),
            FARM.to_uppercase(),
            FARM.replace('-', ""),
            format!("{{{FARM}}}"),
            "FAKE".to_owned(),
        ] {
            let error = name(
                &app,
                &[("main", "FAKE Home"), (misspelt.as_str(), "FAKE Farm")],
            );
            assert_eq!(refused(error).code, invalid, "{misspelt}");
        }
        let many: Vec<(&str, &str)> = vec![("main", "FAKE Home"); 65];
        assert_eq!(refused(name(&app, &many)).code, invalid);
        assert!(script.named.lock().unwrap().is_empty());
        // 64 is the most at once, and goes through.
        ok(name(&app, &many[..64]));
        assert_eq!(script.named.lock().unwrap()[0].len(), 64);
    }
}

/// The AI model settings' commands, on the app's own catalogue with no model file on disk: what
/// the settings list, the limits they show beside each row, the status, and a choice of model
/// that cannot be made.
#[cfg(test)]
mod model_command_tests {
    use super::*;
    use local_model::Hardware as _;

    /// The model commands need an unlocked vault: a FAKE one, made (and so unlocked) for the test.
    fn unlocked_vault(temp: &tempfile::TempDir) -> StoreHandle {
        let store = Arc::new(VaultStore::new(temp.path().join("FAKE-vault")));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Zorvana", 1)
            .unwrap();
        StoreHandle::single(store)
    }

    fn app(temp: &tempfile::TempDir) -> tauri::App<tauri::test::MockRuntime> {
        tauri::test::mock_builder()
            .manage(unlocked_vault(temp))
            .manage(Arc::new(local_model::Store::new(
                temp.path().join("models"),
                local_model::CATALOG,
            )))
            .build(production_context())
            .unwrap()
    }

    fn chosen(app: &tauri::App<tauri::test::MockRuntime>, index: usize) -> &'static str {
        match tauri::async_runtime::block_on(ai_model_use(
            app.state(),
            app.state(),
            ModelIndexRequest { index },
        )) {
            Ok(_) => panic!("model {index} was chosen"),
            Err(failure) => failure.code,
        }
    }

    /// Two FAKE models whose files are there: a model counts as installed when its file has the
    /// catalogue's size.
    fn two_models_on_disk(temp: &tempfile::TempDir) -> tauri::App<tauri::test::MockRuntime> {
        let model = |name: &'static str, file_name: &'static str, size_bytes, digit: &str| {
            local_model::Accepted {
                name,
                file_name,
                size_bytes,
                sha256: Box::leak(digit.repeat(64).into_boxed_str()),
                licence: "none",
                notices: &[],
                source_url: "https://example.invalid/fake",
                chat_format: crate::model_helper::ChatFormat::Builtin,
                capacity: local_model::Capacity::HELPER,
                listed: true,
            }
        };
        let catalog: &'static [local_model::Accepted] = Box::leak(Box::new([
            model("FAKE model a", "a.gguf", 8, "a"),
            model("FAKE model b", "b.gguf", 16, "b"),
        ]));
        let dir = temp.path().join("models");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.gguf"), [0u8; 8]).unwrap();
        std::fs::write(dir.join("b.gguf"), [0u8; 16]).unwrap();
        tauri::test::mock_builder()
            .manage(unlocked_vault(temp))
            .manage(Arc::new(local_model::Store::new(dir, catalog)))
            .build(production_context())
            .unwrap()
    }

    #[test]
    fn a_chosen_model_is_used_until_it_is_removed_and_then_the_other_one_is() {
        let temp = tempfile::tempdir().unwrap();
        let app = two_models_on_disk(&temp);
        let supported = local_model::unsupported(&local_model::Here.machine()).is_none();
        let in_use = || {
            ai_models(app.state())
                .iter()
                .filter(|row| row.in_use)
                .map(|row| row.index)
                .collect::<Vec<_>>()
        };
        let installed = |status: &local_model::ModelStatus| match status {
            local_model::ModelStatus::Installed { model, .. } => Some(model.name.clone()),
            _ => None,
        };
        // The first installed one is in use until another is chosen.
        assert_eq!(in_use(), vec![0]);
        let status = tauri::async_runtime::block_on(ai_model_use(
            app.state(),
            app.state(),
            ModelIndexRequest { index: 1 },
        ))
        .ok()
        .unwrap();
        assert_eq!(in_use(), vec![1]);
        if supported {
            assert_eq!(installed(&status).as_deref(), Some("FAKE model b"));
            assert_eq!(
                installed(&ai_model_status(app.state())).as_deref(),
                Some("FAKE model b")
            );
        }
        // Removing with no index removes the one in use; the other one takes its place.
        let status =
            tauri::async_runtime::block_on(ai_model_remove(app.state(), app.state(), None))
                .ok()
                .unwrap();
        assert!(!temp.path().join("models").join("b.gguf").exists());
        assert!(temp.path().join("models").join("a.gguf").exists());
        assert_eq!(in_use(), vec![0]);
        if supported {
            assert_eq!(installed(&status).as_deref(), Some("FAKE model a"));
        }
        let status = tauri::async_runtime::block_on(ai_model_remove(
            app.state(),
            app.state(),
            Some(ModelIndexRequest { index: 0 }),
        ))
        .ok()
        .unwrap();
        assert!(!temp.path().join("models").join("a.gguf").exists());
        assert!(in_use().is_empty());
        if supported {
            assert_eq!(status, local_model::ModelStatus::NotInstalled);
        }
        assert_eq!(chosen(&app, 1), "notInstalled");
    }

    #[test]
    fn with_no_model_on_disk_every_listed_model_is_a_row_to_download_with_its_limits() {
        let temp = tempfile::tempdir().unwrap();
        let app = app(&temp);
        let listed = ai_model_catalog();
        assert!(!listed.is_empty() && listed.iter().all(|model| model.listed));
        let rows = ai_models(app.state());
        assert_eq!(rows.len(), listed.len());
        for row in &rows {
            assert!(matches!(row.state, local_model::RowState::NotDownloaded));
            assert!(!row.in_use && !row.added_by_you);
            assert_eq!(
                local_model::CATALOG[row.index].file_name,
                row.model.file_name
            );
        }
        // One limits entry per row, in the same order, none confirmed without a card.
        let limits = ai_model_limits(app.state());
        assert_eq!(
            limits.iter().map(|l| l.index).collect::<Vec<_>>(),
            rows.iter().map(|r| r.index).collect::<Vec<_>>()
        );
        assert!(limits.iter().all(|l| !l.confirmed));
    }

    #[test]
    fn with_no_model_on_disk_the_status_says_so_and_no_model_can_be_chosen() {
        let temp = tempfile::tempdir().unwrap();
        let app = app(&temp);
        let status = ai_model_status(app.state());
        match local_model::unsupported(&local_model::Here.machine()) {
            Some(reason) => assert_eq!(status, local_model::ModelStatus::Unsupported { reason }),
            None => assert_eq!(status, local_model::ModelStatus::NotInstalled),
        }
        assert_eq!(chosen(&app, 0), "notInstalled");
        assert_eq!(chosen(&app, local_model::CATALOG.len()), "notListed");
        // Still nothing in use.
        assert!(ai_models(app.state()).iter().all(|row| !row.in_use));
    }
}

/// A hidden document answers no per-document command (#763), here through a command that read it
/// before the shared read refused hidden documents: where a quote sits on a page.
#[cfg(test)]
mod hidden_document_command_tests {
    use super::*;

    #[test]
    fn page_boxes_on_a_hidden_document_are_not_found() {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(VaultStore::new(temp.path().join("FAKE-vault")));
        store
            .create("river-azimuth-cobalt-sparrow-934", "FAKE Zorvana", 1)
            .unwrap();
        let profile = store.snapshot().unwrap().profiles[0].id;
        let pdf = store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: "FAKE letter.pdf".to_owned(),
                    reader: Box::new(std::io::Cursor::new(b"%PDF-1.7 FAKE letter".to_vec())),
                }],
                2,
            )
            .unwrap()
            .imported[0];
        store.hide_record(pdf, 3).unwrap();
        let app = tauri::test::mock_builder()
            .manage(StoreHandle::single(Arc::clone(&store)))
            .build(production_context())
            .unwrap();
        let ask = || {
            tauri::async_runtime::block_on(vault_page_boxes(
                app.state(),
                PageBoxesRequest {
                    record_id: pdf,
                    page: 0,
                    start: 0,
                    end: 5,
                    quoted: "FAKE".to_owned(),
                    password: None,
                },
            ))
            .err()
            .map(|error| error.code)
        };
        // Another test's hide or page view may stop this request first ("cancelled"): that is no
        // answer either, so ask again until the document itself is the reason.
        let answer = || {
            let mut answer = ask();
            for _ in 0..20 {
                if answer != Some("cancelled") {
                    break;
                }
                answer = ask();
            }
            answer
        };
        assert_eq!(answer(), Some("not_found"));
        // The control: unhidden, the same document is looked up and read again. (The helper this
        // test binary starts gives no boxes, but the answer is no longer "not found".)
        store.unhide_record(pdf).unwrap();
        let unhidden = answer();
        assert_ne!(unhidden, Some("not_found"));
        assert_ne!(unhidden, Some("cancelled"));
    }
}
