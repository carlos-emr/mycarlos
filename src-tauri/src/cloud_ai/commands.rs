//! The Tauri commands for the patient's own cloud AI key and the per-document send (#72, THREAT_MODEL
//! AI-11 and NET-05). Compiled only with the `cloud-ai` Cargo feature, which no build may have on
//! until the live contract check (see `mod.rs`). Thin on purpose: every decision is in `send`,
//! `keytest`, `exchanges` and the vault, each tested with fakes; the commands only carry the page's
//! requests in, check the unlocked session, and put the native dialog and the real transport in.
//!
//! What the page never gets: the key (only its masked entry), a provider address, a model outside
//! the allow-list, or any say in what the confirmation dialog shows (it is worked out here from
//! the vault and the re-checked text).

use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use uuid::Uuid;
use zeroize::Zeroize;

use super::client::HttpsTransport;
use super::exchanges::{Exchanges, TakeError};
use super::keytest::{test_key, KeyTest};
use super::request::DEFAULT_MODEL;
use super::response::Failure;
use super::restore::Removed;
use super::send::{
    prepare, send, Confirmation, Confirmer, PrepareError, PrepareRequest, Prepared, SendError,
};
use crate::idle::AnswerOrigin;
use crate::ui_text::UiLocale;
use crate::ui_text_ids::MessageId;
use crate::vault::{CloudKeyError, CloudKeyInfo, VaultError, VaultStore};
use crate::vault_source::StoreHandle;
use crate::{confirmed_natively, now_ms, text_recheck, CommandResult, PublicError};

/// The one prepared send of this unlocked session. Memory only. The patient's consent is NOT here:
/// it is the unlocked vault's own, kept encrypted inside it (`VaultStore::cloud_ai_consent`), off by
/// default, remembered across locks and unlocks, and never shared with another vault. Every send
/// still asks for its own native confirmation.
#[derive(Default)]
pub(crate) struct CloudSession {
    exchanges: Exchanges<Prepared, AnswerOrigin>,
}

impl CloudSession {
    /// A lock, an idle lock or a reset: what was prepared is dropped (and zeroed) and every running
    /// send or key test is asked to stop. The vault's consent stays as it was, and the next unlock
    /// begins with nothing prepared. Called from every path that locks the vault.
    pub(crate) fn lock(&self) {
        self.exchanges.clear();
    }
}

/// The unlocked session, when this vault's cloud AI is on; otherwise the refusal ("locked" or
/// "off").
fn require_enabled(store: &VaultStore) -> Result<AnswerOrigin, PublicError> {
    let origin = origin_of(store)?;
    match store.cloud_ai_consent() {
        Ok(true) => Ok(origin),
        Ok(false) => Err(refuse("off")),
        Err(error) => Err(error.into()),
    }
}

/// The answer is handed back only to the unlocked session the send began in: if the vault locked
/// (or was reset and unlocked again) meanwhile, the restored text, with its real names, is dropped.
fn same_session<O: PartialEq, T>(now: Option<O>, began: O, answer: T) -> Result<T, PublicError> {
    if now == Some(began) {
        Ok(answer)
    } else {
        Err(refuse("locked"))
    }
}

/// A refusal the page shows in words (every one uses the one generic message; the `code` says
/// which).
fn refuse(code: &'static str) -> PublicError {
    PublicError {
        code,
        message_key: "cloudAi.sendFailed",
        record_id: None,
        note_key: None,
        retry_after_ms: None,
        memory: None,
    }
}

fn key_error(error: CloudKeyError) -> PublicError {
    match error {
        CloudKeyError::Vault(error) => error.into(),
        other => refuse(other.kind()),
    }
}

fn origin_of(store: &VaultStore) -> Result<AnswerOrigin, PublicError> {
    store.answer_origin().ok_or_else(|| refuse("locked"))
}

async fn blocking<T, F>(store: &Arc<VaultStore>, work: F) -> Result<T, PublicError>
where
    T: Send + 'static,
    F: FnOnce(&VaultStore) -> Result<T, PublicError> + Send + 'static,
{
    store.idle().touch(Instant::now());
    let store = Arc::clone(store);
    tauri::async_runtime::spawn_blocking(move || work(&store))
        .await
        .map_err(|_| PublicError::from(VaultError::Storage))?
}

#[tauri::command]
pub(crate) async fn cloud_ai_enabled(store: State<'_, StoreHandle>) -> CommandResult<bool> {
    let store = store.pin();
    // Locked: off. The answer is this vault's own, whichever vault is open.
    Ok(store.cloud_ai_consent().unwrap_or(false))
}

/// Turns cloud AI on for this vault (the patient has read the notice and ticked "I understand":
/// the page's step) or off. It is remembered, encrypted in the vault, until it is turned off.
/// Turning it off ends what it allowed: a prepared text goes and a running send stops.
#[tauri::command]
pub(crate) async fn cloud_ai_set_enabled(
    store: State<'_, StoreHandle>,
    session: State<'_, Arc<CloudSession>>,
    on: bool,
) -> CommandResult<()> {
    let store = store.pin();
    // The consent comes first and a key after it (the screen adds one only while it is on); a send
    // still needs a key, and removing the last key turns this off again.
    origin_of(&store)?;
    blocking(store.arc(), move |store| {
        store
            .set_cloud_ai_consent(on, now_ms())
            .map_err(PublicError::from)
    })
    .await?;
    if !on {
        session.exchanges.clear();
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn cloud_key_list(
    store: State<'_, StoreHandle>,
) -> CommandResult<Vec<CloudKeyInfo>> {
    let store = store.pin();
    blocking(store.arc(), |store| {
        store.cloud_keys().map_err(PublicError::from)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CloudKeyAddRequest {
    provider: String,
    label: String,
    key: String,
}

#[tauri::command]
pub(crate) async fn cloud_key_add(
    store: State<'_, StoreHandle>,
    request: CloudKeyAddRequest,
) -> CommandResult<CloudKeyInfo> {
    let store = store.pin();
    let CloudKeyAddRequest {
        provider,
        label,
        mut key,
    } = request;
    // A key is added only after the patient turned cloud AI on in this session. (Removing one is
    // always allowed: a patient must be able to delete a key.) The typed key is zeroed on a
    // refusal too.
    if let Err(refused) = require_enabled(&store) {
        key.zeroize();
        return Err(refused);
    }
    blocking(store.arc(), move |store| {
        let result = store.cloud_key_add(&provider, &label, &key, now_ms());
        key.zeroize();
        result.map_err(key_error)
    })
    .await
}

#[tauri::command]
pub(crate) async fn cloud_key_remove(
    store: State<'_, StoreHandle>,
    session: State<'_, Arc<CloudSession>>,
    id: Uuid,
) -> CommandResult<()> {
    let store = store.pin();
    origin_of(&store)?;
    let left = blocking(store.arc(), move |store| {
        store.cloud_key_remove(id, now_ms())?;
        Ok(store.cloud_keys()?.len())
    })
    .await?;
    // Removing the last key turns cloud AI off (the vault did it in the same write); what it
    // allowed ends too.
    if left == 0 {
        session.exchanges.clear();
    }
    Ok(())
}

/// The key test: one `GET /v1/models` with this key, only when the patient asks. No document.
#[tauri::command]
pub(crate) async fn cloud_key_test(
    store: State<'_, StoreHandle>,
    session: State<'_, Arc<CloudSession>>,
    id: Uuid,
    test_id: Option<Uuid>,
) -> CommandResult<KeyTest> {
    let store = store.pin();
    require_enabled(&store)?;
    let session = Arc::clone(session.inner());
    blocking(store.arc(), move |store| {
        // Under the id the page chose (if any), so that `cloud_send_cancel` can stop this one.
        let running = test_id.unwrap_or_else(Uuid::new_v4);
        let cancel = session
            .exchanges
            .start_running_as(running)
            .ok_or_else(|| refuse("busy"))?;
        let outcome = test_key(store, &HttpsTransport, id, &cancel);
        session.exchanges.finish(running);
        outcome.map_err(PublicError::from)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RemovedPart {
    replacement: String,
    original: String,
    #[serde(default)]
    manual: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PrepareSendRequest {
    key_id: Uuid,
    record_id: Uuid,
    /// The app's language, mapped natively to the name the answer is asked for in.
    language: UiLocale,
    /// A model id from the allow-list; the default when absent.
    model: Option<String>,
    text: String,
    /// The document's own text, for the paste-back's ambiguous-marker rule (capped natively).
    source: String,
    labels: Vec<String>,
    removed: Vec<RemovedPart>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CloudSendPrepared {
    exchange_id: Uuid,
    characters: usize,
    estimated_tokens: u64,
    estimated_cost_usd: Option<f64>,
    model_label: &'static str,
}

/// How a prepare ended: ready to send, or refused with the ranges that still hold something the
/// re-check will not let leave (nothing was prepared).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PrepareOutcome {
    prepared: Option<CloudSendPrepared>,
    hits: Vec<text_recheck::Hit>,
}

#[tauri::command]
pub(crate) async fn cloud_send_prepare(
    store: State<'_, StoreHandle>,
    session: State<'_, Arc<CloudSession>>,
    request: PrepareSendRequest,
) -> CommandResult<PrepareOutcome> {
    let store = store.pin();
    let origin = require_enabled(&store)?;
    let session = Arc::clone(session.inner());
    blocking(store.arc(), move |store| {
        let removed = request
            .removed
            .iter()
            .map(|part| Removed {
                replacement: part.replacement.clone(),
                original: part.original.clone(),
                manual: part.manual,
            })
            .collect();
        let prepared = prepare(
            store,
            PrepareRequest {
                record_id: request.record_id,
                key_id: request.key_id,
                model_id: request.model.as_deref().unwrap_or(DEFAULT_MODEL),
                language: request.language,
                text: &request.text,
                source: &request.source,
                labels: request.labels.clone(),
                removed,
            },
        );
        match prepared {
            Ok(prepared) => {
                let estimate = prepared.estimate();
                let shown = CloudSendPrepared {
                    exchange_id: Uuid::nil(),
                    characters: estimate.characters,
                    estimated_tokens: estimate.tokens,
                    estimated_cost_usd: Some(estimate.cost_usd),
                    model_label: prepared.model_label(),
                };
                let exchange_id = session.exchanges.put(origin, prepared, Instant::now());
                // A lock that landed while this was being prepared: the old session's text and
                // restore map are dropped now, not left waiting for a send that cannot come.
                if store.answer_origin() != Some(origin) {
                    session.exchanges.cancel(exchange_id);
                    return Err(refuse("locked"));
                }
                Ok(PrepareOutcome {
                    prepared: Some(CloudSendPrepared {
                        exchange_id,
                        ..shown
                    }),
                    hits: Vec::new(),
                })
            }
            Err(PrepareError::Recheck(hits)) => Ok(PrepareOutcome {
                prepared: None,
                hits,
            }),
            Err(PrepareError::UnknownModel) => Err(refuse("unknownModel")),
            Err(PrepareError::BadText) => Err(refuse("badText")),
            Err(PrepareError::BadRemoved(_)) => Err(refuse("badRemoved")),
            Err(PrepareError::Vault(error)) => Err(error.into()),
        }
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerSentence {
    text: String,
    quote: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CloudSendAnswer {
    sentences: Vec<AnswerSentence>,
    /// Placeholder-shaped text that was not put back, as written, for the screen to mark.
    flagged: Vec<String>,
    request_id: Option<String>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

/// The native confirmation: provider, key, model, document, size and cost, worked out here. Only
/// the button that goes ahead counts.
struct NativeConfirmer {
    app: AppHandle,
    locale: UiLocale,
}

impl Confirmer for NativeConfirmer {
    fn confirm(&self, what: &Confirmation) -> bool {
        let words =
            || -> Result<(String, String, String, String, String), crate::ui_text::UiTextError> {
                let locale = self.locale;
                let cost = format!("US${:.2}", what.cost_usd.max(0.01));
                let body = locale.render(
                    MessageId::NativeCloudSendBody,
                    &[
                        ("provider", what.provider),
                        ("host", what.host),
                        ("model", what.model_label),
                        ("key", &what.key_label),
                        ("document", &what.document_title),
                        ("characters", &what.characters.to_string()),
                        ("tokens", &what.tokens.to_string()),
                        ("cost", &cost),
                    ],
                )?;
                Ok((
                    locale.render(
                        MessageId::NativeCloudSendTitle,
                        &[("provider", what.provider)],
                    )?,
                    body,
                    locale.text(MessageId::NativeCloudSendKeep)?,
                    locale.text(MessageId::NativeCloudSendGo)?,
                    locale.text(MessageId::NativeCancel)?,
                ))
            };
        match words() {
            Ok((title, body, keep, go, cancel)) => {
                confirmed_natively(&self.app, &title, body, &keep, &go, &cancel)
            }
            // A dialog that cannot be worded is no consent.
            Err(_) => false,
        }
    }
}

fn send_error(error: SendError) -> PublicError {
    match error {
        SendError::Declined => {
            // Cancel or Escape in the native dialog: nothing left the device, and it says so.
            let mut refusal = refuse("declined");
            refusal.message_key = "cloudAi.notSent";
            refusal
        }
        SendError::History(error) | SendError::Vault(error) => error.into(),
        SendError::Request(_) => refuse("badRequest"),
        SendError::Failed(failure, _request_id) => {
            let mut refusal = refuse(failure.name());
            if failure.text_may_have_reached_the_provider() {
                // The generic "could not be sent" would be untrue: say the provider may have it.
                refusal.message_key = "cloudAi.sendMayHaveArrived";
            }
            if let Failure::RateLimited {
                retry_after_secs: Some(seconds),
            } = failure
            {
                refusal.retry_after_ms = Some(seconds.saturating_mul(1000));
            }
            refusal
        }
    }
}

/// Sends the prepared text: native confirmation, the history entry before the send, the request,
/// the checks and the restore. A new prepare, a cancel, a lock or an expiry ends the prepared text
/// before this.
#[tauri::command]
pub(crate) async fn cloud_send(
    app: AppHandle,
    store: State<'_, StoreHandle>,
    session: State<'_, Arc<CloudSession>>,
    exchange_id: Uuid,
    locale: Option<UiLocale>,
) -> CommandResult<CloudSendAnswer> {
    let store = store.pin();
    let origin = require_enabled(&store)?;
    let session = Arc::clone(session.inner());
    let locale = locale.unwrap_or_default();
    blocking(store.arc(), move |store| {
        let (prepared, cancel) = session
            .exchanges
            .take(exchange_id, origin, Instant::now())
            .map_err(|error| match error {
                TakeError::Expired => refuse("expired"),
                TakeError::Unknown => refuse("unknown"),
            })?;
        let outcome = send(
            store,
            &HttpsTransport,
            &NativeConfirmer { app, locale },
            prepared,
            &cancel,
            now_ms,
        );
        session.exchanges.finish(exchange_id);
        let sent = outcome.map_err(send_error)?;
        // A lock while the request was out: the answer is dropped here, not handed to the page.
        let sent = same_session(store.answer_origin(), origin, sent)?;
        Ok(CloudSendAnswer {
            sentences: sent
                .sentences
                .iter()
                .map(|sentence| AnswerSentence {
                    text: sentence.text.clone(),
                    quote: sentence.quote.clone(),
                })
                .collect(),
            flagged: sent.flagged.clone(),
            request_id: sent.request_id.clone(),
            input_tokens: sent.input_tokens,
            output_tokens: sent.output_tokens,
        })
    })
    .await
}

/// Drops a prepared send, or asks a running one to stop.
#[tauri::command]
pub(crate) async fn cloud_send_cancel(
    session: State<'_, Arc<CloudSession>>,
    exchange_id: Uuid,
) -> CommandResult<()> {
    session.exchanges.cancel(exchange_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_after_the_text_went_out_says_the_provider_may_have_it() {
        // Every outcome that follows a request reaching the provider, a refused key included.
        for failure in [
            Failure::Truncated,
            Failure::Declined,
            Failure::Unusable,
            Failure::InvalidRequest,
            Failure::KeyRejected,
            Failure::Billing,
            Failure::Forbidden,
            Failure::ModelUnavailable,
            Failure::TooLarge,
            Failure::RateLimited {
                retry_after_secs: Some(3),
            },
            Failure::Busy,
            Failure::Unexpected,
            Failure::Unreachable {
                maybe_arrived: true,
            },
            Failure::Cancelled {
                maybe_arrived: true,
            },
        ] {
            let name = failure.name();
            let refusal = send_error(SendError::Failed(failure, None));
            assert_eq!(refusal.code, name);
            assert_eq!(refusal.message_key, "cloudAi.sendMayHaveArrived", "{name}");
        }
    }

    #[test]
    fn a_refusal_by_the_model_and_the_dialogs_cancel_are_different_codes_with_different_words() {
        // The model refused after the text went out: its own code, and "may have received".
        let refused = send_error(SendError::Failed(Failure::Declined, None));
        assert_eq!(refused.code, "modelDeclined");
        assert_eq!(refused.message_key, "cloudAi.sendMayHaveArrived");
        // The patient's Cancel in the dialog sent nothing, and says "nothing was sent".
        let cancelled = send_error(SendError::Declined);
        assert_eq!(cancelled.code, "declined");
        assert_eq!(cancelled.message_key, "cloudAi.notSent");
        assert_ne!(refused.code, cancelled.code);
    }

    #[test]
    fn a_failure_before_anything_was_sent_keeps_the_plain_message() {
        for failure in [
            Failure::Cancelled {
                maybe_arrived: false,
            },
            Failure::Unreachable {
                maybe_arrived: false,
            },
        ] {
            let name = failure.name();
            let refusal = send_error(SendError::Failed(failure, None));
            assert_eq!(refusal.message_key, "cloudAi.sendFailed", "{name}");
        }
    }

    #[test]
    fn a_lock_stops_what_runs_and_clears_what_is_prepared() {
        // The session's own parts, with plain values: the rules are in `Exchanges` and here.
        let session = CloudSession::default();
        let flag = session.exchanges.start_running_as(Uuid::nil()).unwrap();
        session.lock();
        assert!(flag.load(std::sync::atomic::Ordering::Acquire));
    }

    fn unlocked_vault() -> (tempfile::TempDir, VaultStore) {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create("harbor-lantern-violet-meadow-582", "Jamie", 1)
            .unwrap();
        (temp, store)
    }

    #[test]
    fn a_send_needs_this_vaults_consent_and_a_lock_does_not_take_it_away() {
        let (_temp, store) = unlocked_vault();
        // Off by default: refused as "off" before anything else is looked at.
        assert_eq!(require_enabled(&store).unwrap_err().code, "off");
        store.set_cloud_ai_consent(true, 2).unwrap();
        assert!(require_enabled(&store).is_ok());
        // The session's lock (what every lock path calls) leaves the remembered consent alone.
        CloudSession::default().lock();
        assert!(require_enabled(&store).is_ok());
        store.set_cloud_ai_consent(false, 3).unwrap();
        assert_eq!(require_enabled(&store).unwrap_err().code, "off");
    }

    #[test]
    fn a_locked_vault_is_refused_as_locked_not_as_off() {
        let (_temp, store) = unlocked_vault();
        store.set_cloud_ai_consent(true, 2).unwrap();
        store.lock();
        assert_eq!(require_enabled(&store).unwrap_err().code, "locked");
    }

    #[test]
    fn the_answer_goes_only_to_the_session_the_send_began_in() {
        assert_eq!(same_session(Some(3u8), 3, "answer").ok(), Some("answer"));
        // Locked (no session), or locked and unlocked again (another one): dropped.
        assert!(same_session(None::<u8>, 3, "answer").is_err());
        assert!(same_session(Some(4u8), 3, "answer").is_err());
    }
}
