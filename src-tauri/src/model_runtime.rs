//! The AI helper's model at work (#72): the app's one model runner, started on first use from
//! the model `local_model` verifies, kept while the vault is unlocked, stopped by a lock, by a
//! cancel, by a timeout, and before the model file is added or removed.
//!
//! Each start verifies the model again (`local_model`: size and hash, on the handle the helper
//! then reads) and attributes every answer to that verified model: the helper's hello must name
//! it exactly. The requests are checked here first, whatever the renderer sent: the pages and
//! their sizes, the term and its sentence, and the language.

use crate::local_runner::{
    self, check_budget, AnswerLimit, AnswerWatch, Budget, CheckStop, MemoryProbe, ModelInfo, Page,
    Progress, Runner, RunnerConfig, RunnerError, RunnerStatus, Sentence, SummaryRequest,
};
use crate::model_helper;
use crate::vault::{AiResultInput, AiTool};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// At most this many pages, each at most this many bytes, all at most this many: the reader's
/// own caps (`documentText.ts`, `pdf_view`).
pub(crate) const MAX_PAGES: usize = 50;
pub(crate) const MAX_PAGE_BYTES: usize = 256 * 1024;
pub(crate) const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// The longest term, and the longest sentence it is explained in, in characters.
pub(crate) const MAX_TERM_CHARS: usize = 200;
pub(crate) const MAX_CONTEXT_CHARS: usize = 2_000;
/// The longest wait for the helper's hello once started: loading 2 to 4 GB.
pub(crate) const START_TIMEOUT: Duration = Duration::from_secs(120);
/// How long one answer may take (#72), scaled to its prompt: the prompt read at about 6.7
/// tokens a second and an answer of up to 600 tokens for a summary (an explanation's 220-token
/// cap) at about 1.7 a second, after 30 s. Never under 5 minutes, never over 20. Measured on a
/// 4-core test computer with other builds running (5 Nov 2026), Qwen3.5 4B read 8.5 to 12
/// prompt tokens a second and wrote 2.1 to 3.0; the prompt estimate also runs long, so the
/// limit was about twice the time taken.
pub(crate) const ANSWER_LIMIT: AnswerLimit = AnswerLimit {
    fixed: Duration::from_secs(30),
    per_prompt_token: Duration::from_millis(150),
    per_answer_token: Duration::from_millis(600),
    floor: Duration::from_secs(5 * 60),
    ceiling: Duration::from_secs(20 * 60),
};
/// Above the model's own size: its cache at the context used, and the runtime's memory. The
/// helper's measured peak above the file was 508 to 626 MiB for Qwen3.5 4B, the larger listed
/// model, at the full 8,192 context and prompts of up to 7,155 tokens (11 Nov 2026); 1 GiB keeps
/// about 400 MiB over the highest.
const WORKING_BYTES: u64 = 1024 * 1024 * 1024;
/// The helper's memory limit above the model's size.
const LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The model as `local_model` hands it over at each start: checked, and open.
pub(crate) struct Verified {
    /// Linux: a sealed memfd holding the bytes that were hashed. Windows: the file, held with
    /// writers denied.
    pub(crate) file: std::fs::File,
    /// Where it was opened. Read on Windows only, and only to compare the file's name: the
    /// helper is told where the open file really is (#681).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) path: PathBuf,
    pub(crate) info: ModelInfo,
    pub(crate) size_bytes: u64,
    /// How the helper puts the conversation to this model (from the model's list entry).
    pub(crate) chat_format: model_helper::ChatFormat,
    /// The card the helper made for this model in an earlier session, when there is one: only
    /// ever raises what a start asks for and the helper's memory limit.
    pub(crate) card: Option<crate::model_limits::ModelCard>,
}

/// Why no model can be had now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// All but NotInstalled come from the install step's source (local_model), which lands separately.
#[allow(dead_code)]
pub(crate) enum Unavailable {
    NotInstalled,
    /// There, but not the file the list names (size or hash).
    Damaged,
    /// This computer cannot run it.
    Unsupported,
    /// Being added or removed.
    Busy,
    /// Not enough free memory to verify it now (Linux: the sealed copy needs room too).
    Memory,
    /// Its folder could not be read or prepared.
    Storage,
}

/// Where the verified model comes from: `local_model` in the app, a fake in tests.
pub(crate) trait ModelSource: Send + Sync {
    /// The installed model's size from the list, before anything is read, for the memory
    /// check; `None` when there is none.
    fn installed_size(&self) -> Option<u64>;
    /// The card the helper made for the installed model in an earlier session, when there is one
    /// (it can only raise what a start asks for: `needed_for`).
    fn card(&self) -> Option<crate::model_limits::ModelCard> {
        None
    }
    /// The model, verified again now.
    fn verified(&self) -> Result<Verified, Unavailable>;
}

/// The app's source until the install step (`local_model`) can verify a model: there is none,
/// as `ai_model_status` says.
pub(crate) struct NoModel;

impl ModelSource for NoModel {
    fn installed_size(&self) -> Option<u64> {
        None
    }
    fn verified(&self) -> Result<Verified, Unavailable> {
        Err(Unavailable::NotInstalled)
    }
}

/// A summary request from the renderer.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SummarizeRequest {
    pub(crate) pages: Vec<Page>,
    pub(crate) lang: String,
    /// The document, and the text ticket its pages came with (`vault_document_text`). With
    /// both, the answer is kept natively for that document's save (D2); with neither, it is
    /// only returned.
    #[serde(default)]
    pub(crate) record_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub(crate) ticket: Option<uuid::Uuid>,
    /// The document's page count, as its text read found it (`vault_document_text`), when the
    /// renderer gives it: with a last page read after a gap, the result says whether that is the
    /// document's own last page (E4b). A kept answer's text ticket gives it instead.
    #[serde(default)]
    pub(crate) page_count: Option<u32>,
}

/// An explain request from the renderer.
#[cfg_attr(test, derive(Debug))]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ExplainRequest {
    pub(crate) term: String,
    pub(crate) context: String,
    pub(crate) lang: String,
    /// The document the term is in: with it, the answer is kept for that document's save.
    #[serde(default)]
    pub(crate) record_id: Option<uuid::Uuid>,
}
redact_debug!(ExplainRequest);

/// A summary sentence's place in the document, as the reader found its quote (`SourceSpan` in
/// src/ai/types.ts): the page's index and the span on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceSpan {
    pub(crate) page: u32,
    pub(crate) start: u32,
    pub(crate) end: u32,
}

/// Exact page identities read by a summary: the sent prefix through its head,
/// plus only the explicitly reported later tail. Missing or unread gap pages stay out.
pub(crate) fn summary_read_pages(
    sent: &[u32],
    last_head: u32,
    tail: Option<u32>,
) -> Option<Vec<u32>> {
    if sent.is_empty()
        || sent.len() > MAX_PAGES
        || sent.iter().any(|&page| page as usize >= MAX_PAGES)
        || !sent.windows(2).all(|pair| pair[0] < pair[1])
    {
        return None;
    }
    let head_at = sent.iter().position(|&page| page == last_head)?;
    let mut read = sent[..=head_at].to_vec();
    if let Some(tail) = tail {
        if !sent[head_at + 1..].contains(&tail) {
            return None;
        }
        read.push(tail);
    }
    Some(read)
}

/// An answer as the runtime gave it, kept natively for the document's save (#212). The save
/// names it by document, tool, language and term; page code adds only a summary's source
/// places, so the words, the model and the flags the vault keeps are the runtime's own.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum KeptAnswer {
    Summary {
        sentences: Vec<Sentence>,
        /// The last page read, by its number from 1 (0 when none was), as the reader says it.
        last_page: u32,
        /// Exact indexes the model read: its sent head prefix and optional tail, never the gap.
        read_pages: Vec<u32>,
        /// The summary covers only part of the document: pages were left out of the text,
        /// the model read fewer than were sent, or only the start of the last one.
        partial: bool,
        /// Some page had no text, or was cut or refused when the text was read.
        pages_missing: bool,
        model: ModelInfo,
        lang: String,
        /// When it was written, in ms since the epoch.
        created_at: u64,
    },
    Explain {
        /// The term as asked, trimmed.
        term: String,
        /// The sentence the term was found in, as the reader sent it.
        context: String,
        text: String,
        model: ModelInfo,
        lang: String,
        created_at: u64,
    },
}
redact_debug!(KeptAnswer);

impl KeptAnswer {
    /// What the vault is told about this answer, and its bytes as the reader keeps them
    /// (`SummaryResult` / `ExplainResult` in src/ai/types.ts, as src/ai/localModel.ts builds
    /// them), with `sources` for a summary's sentences. None when the sources do not fit the
    /// answer: a summary needs one per sentence (a place or none), each on a page the model
    /// read; an explanation takes none.
    #[cfg(test)]
    pub(crate) fn content(
        &self,
        sources: Option<&[Option<SourceSpan>]>,
    ) -> Option<(AiResultInput, String)> {
        self.checked_content(sources).ok().flatten()
    }

    pub(crate) fn checked_content(
        &self,
        sources: Option<&[Option<SourceSpan>]>,
    ) -> Result<Option<(AiResultInput, String)>, crate::summary_contract::Error> {
        match self {
            KeptAnswer::Summary {
                sentences,
                last_page,
                read_pages,
                partial,
                pages_missing,
                model,
                lang,
                created_at,
            } => {
                let Some(sources) = sources else {
                    return Ok(None);
                };
                if sources.len() != sentences.len()
                    || sources.iter().flatten().any(|span| {
                        !read_pages.contains(&span.page)
                            || !crate::summary_contract::source_valid(span)
                    })
                {
                    return Ok(None);
                }
                let content = crate::summary_contract::serialize_summary(
                    sentences,
                    model,
                    lang,
                    crate::summary_contract::Metadata {
                        created_at: *created_at,
                        partial: *partial,
                        last_page: *last_page,
                        pages_missing: *pages_missing,
                    },
                    sources,
                )?;
                Ok(Some((
                    AiResultInput {
                        tool: AiTool::Summary,
                        lang: lang.clone(),
                        term: None,
                        model_name: model.name.clone(),
                        model_sha256: model.sha256.clone(),
                    },
                    content,
                )))
            }
            KeptAnswer::Explain {
                term,
                context,
                text,
                model,
                lang,
                created_at,
            } => {
                if sources.is_some() {
                    return Ok(None);
                }
                let value = serde_json::json!({ "tool": "explain", "term": term, "context": context,
                    "text": text, "model": model, "lang": lang, "createdAt": created_at });
                let content = value.to_string();
                Ok(Some((
                    AiResultInput {
                        tool: AiTool::Explain,
                        lang: lang.clone(),
                        term: Some(term.clone()),
                        model_name: model.name.clone(),
                        model_sha256: model.sha256.clone(),
                    },
                    content,
                )))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SummaryResult {
    pub(crate) sentences: Vec<Sentence>,
    pub(crate) model: ModelInfo,
    pub(crate) last_page: u32,
    pub(crate) last_page_cut: bool,
    /// The document's last page, read after a gap (left out when there was none).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tail_page: Option<u32>,
    /// With a tail page and the document's page count: whether the tail is the document's own
    /// last page, or only the last page of the text read (its 50-page or 1 MiB cap, or a last
    /// page that was blank or refused), so the reader can say "the last page" only when it is.
    /// Left out when either is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tail_is_last_page: Option<bool>,
}

/// Whether `tail_page` is the document's last page, when both are known.
pub(crate) fn tail_is_last_page(tail_page: Option<u32>, page_count: Option<u32>) -> Option<bool> {
    Some(tail_page?.checked_add(1)? == page_count?)
}

#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ExplainResult {
    pub(crate) text: String,
    pub(crate) model: ModelInfo,
}
redact_debug!(ExplainResult);

/// What loading the model in use once says (D218), as the settings are told: it runs here, it
/// cannot run here, there is not enough free memory to try it now, or its file is damaged.
/// `Skipped` loads nothing and says nothing: an answer is asked or being written (its own start
/// then tells, as before), another check runs, the model is being added or removed, or the
/// vault locked meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LoadCheck {
    Ready,
    CannotRun,
    Memory,
    Damaged,
    Skipped,
}

impl From<AiError> for LoadCheck {
    fn from(error: AiError) -> Self {
        match error {
            AiError::Failed => Self::CannotRun,
            AiError::Memory(_) => Self::Memory,
            AiError::Damaged => Self::Damaged,
            AiError::NotInstalled
            | AiError::Busy
            | AiError::Storage
            | AiError::SummaryTooLarge
            | AiError::Cancelled => Self::Skipped,
        }
    }
}

/// What a refusal for memory knew (#305): how much the start needs and how much is free now
/// (none when this computer's free memory could not be read). The numbers the budget check
/// already had, handed to the screen so it can say them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryShortfall {
    pub needed_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_bytes: Option<u64>,
}

/// Why a run gave nothing, as the renderer is told (`code`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AiError {
    NotInstalled,
    Damaged,
    /// Not enough free memory now, with the numbers when the budget check had them.
    Memory(Option<MemoryShortfall>),
    /// The model is being added or removed.
    Busy,
    /// The model's file could not be read from this computer's disk.
    Storage,
    /// The complete postprocessed summary cannot fit its saved-answer budget.
    SummaryTooLarge,
    /// The vault locked, or the reader left: nothing to show.
    Cancelled,
    /// Anything else: the helper could not start, answer, or answer in time, or the request
    /// was not one the reader sends.
    Failed,
}

impl AiError {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::NotInstalled => "aiNotInstalled",
            Self::Damaged => "aiDamaged",
            Self::Memory(_) => "aiMemory",
            Self::Busy => "aiBusy",
            Self::Storage => "aiStorage",
            Self::SummaryTooLarge => "aiSummaryTooLarge",
            Self::Cancelled => "aiCancelled",
            Self::Failed => "aiFailed",
        }
    }
}

/// The helper's thread count: one core left for myCarlos, at most four.
pub(crate) fn threads() -> u32 {
    let cores = std::thread::available_parallelism().map_or(2, |count| count.get());
    cores.saturating_sub(1).clamp(1, 4) as u32
}

/// The free memory a start needs for a model of `size` bytes, checked before the model is
/// verified. On Linux the sealed copy and the weights read from it are both in memory until the
/// helper has loaded and closed it.
pub(crate) fn needed_bytes(size: u64) -> u64 {
    size.saturating_mul(copies()).saturating_add(WORKING_BYTES)
}

/// The copies of the weights held in memory at a start: on Linux the sealed copy beside the
/// loaded weights.
pub(crate) fn copies() -> u64 {
    if cfg!(target_os = "linux") {
        2
    } else {
        1
    }
}

/// What a start of a model of `size` bytes asks for, given the card the helper made for it when
/// there is one: today's rule, or the card's formula when that is more (#305), never less.
pub(crate) fn needed_for(size: u64, card: Option<&crate::model_limits::ModelCard>) -> u64 {
    crate::model_limits::needed_with_card(needed_bytes(size), size, copies(), card)
}

/// The free memory still needed once the model is verified, checked again just before the
/// helper starts: on Linux the sealed copy then exists and already takes its share, so only the
/// loaded weights and the working memory are left to find.
pub(crate) fn needed_after_verifying(size: u64) -> u64 {
    size.saturating_add(WORKING_BYTES)
}

/// As [`needed_after_verifying`], with the card's formula when that asks for more (one copy of
/// the weights is left to find once the sealed copy exists): never less.
pub(crate) fn needed_after_verifying_for(
    size: u64,
    card: Option<&crate::model_limits::ModelCard>,
) -> u64 {
    crate::model_limits::needed_with_card(needed_after_verifying(size), size, 1, card)
}

/// The helper's own memory limit on Linux (its data size), above the weights: [`LIMIT_BYTES`], or
/// the card's cache and runtime plus the same headroom over the working memory when that is more.
/// A model whose cache is over 1.5 GiB would otherwise pass the budget and then fail to allocate.
pub(crate) fn limit_for(size: u64, card: Option<&crate::model_limits::ModelCard>) -> u64 {
    let flat = size.saturating_add(LIMIT_BYTES);
    card.and_then(|card| crate::model_limits::formula_bytes(size, 1, card))
        .map_or(flat, |formula| {
            flat.max(formula.saturating_add(LIMIT_BYTES - WORKING_BYTES))
        })
}

/// Checks a summary request: 1 to [`MAX_PAGES`] pages, indexes strictly increasing and below
/// [`MAX_PAGES`], each page at most [`MAX_PAGE_BYTES`], all at most [`MAX_TEXT_BYTES`], some
/// text, and a language myCarlos speaks.
pub(crate) fn check_summary(request: &SummarizeRequest) -> Result<(), AiError> {
    let pages = &request.pages;
    let ordered = pages.windows(2).all(|pair| pair[0].index < pair[1].index);
    let total: usize = pages.iter().map(|page| page.text.len()).sum();
    let valid = !pages.is_empty()
        && pages.len() <= MAX_PAGES
        && ordered
        && pages
            .iter()
            .all(|page| (page.index as usize) < MAX_PAGES && page.text.len() <= MAX_PAGE_BYTES)
        && total <= MAX_TEXT_BYTES
        && pages.iter().any(|page| !page.text.trim().is_empty())
        && request
            .page_count
            .is_none_or(|count| pages.last().is_some_and(|last| last.index < count))
        && model_helper::language_name(&request.lang).is_some();
    valid.then_some(()).ok_or(AiError::Failed)
}

/// Checks an explain request: a term of 1 to [`MAX_TERM_CHARS`], a sentence of at most
/// [`MAX_CONTEXT_CHARS`], and a language myCarlos speaks.
pub(crate) fn check_explain(request: &ExplainRequest) -> Result<(), AiError> {
    let term = request.term.trim().chars().count();
    let valid = (1..=MAX_TERM_CHARS).contains(&term)
        && request.context.chars().count() <= MAX_CONTEXT_CHARS
        && model_helper::language_name(&request.lang).is_some();
    valid.then_some(()).ok_or(AiError::Failed)
}

/// The app's runner and where its model comes from.
pub(crate) struct ModelRuntime {
    runner: Arc<Runner>,
    source: Box<dyn ModelSource>,
    probe: Box<dyn MemoryProbe>,
    /// Builds the helper's start from the verified model.
    launch: fn(&Verified) -> Result<RunnerConfig, AiError>,
    /// The model the last answer here came from: the vault keeps an answer
    /// only under the model that gave one (#212).
    answered: Mutex<Option<ModelInfo>>,
    /// The claim of the last answer asked, until it ends: while it is current, a load check
    /// loads nothing (D218). Taken with the claim itself, so a check never misses an answer.
    /// An answer whose worker never runs (its hold ended first: a lock, a newer answer) is
    /// cleared by nothing here, but its claim is no longer current by then, so it holds no
    /// check back.
    answering: Mutex<Option<crate::local_runner::Ticket>>,
    /// A load check is running: a second one is not queued behind it.
    checking: AtomicBool,
}

/// Ends an answer's claim on the load check, however the answer ends.
struct AnswerEnds<'a> {
    answering: &'a Mutex<Option<crate::local_runner::Ticket>>,
    ticket: crate::local_runner::Ticket,
}

impl Drop for AnswerEnds<'_> {
    fn drop(&mut self) {
        let mut answering = self
            .answering
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *answering == Some(self.ticket) {
            *answering = None;
        }
    }
}

/// How often, and how far apart, a load check tries to stop its model while something holds
/// the process for a moment.
const CHECK_STOP_TRIES: usize = 50;
const CHECK_STOP_WAIT: Duration = Duration::from_millis(20);

/// Lets the next load check run, however this one ends.
struct CheckEnds<'a>(&'a AtomicBool);

impl Drop for CheckEnds<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl ModelRuntime {
    pub(crate) fn new(
        source: Box<dyn ModelSource>,
        probe: Box<dyn MemoryProbe>,
        launch: fn(&Verified) -> Result<RunnerConfig, AiError>,
    ) -> Self {
        Self {
            runner: Arc::new(Runner::new(idle_config())),
            source,
            probe,
            launch,
            answered: Mutex::new(None),
            answering: Mutex::new(None),
            checking: AtomicBool::new(false),
        }
    }

    /// The model the last answer here came from, if one has: what an answer
    /// the vault is asked to keep must name.
    pub(crate) fn answered_model(&self) -> Option<ModelInfo> {
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn answered_by(&self, model: &ModelInfo) {
        *self.answered.lock().unwrap_or_else(PoisonError::into_inner) = Some(model.clone());
    }

    /// The runner, for the lock to stop (`local_runner::install`).
    pub(crate) fn runner(&self) -> Arc<Runner> {
        Arc::clone(&self.runner)
    }

    /// Starts the helper if it is not running: the memory first, from the model's listed size,
    /// then the model verified again, then the start.
    fn start(&self, ticket: crate::local_runner::Ticket) -> Result<(), AiError> {
        let mut unavailable = None;
        let prepare = || {
            let size = self.source.installed_size().ok_or_else(|| {
                unavailable = Some(AiError::NotInstalled);
                RunnerError::NotRunning
            })?;
            if let Budget::Refused {
                needed_bytes,
                available_bytes,
            } = check_budget(needed_for(size, self.source.card().as_ref()), &*self.probe)
            {
                unavailable = Some(AiError::Memory(Some(MemoryShortfall {
                    needed_bytes,
                    available_bytes,
                })));
                return Err(RunnerError::Budget {
                    needed_bytes,
                    available_bytes,
                });
            }
            let verified = self.source.verified().map_err(|reason| {
                unavailable = Some(match reason {
                    Unavailable::NotInstalled => AiError::NotInstalled,
                    Unavailable::Damaged => AiError::Damaged,
                    Unavailable::Unsupported => AiError::Failed,
                    Unavailable::Storage => AiError::Storage,
                    Unavailable::Busy => AiError::Busy,
                    // The verified-model check has no numbers of its own: the budget check
                    // above (the same rule) is the one that gives them.
                    Unavailable::Memory => AiError::Memory(None),
                });
                RunnerError::NotRunning
            })?;
            (self.launch)(&verified).map_err(|error| {
                unavailable = Some(error);
                RunnerError::NotRunning
            })
        };
        let started = self.runner.start_for(ticket, &*self.probe, prepare);
        match (started, unavailable) {
            (Ok(_), _) => Ok(()),
            (Err(_), Some(error)) => Err(error),
            (Err(error), None) => Err(from_runner(&error)),
        }
    }

    /// A summary of the pages that fit, in the language asked. `watch` is told the answer's
    /// own time limit as it is asked.
    #[cfg(test)]
    pub(crate) fn summarize(
        &self,
        request: SummarizeRequest,
        watch: AnswerWatch,
    ) -> Result<SummaryResult, AiError> {
        self.summarize_for(self.reserve_answer(), request, watch, &mut |_, _| ())
    }

    pub(crate) fn reserve_answer(&self) -> crate::local_runner::Ticket {
        let mut answering = self.answers();
        let ticket = self.runner.ticket();
        *answering = Some(ticket);
        ticket
    }

    fn answers(&self) -> std::sync::MutexGuard<'_, Option<crate::local_runner::Ticket>> {
        self.answering
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn answer_ends(&self, ticket: crate::local_runner::Ticket) -> AnswerEnds<'_> {
        AnswerEnds {
            answering: &self.answering,
            ticket,
        }
    }

    /// The claim a load check runs under (D218): the one in force now, ending none, unless an
    /// answer is asked or being written, when there is none and the check loads nothing. The
    /// command reads it before it checks that the vault is unlocked, so a lock in between ends
    /// the check.
    pub(crate) fn load_check_claim(&self) -> Option<crate::local_runner::Ticket> {
        let answering = self.answers();
        if answering.is_some_and(|answer| self.runner.is_current(answer)) {
            return None;
        }
        Some(self.runner.current_ticket())
    }

    /// Loads the model in use once under `claim` ([`Self::load_check_claim`]), to say now
    /// whether it runs on this computer, then stops it: no model stays loaded for a check
    /// (D218). It goes through an answer's own start (the memory, the model verified again,
    /// the helper's hello and card), so a model that passes starts the same way for its first
    /// answer, and its card confirms what the settings say it reads. It never waits behind an
    /// answer and never cancels one: an answer asked while it loads ends the check (`Skipped`)
    /// and loads the model itself, and one asked after the hello keeps the loaded model. A
    /// model an earlier answer loaded is `Ready` and stays loaded, as it would have. One check
    /// at a time.
    pub(crate) fn check_load(&self, claim: crate::local_runner::Ticket) -> LoadCheck {
        self.check_load_with(claim, || ())
    }

    /// [`Self::check_load`], with `loaded` run between the load and the stop (tests: an answer
    /// asked then).
    fn check_load_with(
        &self,
        claim: crate::local_runner::Ticket,
        loaded: impl FnOnce(),
    ) -> LoadCheck {
        if !self.runner.is_current(claim) || self.checking.swap(true, Ordering::SeqCst) {
            return LoadCheck::Skipped;
        }
        let _ends = CheckEnds(&self.checking);
        match self.runner.is_running_for(claim) {
            Some(true) => return LoadCheck::Ready,
            Some(false) => (),
            None => return LoadCheck::Skipped,
        }
        let outcome = match self.start(claim) {
            Ok(()) => LoadCheck::Ready,
            Err(error) => LoadCheck::from(error),
        };
        loaded();
        // Decided under the answers' lock: an answer asked before has a newer claim and keeps
        // the model; one asked after finds none and starts its own. That lock goes before the
        // helper is waited for, so an answer's admission (which holds the vault's and the idle
        // lock's) never waits for a model to exit. A stale request still leaving its start may
        // hold the process for a moment: tried again, never past about a second.
        for _ in 0..CHECK_STOP_TRIES {
            let answers = self.answers();
            match self.runner.stop_if_current(claim, move || drop(answers)) {
                CheckStop::Held => std::thread::sleep(CHECK_STOP_WAIT),
                CheckStop::Stopped | CheckStop::Claimed => break,
            }
        }
        outcome
    }

    /// `progress` is told how far it is, with the time left in seconds when there is a number
    /// (`summary_progress`): counts and seconds only.
    pub(crate) fn summarize_for(
        &self,
        ticket: crate::local_runner::Ticket,
        request: SummarizeRequest,
        watch: AnswerWatch,
        progress: &mut dyn FnMut(Progress, Option<u32>),
    ) -> Result<SummaryResult, AiError> {
        let _ends = self.answer_ends(ticket);
        check_summary(&request)?;
        let page_count = request.page_count;
        // The request is written to the helper when its watch is told its limit: the reading,
        // and this run's speeds, start there (after the helper's start, if it had to start).
        let written_at = Arc::new(OnceLock::new());
        let mark = Arc::clone(&written_at);
        self.runner.watch_answer(
            ticket,
            Box::new(move |limit| {
                let _ = mark.set(Instant::now());
                watch(limit);
            }),
        );
        self.start(ticket)?;
        let kept = match self.runner.status() {
            RunnerStatus::Ready { model }
            | RunnerStatus::Working { model }
            | RunnerStatus::Installed { model } => crate::summary_progress::kept(&model.sha256),
            _ => None,
        };
        let mut estimate = crate::summary_progress::Estimate::new(kept, Instant::now());
        let summary = self
            .runner
            .summarize_with_progress(
                ticket,
                &SummaryRequest {
                    lang: request.lang,
                    pages: request.pages,
                    max_sentences: model_helper::MAX_SENTENCES,
                },
                &mut |step| {
                    if let Some(at) = written_at.get() {
                        estimate.start_at(*at);
                    }
                    progress(step, estimate.after(step, Instant::now()));
                },
            )
            .map_err(|error| from_runner(&error))?;
        // Finished: its speed is the next estimate's start. A cancelled or failed one is not kept.
        if let Some(stats) = &summary.stats {
            crate::summary_progress::record(&summary.model.sha256, stats);
        }
        self.answered_by(&summary.model);
        Ok(SummaryResult {
            sentences: summary.sentences,
            model: summary.model,
            last_page: summary.last_page,
            last_page_cut: summary.last_page_cut,
            tail_page: summary.tail_page,
            tail_is_last_page: tail_is_last_page(summary.tail_page, page_count),
        })
    }

    /// What a term means in its sentence, in the language asked. `watch` is told the answer's
    /// own time limit as it is asked.
    pub(crate) fn explain_for(
        &self,
        ticket: crate::local_runner::Ticket,
        request: ExplainRequest,
        watch: AnswerWatch,
    ) -> Result<ExplainResult, AiError> {
        let _ends = self.answer_ends(ticket);
        check_explain(&request)?;
        self.runner.watch_answer(ticket, watch);
        self.start(ticket)?;
        let (text, model) = self
            .runner
            .explain(ticket, request.term.trim(), &request.context, &request.lang)
            .map_err(|error| from_runner(&error))?;
        self.answered_by(&model);
        Ok(ExplainResult { text, model })
    }

    /// The speed check (#305 PR 4): the fixed FAKE explain request through the normal runner,
    /// and the counts and times the helper reported for it. The answer is dropped. It takes the
    /// runner's one slot like any answer, so it cannot overlap one, and a cancel or a lock stops it.
    pub(crate) fn speed_check_for(
        &self,
        ticket: crate::local_runner::Ticket,
        watch: AnswerWatch,
    ) -> Result<crate::model_helper::Stats, AiError> {
        let _ends = self.answer_ends(ticket);
        let request = crate::speed_check::check_request();
        check_explain(&request)?;
        self.runner.watch_answer(ticket, watch);
        self.start(ticket)?;
        self.runner
            .explain(ticket, request.term.trim(), &request.context, &request.lang)
            .map_err(|error| from_runner(&error))?;
        self.runner.last_stats().ok_or(AiError::Failed)
    }

    /// Ends the run in flight, if any: its process stops; the next run starts it again.
    pub(crate) fn cancel(&self) {
        self.runner.cancel_all();
    }

    /// Stops the helper, for the model file to be added or removed.
    pub(crate) fn stop(&self) {
        self.runner.cancel_all();
        self.runner.stop();
    }
}

fn from_runner(error: &RunnerError) -> AiError {
    match error {
        RunnerError::Budget {
            needed_bytes,
            available_bytes,
        } => AiError::Memory(Some(MemoryShortfall {
            needed_bytes: *needed_bytes,
            available_bytes: *available_bytes,
        })),
        RunnerError::Cancelled => AiError::Cancelled,
        RunnerError::SummaryTooLarge => AiError::SummaryTooLarge,
        RunnerError::Start(_)
        | RunnerError::NotRunning
        | RunnerError::Timeout
        | RunnerError::Protocol(_)
        | RunnerError::Model(_) => AiError::Failed,
    }
}

/// Never started: `ModelRuntime` starts with what `launch` builds.
fn idle_config() -> RunnerConfig {
    RunnerConfig {
        command: PathBuf::new(),
        args: Vec::new(),
        needed_bytes: u64::MAX,
        start_timeout: START_TIMEOUT,
        answer_limit: ANSWER_LIMIT,
        memory_limit_bytes: None,
        expected_model: None,
        model_file: None,
        sandboxed: true,
        generation_threads: None,
    }
}

/// The model helper's start for `verified`: this executable in its helper mode, sandboxed, with
/// the verified model expected in its hello. Production code builds no other helper start.
pub(crate) fn helper_launch(verified: &Verified) -> Result<RunnerConfig, AiError> {
    let executable = std::env::current_exe().map_err(|_| AiError::Failed)?;
    launch_at(executable, verified)
}

/// [`helper_launch`] with the executable given.
fn launch_at(executable: PathBuf, verified: &Verified) -> Result<RunnerConfig, AiError> {
    if !cfg!(any(target_os = "linux", windows)) {
        return Err(AiError::Failed);
    }
    let file = verified.file.try_clone().map_err(|_| AiError::Failed)?;
    #[cfg(target_os = "linux")]
    if !sealed(&file) {
        return Err(AiError::Damaged);
    }
    // Windows (#681): the helper is told where the file this handle holds really is, with every
    // link already followed, and which file it is. The path myCarlos opened it by may lead
    // somewhere else by the time the helper starts (see `model_identity`).
    #[cfg(windows)]
    let (model, model_identity) = {
        let identity = crate::model_identity::of(&file).map_err(|_| AiError::Failed)?;
        let resolved = crate::model_identity::final_path(&file).map_err(|_| AiError::Failed)?;
        // The handle is the file that was asked for, by its name at least.
        let named = resolved
            .file_name()
            .zip(verified.path.file_name())
            .is_some_and(|(found, asked)| found.eq_ignore_ascii_case(asked));
        if !named {
            return Err(AiError::Failed);
        }
        (model_helper::ModelFile::Path(resolved), Some(identity))
    };
    #[cfg(not(windows))]
    let (model, model_identity) = (
        model_helper::ModelFile::Descriptor(model_helper::MODEL_FD),
        None,
    );
    let threads = threads();
    let args = model_helper::arguments(&model_helper::Settings {
        chat_format: verified.chat_format,
        threads,
        model,
        name: verified.info.name.clone(),
        sha256: verified.info.sha256.clone(),
        model_identity,
    });
    Ok(RunnerConfig {
        command: executable,
        args,
        needed_bytes: needed_after_verifying_for(verified.size_bytes, verified.card.as_ref()),
        start_timeout: START_TIMEOUT,
        answer_limit: ANSWER_LIMIT,
        memory_limit_bytes: Some(limit_for(verified.size_bytes, verified.card.as_ref())),
        expected_model: Some(verified.info.clone()),
        model_file: Some(Arc::new(file)),
        sandboxed: true,
        generation_threads: Some(threads),
    })
}

/// Whether `file` is a memfd sealed against every change, as `local_model` hands it over.
#[cfg(target_os = "linux")]
pub(crate) fn sealed(file: &std::fs::File) -> bool {
    use std::os::fd::AsRawFd;
    let all = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: F_GET_SEALS only reads the descriptor's seals.
    let seals = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };
    seals >= 0 && seals & all == all
}

static APP: OnceLock<ModelRuntime> = OnceLock::new();

/// Sets where the app's model comes from and how free memory is read, once, at setup (the
/// install step: its store and its memory probe). `false` when the runtime was already made.
#[allow(dead_code)] // Called by the install step's setup (local_model), which lands separately.
pub(crate) fn init(source: Box<dyn ModelSource>, probe: Box<dyn MemoryProbe>) -> bool {
    let mut made = false;
    APP.get_or_init(|| {
        made = true;
        installed(ModelRuntime::new(source, probe, helper_launch))
    });
    made
}

/// The app's model runtime, installed for the lock. Until `init` names a source, there is no
/// model, as `ai_model_status` says.
pub(crate) fn app() -> &'static ModelRuntime {
    APP.get_or_init(|| {
        installed(ModelRuntime::new(
            Box::new(NoModel),
            Box::new(local_runner::ProcMemInfo),
            helper_launch,
        ))
    })
}

fn installed(runtime: ModelRuntime) -> ModelRuntime {
    local_runner::install(runtime.runner());
    runtime
}

/// Stops the app's model helper, if it runs: for `local_model` before it adds or removes the
/// model file.
#[allow(dead_code)] // Called by the install step (local_model), which lands separately.
pub(crate) fn stop() {
    app().stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(index: u32, text: &str) -> Page {
        Page {
            index,
            text: text.to_owned(),
        }
    }

    fn summary(pages: Vec<Page>, lang: &str) -> SummarizeRequest {
        SummarizeRequest {
            pages,
            lang: lang.to_owned(),
            record_id: None,
            ticket: None,
            page_count: None,
        }
    }

    #[test]
    fn summary_size_error_survives_runner_and_owned_save_boundaries() {
        assert_eq!(
            from_runner(&RunnerError::SummaryTooLarge),
            AiError::SummaryTooLarge
        );
        assert_eq!(AiError::SummaryTooLarge.code(), "aiSummaryTooLarge");
        let mut answer = kept_summary();
        if let KeptAnswer::Summary { sentences, .. } = &mut answer {
            sentences[0].text = "x".repeat(crate::summary_contract::MAX_BYTES);
        }
        assert!(matches!(
            answer.checked_content(Some(&[None, None])),
            Err(crate::summary_contract::Error::TooLarge)
        ));
    }

    /// What the page reads is one plain code for each kind of runner error: a start that failed, a
    /// helper that is gone, a late answer, a reply off the contract and the model's own refusal all
    /// look the same to it (`AiError::Failed` carries no text, so nothing the helper said can reach
    /// the page), while a cancel, a summary too large for the save and a memory shortfall keep their own.
    #[test]
    fn every_runner_error_becomes_the_one_error_the_page_reads_for_it() {
        let words = "FAKE helper words that must never reach the page";
        let failed = [
            RunnerError::Start(words.to_owned()),
            RunnerError::NotRunning,
            RunnerError::Timeout,
            RunnerError::Protocol(words.to_owned()),
            RunnerError::Model(words.to_owned()),
        ];
        for error in &failed {
            assert_eq!(from_runner(error), AiError::Failed, "{}", error.code());
            assert_eq!(from_runner(error).code(), "aiFailed", "{}", error.code());
        }

        assert_eq!(from_runner(&RunnerError::Cancelled), AiError::Cancelled);
        assert_eq!(from_runner(&RunnerError::Cancelled).code(), "aiCancelled");
        assert_eq!(
            from_runner(&RunnerError::SummaryTooLarge),
            AiError::SummaryTooLarge
        );

        // The budget's two numbers go through as they are, and an unknown free amount stays unknown.
        for available_bytes in [None, Some(0), Some(5_000_000_000)] {
            assert_eq!(
                from_runner(&RunnerError::Budget {
                    needed_bytes: 7_000_000_000,
                    available_bytes,
                }),
                AiError::Memory(Some(MemoryShortfall {
                    needed_bytes: 7_000_000_000,
                    available_bytes,
                }))
            );
        }
        assert_eq!(
            from_runner(&RunnerError::Budget {
                needed_bytes: 1,
                available_bytes: None,
            })
            .code(),
            "aiMemory"
        );
    }

    #[test]
    fn a_summary_request_must_be_pages_the_reader_could_have_read() {
        assert_eq!(
            check_summary(&summary(vec![page(0, "FAKE text")], "fr")),
            Ok(())
        );
        assert_eq!(
            check_summary(&summary(vec![page(0, "a"), page(3, "b")], "zh-TW")),
            Ok(())
        );
        let refused = [
            summary(vec![], "en"),
            summary(vec![page(1, "a"), page(1, "b")], "en"),
            summary(vec![page(2, "a"), page(1, "b")], "en"),
            summary(vec![page(50, "a")], "en"),
            summary(vec![page(0, &"x".repeat(MAX_PAGE_BYTES + 1))], "en"),
            summary(vec![page(0, "  \n ")], "en"),
            summary(vec![page(0, "FAKE text")], "de"),
            summary((0..51).map(|index| page(index, "a")).collect(), "en"),
            summary(
                (0..5)
                    .map(|index| page(index, &"x".repeat(MAX_PAGE_BYTES)))
                    .collect(),
                "en",
            ),
        ];
        for request in refused {
            assert_eq!(check_summary(&request), Err(AiError::Failed));
        }
        // A page count, when given, is past the last page sent (E4b).
        let counted = |count| SummarizeRequest {
            page_count: Some(count),
            ..summary(vec![page(0, "a"), page(3, "b")], "en")
        };
        assert_eq!(check_summary(&counted(4)), Ok(()));
        assert_eq!(check_summary(&counted(70)), Ok(()));
        assert_eq!(check_summary(&counted(3)), Err(AiError::Failed));
        assert_eq!(check_summary(&counted(0)), Err(AiError::Failed));
        // The renderer may send it.
        let sent: SummarizeRequest = serde_json::from_value(serde_json::json!({
            "pages": [{"index": 0, "text": "FAKE text"}],
            "lang": "en",
            "pageCount": 12,
        }))
        .unwrap();
        assert_eq!(sent.page_count, Some(12));
    }

    #[test]
    fn a_tail_page_is_the_last_page_only_when_the_document_ends_there() {
        // The document's last page (index 11 of 12) read after a gap.
        assert_eq!(tail_is_last_page(Some(11), Some(12)), Some(true));
        // Only the text read's last page: a 70-page document cut at 50 pages, or a last page
        // that was blank or refused.
        assert_eq!(tail_is_last_page(Some(49), Some(70)), Some(false));
        assert_eq!(tail_is_last_page(Some(10), Some(12)), Some(false));
        // Unknown either way: left out.
        assert_eq!(tail_is_last_page(None, Some(12)), None);
        assert_eq!(tail_is_last_page(Some(11), None), None);
        assert_eq!(tail_is_last_page(Some(u32::MAX), Some(0)), None);
    }

    #[test]
    fn an_explain_request_has_a_short_term_a_bounded_sentence_and_a_known_language() {
        let explain = |term: &str, context: &str, lang: &str| ExplainRequest {
            term: term.to_owned(),
            context: context.to_owned(),
            lang: lang.to_owned(),
            record_id: None,
        };
        assert_eq!(
            check_explain(&explain("HbA1c", "FAKE HbA1c 6.1%", "pl")),
            Ok(())
        );
        assert_eq!(check_explain(&explain("HbA1c", "", "en")), Ok(()));
        for request in [
            explain(" ", "x", "en"),
            explain(&"t".repeat(MAX_TERM_CHARS + 1), "x", "en"),
            explain("t", &"c".repeat(MAX_CONTEXT_CHARS + 1), "en"),
            explain("t", "x", "xx"),
        ] {
            assert_eq!(check_explain(&request), Err(AiError::Failed));
        }
    }

    #[test]
    fn an_answer_may_take_five_minutes_at_least_twenty_at_most_and_longer_for_a_longer_prompt() {
        assert_eq!(ANSWER_LIMIT.for_request(0, 0), Duration::from_secs(5 * 60));
        // The FAKE discharge summary (3,563 bytes): about 1,938 prompt tokens, estimated long.
        assert_eq!(
            ANSWER_LIMIT.for_request(1_938, 400),
            Duration::from_millis(30_000 + 1_938 * 150 + 400 * 600)
        );
        assert_eq!(
            ANSWER_LIMIT.for_request(model_helper::CONTEXT_TOKENS, 400),
            Duration::from_secs(20 * 60)
        );
    }

    #[test]
    fn the_requests_may_name_their_document_for_the_answer_to_be_kept() {
        let id = uuid::Uuid::nil().to_string();
        let summary: SummarizeRequest = serde_json::from_value(serde_json::json!({
            "pages": [{"index": 0, "text": "a"}], "lang": "en", "recordId": id, "ticket": id
        }))
        .unwrap();
        assert_eq!(summary.record_id, Some(uuid::Uuid::nil()));
        assert_eq!(summary.ticket, Some(uuid::Uuid::nil()));
        let explain: ExplainRequest = serde_json::from_value(serde_json::json!({
            "term": "a", "context": "b", "lang": "en", "recordId": id
        }))
        .unwrap();
        assert_eq!(explain.record_id, Some(uuid::Uuid::nil()));
        assert!(serde_json::from_value::<ExplainRequest>(serde_json::json!({
            "term": "a", "context": "b", "lang": "en", "ticket": id
        }))
        .is_err());
    }

    fn kept_summary() -> KeptAnswer {
        KeptAnswer::Summary {
            sentences: vec![
                Sentence {
                    text: "FAKE first".to_owned(),
                    quote: "FAKE quote one".to_owned(),
                },
                Sentence {
                    text: "FAKE second".to_owned(),
                    quote: String::new(),
                },
            ],
            last_page: 2,
            read_pages: vec![0, 1],
            partial: true,
            pages_missing: false,
            model: ModelInfo {
                name: "FAKE model".to_owned(),
                sha256: "0".repeat(64),
            },
            lang: "fr".to_owned(),
            created_at: 7,
        }
    }

    #[test]
    fn a_kept_summary_is_kept_as_the_reader_keeps_one_with_its_source_places() {
        let span = SourceSpan {
            page: 1,
            start: 3,
            end: 17,
        };
        let (input, content) = kept_summary().content(Some(&[Some(span), None])).unwrap();
        assert_eq!(
            (input.tool, input.lang.as_str(), input.term.as_deref()),
            (AiTool::Summary, "fr", None)
        );
        assert_eq!(
            (input.model_name.as_str(), input.model_sha256.len()),
            ("FAKE model", 64)
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&content).unwrap(),
            serde_json::json!({
                "tool": "summary",
                "sentences": [
                    {"text": "FAKE first", "quote": "FAKE quote one",
                     "source": {"page": 1, "start": 3, "end": 17}},
                    {"text": "FAKE second", "quote": "", "source": null}
                ],
                "model": {"name": "FAKE model", "sha256": "0".repeat(64)},
                "lang": "fr", "createdAt": 7, "partial": true, "lastPage": 2,
                "pagesMissing": false
            })
        );
        // The vault's own check takes it, under the model that gave it.
        assert!(crate::vault::check_ai_answer(
            &input,
            content.as_bytes(),
            Some(("FAKE model", &"0".repeat(64)))
        )
        .is_ok());
    }

    #[test]
    fn summary_read_pages_preserves_sparse_head_and_only_the_reported_tail() {
        assert_eq!(summary_read_pages(&[0, 1, 2], 0, Some(2)), Some(vec![0, 2]));
        assert_eq!(
            summary_read_pages(&[0, 2, 3, 4], 2, Some(4)),
            Some(vec![0, 2, 4])
        );
        assert_eq!(summary_read_pages(&[0, 2, 4], 2, None), Some(vec![0, 2]));
        assert_eq!(summary_read_pages(&[0, 2, 4], 4, None), Some(vec![0, 2, 4]));
        for (sent, head, tail) in [
            (vec![], 0, None),
            (vec![0, 2], 1, None),
            (vec![0, 2], 0, Some(1)),
            (vec![0, 2], 2, Some(0)),
            (vec![0, 2], 2, Some(2)),
            (vec![0, 0], 0, None),
            (vec![2, 0], 0, None),
            (vec![MAX_PAGES as u32], MAX_PAGES as u32, None),
        ] {
            assert!(summary_read_pages(&sent, head, tail).is_none());
        }
    }

    #[test]
    fn kept_tail_source_passes_the_save_contract_but_an_unread_gap_does_not() {
        let mut answer = kept_summary();
        if let KeptAnswer::Summary { read_pages, .. } = &mut answer {
            *read_pages = summary_read_pages(&[0, 1, 2], 0, Some(2)).unwrap();
        }
        let source = |page| SourceSpan {
            page,
            start: 0,
            end: 1,
        };
        let (input, content) = answer.content(Some(&[Some(source(2)), None])).unwrap();
        assert!(crate::vault::check_ai_answer(
            &input,
            content.as_bytes(),
            Some(("FAKE model", &"0".repeat(64)))
        )
        .is_ok());
        assert!(answer.content(Some(&[Some(source(0)), None])).is_some());
        assert!(answer.content(Some(&[Some(source(1)), None])).is_none());
        assert!(answer.content(Some(&[Some(source(3)), None])).is_none());
        assert!(answer.content(Some(&[None, None])).is_some());
    }

    #[test]
    fn kept_sources_refuse_absent_pages_inside_the_head_prefix_too() {
        let mut answer = kept_summary();
        if let KeptAnswer::Summary { read_pages, .. } = &mut answer {
            *read_pages = summary_read_pages(&[0, 2, 3, 4], 2, Some(4)).unwrap();
        }
        let source = |page| SourceSpan {
            page,
            start: 0,
            end: 1,
        };
        for page in [0, 2, 4] {
            assert!(answer.content(Some(&[Some(source(page)), None])).is_some());
        }
        for page in [1, 3, 5] {
            assert!(answer.content(Some(&[Some(source(page)), None])).is_none());
        }
    }

    #[test]
    fn a_kept_answer_takes_only_sources_that_fit_it() {
        let span = |page| SourceSpan {
            page,
            start: 0,
            end: 1,
        };
        // One per sentence, no more and no fewer, and none for a summary is refused.
        assert!(kept_summary().content(Some(&[None])).is_none());
        assert!(kept_summary().content(Some(&[None, None, None])).is_none());
        assert!(kept_summary().content(None).is_none());
        // Never past the last page the model read.
        assert!(kept_summary()
            .content(Some(&[Some(span(2)), None]))
            .is_none());
        assert!(kept_summary()
            .content(Some(&[Some(span(0)), Some(span(1))]))
            .is_some());
        // An explanation has no source places.
        let explained = KeptAnswer::Explain {
            term: "HbA1c".to_owned(),
            context: "FAKE HbA1c 6.1%".to_owned(),
            text: "FAKE text".to_owned(),
            model: ModelInfo {
                name: "FAKE model".to_owned(),
                sha256: "0".repeat(64),
            },
            lang: "en".to_owned(),
            created_at: 7,
        };
        assert!(explained.content(Some(&[])).is_none());
        let (input, content) = explained.content(None).unwrap();
        assert_eq!(
            (input.tool, input.term.as_deref()),
            (AiTool::Explain, Some("HbA1c"))
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&content).unwrap(),
            serde_json::json!({
                "tool": "explain", "term": "HbA1c", "context": "FAKE HbA1c 6.1%",
                "text": "FAKE text",
                "model": {"name": "FAKE model", "sha256": "0".repeat(64)},
                "lang": "en", "createdAt": 7
            })
        );
    }

    #[test]
    fn the_requests_refuse_fields_the_reader_does_not_send() {
        assert!(
            serde_json::from_value::<SummarizeRequest>(serde_json::json!({
                "pages": [{"index": 0, "text": "a"}], "lang": "en", "maxSentences": 99
            }))
            .is_err()
        );
        assert!(serde_json::from_value::<ExplainRequest>(serde_json::json!({
            "term": "a", "context": "b", "lang": "en"
        }))
        .is_ok());
    }

    #[test]
    fn the_results_have_the_shape_the_renderer_reads() {
        let model = ModelInfo {
            name: "FAKE model".to_owned(),
            sha256: "0".repeat(64),
        };
        assert_eq!(
            serde_json::to_value(SummaryResult {
                sentences: vec![Sentence {
                    text: "t".to_owned(),
                    quote: String::new()
                }],
                model: model.clone(),
                last_page: 3,
                last_page_cut: false,
                tail_page: None,
                tail_is_last_page: None,
            })
            .unwrap(),
            serde_json::json!({
                "sentences": [{"text": "t", "quote": ""}],
                "model": {"name": "FAKE model", "sha256": "0".repeat(64)},
                "lastPage": 3,
                "lastPageCut": false
            })
        );
        // A last page read after a gap is named; without one the shape is unchanged.
        assert_eq!(
            serde_json::to_value(SummaryResult {
                sentences: vec![Sentence {
                    text: "t".to_owned(),
                    quote: String::new()
                }],
                model: model.clone(),
                last_page: 3,
                last_page_cut: false,
                tail_page: Some(9),
                tail_is_last_page: Some(false),
            })
            .unwrap(),
            serde_json::json!({
                "sentences": [{"text": "t", "quote": ""}],
                "model": {"name": "FAKE model", "sha256": "0".repeat(64)},
                "lastPage": 3,
                "lastPageCut": false,
                "tailPage": 9,
                "tailIsLastPage": false
            })
        );
        assert_eq!(
            serde_json::to_value(ExplainResult {
                text: "t".to_owned(),
                model
            })
            .unwrap()["text"],
            "t"
        );
    }

    #[test]
    fn the_codes_are_the_agreed_ones() {
        let codes: Vec<_> = [
            AiError::NotInstalled,
            AiError::Damaged,
            AiError::Memory(None),
            AiError::Busy,
            AiError::Cancelled,
            AiError::Failed,
        ]
        .map(AiError::code)
        .into();
        assert_eq!(
            codes,
            [
                "aiNotInstalled",
                "aiDamaged",
                "aiMemory",
                "aiBusy",
                "aiCancelled",
                "aiFailed"
            ]
        );
    }

    #[test]
    fn threads_leave_a_core_and_stop_at_four() {
        assert!((1..=4).contains(&threads()));
    }

    #[test]
    fn the_memory_needed_counts_the_sealed_copy_on_linux_only_and_only_once() {
        let size = 2_000_000_000;
        let copies = if cfg!(target_os = "linux") { 2 } else { 1 };
        assert_eq!(needed_bytes(size), size * copies + WORKING_BYTES);
        // Checked again once the copy exists: it is not counted a second time.
        assert_eq!(needed_after_verifying(size), size + WORKING_BYTES);
        assert!(needed_after_verifying(size) <= needed_bytes(size));
    }

    #[test]
    fn a_start_asks_for_the_model_and_1_gib_above_it() {
        // Qwen3.5 4B's listed size.
        let size = 3_013_027_808;
        assert_eq!(needed_after_verifying(size), 4_086_769_632);
        let expected = if cfg!(target_os = "linux") {
            7_099_797_440
        } else {
            4_086_769_632
        };
        assert_eq!(needed_bytes(size), expected);
    }

    struct Fixed(Option<u64>);

    impl MemoryProbe for Fixed {
        fn available_bytes(&self) -> Option<u64> {
            self.0
        }
    }

    struct Fake {
        size: Option<u64>,
        verified: Result<(), Unavailable>,
        asked: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl ModelSource for Fake {
        fn installed_size(&self) -> Option<u64> {
            self.size
        }
        fn verified(&self) -> Result<Verified, Unavailable> {
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.verified?;
            Ok(Verified {
                file: tempfile::tempfile().unwrap(),
                path: PathBuf::from("/FAKE/model.gguf"),
                info: ModelInfo {
                    name: "FAKE model".to_owned(),
                    sha256: "ab".repeat(32),
                },
                size_bytes: 1024,
                chat_format: model_helper::ChatFormat::Builtin,
                card: None,
            })
        }
    }

    /// A source whose model has a card from an earlier session.
    struct WithCard(Fake, Option<crate::model_limits::ModelCard>);

    impl ModelSource for WithCard {
        fn installed_size(&self) -> Option<u64> {
            self.0.installed_size()
        }
        fn card(&self) -> Option<crate::model_limits::ModelCard> {
            self.1.clone()
        }
        fn verified(&self) -> Result<Verified, Unavailable> {
            self.0.verified()
        }
    }

    fn a_card(kv_bytes_per_token: u32) -> crate::model_limits::ModelCard {
        crate::model_limits::ModelCard {
            architecture: "qwen35".to_owned(),
            trained_context: 262_144,
            context_made: 8_192,
            parameters: 4_330_000_000,
            layers: 32,
            vocabulary: 248_320,
            recurrent: false,
            hybrid: false,
            kv_bytes_per_token,
            weights_bytes: 3_013_000_000,
        }
    }

    #[test]
    fn the_helpers_limit_and_the_check_after_verifying_follow_a_heavy_card_and_never_fall_below_the_flat_rule(
    ) {
        let size = 3 * GIB;
        let flat_limit = size + LIMIT_BYTES;
        // No card, an unknown cache, a small cache: the flat rules.
        for card in [None, Some(a_card(0)), Some(a_card(32 * 1024))] {
            assert_eq!(limit_for(size, card.as_ref()), flat_limit);
            assert_eq!(
                needed_after_verifying_for(size, card.as_ref()),
                needed_after_verifying(size)
            );
        }
        // A heavy cache (3 GiB at the full context): the helper may use it, and the check after
        // verifying asks for it (one copy of the weights, the cache, the runtime).
        let heavy = a_card(384 * 1024);
        let formula = crate::model_limits::formula_bytes(size, 1, &heavy).unwrap();
        assert!(formula > needed_after_verifying(size));
        assert_eq!(needed_after_verifying_for(size, Some(&heavy)), formula);
        assert!(limit_for(size, Some(&heavy)) >= formula + (LIMIT_BYTES - WORKING_BYTES));
        assert!(limit_for(size, Some(&heavy)) > flat_limit);
        // The limit leaves the same headroom over the need that the flat rule does.
        assert_eq!(
            limit_for(size, Some(&heavy)) - formula,
            LIMIT_BYTES - WORKING_BYTES
        );
    }

    #[test]
    fn a_cache_heavy_models_card_raises_what_a_start_asks_for_and_never_lowers_it() {
        let size = 3 * GIB;
        let free = needed_bytes(size) + GIB;
        let summarize = |card: Option<crate::model_limits::ModelCard>| {
            let (fake, _) = fake(Some(size), Ok(()));
            ModelRuntime::new(
                Box::new(WithCard(fake, card)),
                Box::new(Fixed(Some(free))),
                never_launch,
            )
            .summarize(summary(vec![page(0, "FAKE text")], "en"), Box::new(|_| ()))
        };
        // No card, a small cache, an unknown cache: today's rule fits, so the start goes on (and
        // fails only at the launch this test never allows).
        for card in [None, Some(a_card(32 * 1024)), Some(a_card(0))] {
            assert_eq!(summarize(card), Err(AiError::Failed));
        }
        // A cache of 384 KiB a token (3 GiB at the full context) needs more than the computer has
        // free: refused for memory, with the formula's number, never today's.
        let heavy = a_card(384 * 1024);
        let asked = needed_for(size, Some(&heavy));
        assert!(asked > free, "{asked} {free}");
        assert_eq!(
            summarize(Some(heavy)),
            Err(AiError::Memory(Some(MemoryShortfall {
                needed_bytes: asked,
                available_bytes: Some(free),
            })))
        );
    }

    fn never_launch(_: &Verified) -> Result<RunnerConfig, AiError> {
        Err(AiError::Failed)
    }

    fn runtime(fake: Fake, free: Option<u64>) -> ModelRuntime {
        ModelRuntime::new(Box::new(fake), Box::new(Fixed(free)), never_launch)
    }

    fn fake(
        size: Option<u64>,
        verified: Result<(), Unavailable>,
    ) -> (Fake, Arc<std::sync::atomic::AtomicUsize>) {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        (
            Fake {
                size,
                verified,
                asked: Arc::clone(&asked),
            },
            asked,
        )
    }

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn a_budget_refusal_from_the_runner_keeps_its_numbers() {
        assert_eq!(
            from_runner(&RunnerError::Budget {
                needed_bytes: 3 * GIB,
                available_bytes: Some(GIB),
            }),
            AiError::Memory(Some(MemoryShortfall {
                needed_bytes: 3 * GIB,
                available_bytes: Some(GIB),
            }))
        );
        assert_eq!(
            from_runner(&RunnerError::Budget {
                needed_bytes: 3 * GIB,
                available_bytes: None,
            }),
            AiError::Memory(Some(MemoryShortfall {
                needed_bytes: 3 * GIB,
                available_bytes: None,
            }))
        );
    }

    #[test]
    fn no_model_no_memory_or_a_bad_model_refuse_before_anything_starts() {
        let request = || summary(vec![page(0, "FAKE text")], "en");
        let (none, _) = fake(None, Err(Unavailable::NotInstalled));
        assert_eq!(
            runtime(none, Some(64 * GIB)).summarize(request(), Box::new(|_| ())),
            Err(AiError::NotInstalled)
        );
        // Too little memory: the model is not even verified (no copy of it is made).
        let (small, asked) = fake(Some(4 * GIB), Ok(()));
        assert_eq!(
            runtime(small, Some(GIB)).summarize(request(), Box::new(|_| ())),
            Err(AiError::Memory(Some(MemoryShortfall {
                needed_bytes: needed_bytes(4 * GIB),
                available_bytes: Some(GIB),
            })))
        );
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
        let (unknown, _) = fake(Some(GIB), Ok(()));
        assert_eq!(
            runtime(unknown, None).summarize(request(), Box::new(|_| ())),
            Err(AiError::Memory(Some(MemoryShortfall {
                needed_bytes: needed_bytes(GIB),
                available_bytes: None,
            })))
        );
        for (reason, error) in [
            (Unavailable::Damaged, AiError::Damaged),
            (Unavailable::Busy, AiError::Busy),
            (Unavailable::NotInstalled, AiError::NotInstalled),
            (Unavailable::Memory, AiError::Memory(None)),
            (Unavailable::Storage, AiError::Storage),
            (Unavailable::Unsupported, AiError::Failed),
        ] {
            let (bad, asked) = fake(Some(GIB), Err(reason));
            assert_eq!(
                runtime(bad, Some(64 * GIB)).summarize(request(), Box::new(|_| ())),
                Err(error)
            );
            assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        }
        // An invalid request is refused before any of it.
        let (never, asked) = fake(Some(GIB), Ok(()));
        assert_eq!(
            runtime(never, Some(64 * GIB)).summarize(summary(vec![], "en"), Box::new(|_| ())),
            Err(AiError::Failed)
        );
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn a_refused_run_names_no_model_for_the_vault_to_keep_an_answer_under() {
        let (bad, _) = fake(Some(GIB), Err(Unavailable::Damaged));
        let runtime = runtime(bad, Some(64 * GIB));
        assert_eq!(runtime.answered_model(), None);
        assert!(runtime
            .summarize(summary(vec![page(0, "FAKE text")], "en"), Box::new(|_| ()))
            .is_err());
        assert_eq!(runtime.answered_model(), None);
    }

    /// A load check as the command makes one: the claim first, then the check.
    fn check(runtime: &ModelRuntime) -> LoadCheck {
        runtime
            .load_check_claim()
            .map_or(LoadCheck::Skipped, |claim| runtime.check_load(claim))
    }

    #[test]
    fn a_load_check_says_why_a_model_cannot_start_here_or_not_now() {
        // A start the app cannot build: this computer cannot run it.
        let (source, asked) = fake(Some(GIB), Ok(()));
        assert_eq!(
            check(&runtime(source, Some(64 * GIB))),
            LoadCheck::CannotRun
        );
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Too little free memory: not even verified, and no figure is given.
        let (source, asked) = fake(Some(4 * GIB), Ok(()));
        assert_eq!(check(&runtime(source, Some(GIB))), LoadCheck::Memory);
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
        for (reason, outcome) in [
            (Unavailable::Damaged, LoadCheck::Damaged),
            (Unavailable::Unsupported, LoadCheck::CannotRun),
            (Unavailable::Memory, LoadCheck::Memory),
            (Unavailable::Busy, LoadCheck::Skipped),
            (Unavailable::Storage, LoadCheck::Skipped),
            (Unavailable::NotInstalled, LoadCheck::Skipped),
        ] {
            let (source, _) = fake(Some(GIB), Err(reason));
            assert_eq!(
                check(&runtime(source, Some(64 * GIB))),
                outcome,
                "{reason:?}"
            );
        }
    }

    #[test]
    fn a_load_check_loads_nothing_while_an_answer_is_asked_and_never_ends_it() {
        let (source, asked) = fake(Some(GIB), Ok(()));
        let runtime = runtime(source, Some(64 * GIB));
        let answer = runtime.reserve_answer();
        assert_eq!(check(&runtime), LoadCheck::Skipped);
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(runtime.runner.is_current(answer));
        // Once that answer has ended (here, refused at its start), a check loads again.
        assert_eq!(
            runtime.summarize_for(
                answer,
                summary(vec![page(0, "FAKE text")], "en"),
                Box::new(|_| ()),
                &mut |_, _| (),
            ),
            Err(AiError::Failed)
        );
        assert_eq!(check(&runtime), LoadCheck::CannotRun);
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2);
        // A lock between the claim and the check ends the check: nothing is loaded.
        let claim = runtime.load_check_claim().unwrap();
        runtime.cancel();
        assert_eq!(runtime.check_load(claim), LoadCheck::Skipped);
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2);
        // An answer that never ran because the vault locked holds nothing back either.
        let _never_run = runtime.reserve_answer();
        runtime.cancel();
        assert_eq!(check(&runtime), LoadCheck::CannotRun);
    }

    #[test]
    fn the_load_check_outcomes_have_the_shape_the_settings_read() {
        for (outcome, word) in [
            (LoadCheck::Ready, "ready"),
            (LoadCheck::CannotRun, "cannotRun"),
            (LoadCheck::Memory, "memory"),
            (LoadCheck::Damaged, "damaged"),
            (LoadCheck::Skipped, "skipped"),
        ] {
            assert_eq!(serde_json::to_value(outcome).unwrap(), word);
        }
    }

    /// The fake model of `local_runner`'s tests, through the Python on the test machine: it
    /// greets as the helper does, unsandboxed, and any hello is accepted.
    #[cfg(unix)]
    mod with_the_fake_model {
        use super::*;
        use crate::local_runner::RunnerStatus;
        use std::sync::atomic::Ordering::SeqCst;

        fn fake_model(args: &[&str], start_timeout: Duration) -> RunnerConfig {
            let path = std::env::var_os("PATH").expect("PATH");
            let python3 = std::env::split_paths(&path)
                .map(|dir| dir.join("python3"))
                .find(|candidate| candidate.is_file())
                .expect("python3 on PATH");
            let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/local-runner/fake-model.py");
            let mut all = vec![script.into_os_string()];
            all.extend(args.iter().map(std::ffi::OsString::from));
            RunnerConfig {
                command: python3,
                args: all,
                needed_bytes: 0,
                start_timeout,
                answer_limit: crate::local_runner::AnswerLimit::fixed(Duration::from_secs(10)),
                memory_limit_bytes: None,
                expected_model: None,
                model_file: None,
                sandboxed: false,
                generation_threads: None,
            }
        }

        fn greets(_: &Verified) -> Result<RunnerConfig, AiError> {
            Ok(fake_model(&[], Duration::from_secs(10)))
        }

        fn never_greets(_: &Verified) -> Result<RunnerConfig, AiError> {
            Ok(fake_model(&["--mute"], Duration::from_secs(1)))
        }

        fn greets_late(_: &Verified) -> Result<RunnerConfig, AiError> {
            Ok(fake_model(&["--greet-after", "2"], Duration::from_secs(10)))
        }

        fn answers_slowly(_: &Verified) -> Result<RunnerConfig, AiError> {
            Ok(fake_model(&["--slow", "2"], Duration::from_secs(10)))
        }

        fn with(
            launch: fn(&Verified) -> Result<RunnerConfig, AiError>,
        ) -> (ModelRuntime, Arc<std::sync::atomic::AtomicUsize>) {
            let (source, asked) = fake(Some(GIB), Ok(()));
            (
                ModelRuntime::new(Box::new(source), Box::new(Fixed(Some(64 * GIB))), launch),
                asked,
            )
        }

        #[test]
        fn a_load_check_starts_the_model_once_and_stops_it_again() {
            let (runtime, asked) = with(greets);
            assert_eq!(check(&runtime), LoadCheck::Ready);
            assert_eq!(asked.load(SeqCst), 1);
            assert!(!runtime.runner.is_running());
            assert!(matches!(
                runtime.runner.status(),
                RunnerStatus::Installed { .. }
            ));
        }

        #[test]
        fn an_answer_asked_while_the_check_loads_ends_the_check_and_loads_once_itself() {
            let (runtime, asked) = with(greets_late);
            let runtime = Arc::new(runtime);
            let claim = runtime.load_check_claim().unwrap();
            let checker = {
                let runtime = Arc::clone(&runtime);
                std::thread::spawn(move || runtime.check_load(claim))
            };
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !matches!(runtime.runner.status(), RunnerStatus::Starting) {
                assert!(std::time::Instant::now() < deadline, "never loading");
                std::thread::sleep(Duration::from_millis(20));
            }
            let answer = runtime.reserve_answer();
            assert_eq!(checker.join().unwrap(), LoadCheck::Skipped);
            // Nothing is left from the check, and the answer's claim stands.
            assert!(!runtime.runner.is_running());
            assert!(runtime.runner.is_current(answer));
            assert_eq!(asked.load(SeqCst), 1);
            // The answer loads the model once, itself.
            assert!(runtime
                .summarize_for(
                    answer,
                    summary(vec![page(0, "FAKE text. The FAKE clinic phoned.")], "en"),
                    Box::new(|_| ()),
                    &mut |_, _| (),
                )
                .is_ok());
            assert_eq!(asked.load(SeqCst), 2);
            assert!(runtime.runner.is_running());
            runtime.stop();
        }

        #[test]
        fn an_answer_asked_after_the_hello_and_before_the_stop_keeps_the_model() {
            let (runtime, asked) = with(greets);
            let claim = runtime.load_check_claim().unwrap();
            let mut answer = None;
            assert_eq!(
                runtime.check_load_with(claim, || answer = Some(runtime.reserve_answer())),
                LoadCheck::Ready
            );
            let answer = answer.unwrap();
            assert!(runtime.runner.is_running());
            assert!(runtime.runner.is_current(answer));
            // The answer uses the model the check loaded: no second load.
            assert!(runtime
                .summarize_for(
                    answer,
                    summary(vec![page(0, "FAKE text. The FAKE clinic phoned.")], "en"),
                    Box::new(|_| ()),
                    &mut |_, _| (),
                )
                .is_ok());
            assert_eq!(asked.load(SeqCst), 1);
            runtime.stop();
        }

        #[test]
        fn a_model_that_never_greets_within_the_start_limit_cannot_run_here() {
            let (runtime, _) = with(never_greets);
            assert_eq!(check(&runtime), LoadCheck::CannotRun);
            assert!(!runtime.runner.is_running());
        }

        #[test]
        fn a_load_check_while_an_answer_is_written_loads_nothing_and_keeps_its_model() {
            let (runtime, asked) = with(answers_slowly);
            let runtime = Arc::new(runtime);
            let prior_check = runtime.load_check_claim().unwrap();
            let ticket = runtime.reserve_answer();
            let writer = {
                let runtime = Arc::clone(&runtime);
                std::thread::spawn(move || {
                    runtime.summarize_for(
                        ticket,
                        summary(vec![page(0, "FAKE text. The FAKE clinic phoned.")], "en"),
                        Box::new(|_| ()),
                        &mut |_, _| (),
                    )
                })
            };
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !matches!(runtime.runner.status(), RunnerStatus::Working { .. }) {
                assert!(std::time::Instant::now() < deadline, "never answering");
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(runtime.check_load(prior_check), LoadCheck::Skipped);
            assert_eq!(check(&runtime), LoadCheck::Skipped);
            assert!(writer.join().unwrap().is_ok());
            // One load, the answer's; its model stays loaded, as before.
            assert_eq!(asked.load(SeqCst), 1);
            assert!(runtime.runner.is_running());
            // A check now finds it loaded: it runs here, and it stays.
            assert_eq!(check(&runtime), LoadCheck::Ready);
            assert!(runtime.runner.is_running());
            assert_eq!(asked.load(SeqCst), 1);
            runtime.stop();
        }

        fn explain_request(term: &str, lang: &str) -> ExplainRequest {
            ExplainRequest {
                term: term.to_owned(),
                context: "The FAKE clinic heard a FAKE murmur.".to_owned(),
                lang: lang.to_owned(),
                record_id: None,
            }
        }

        #[test]
        fn an_explain_starts_the_model_asks_it_the_trimmed_term_and_names_it_as_the_answer() {
            let (runtime, asked) = with(greets);
            let ticket = runtime.reserve_answer();
            let told = Arc::new(Mutex::new(None));
            let limit = Arc::clone(&told);
            let result = runtime
                .explain_for(
                    ticket,
                    explain_request("  FAKE murmur  ", "en"),
                    Box::new(move |given| *limit.lock().unwrap() = Some(given)),
                )
                .unwrap();
            assert_eq!(result.text, "FAKE: FAKE murmur means something plain.");
            assert_eq!(result.model.name, "FAKE model");
            assert_eq!(runtime.answered_model(), Some(result.model));
            assert_eq!(asked.load(SeqCst), 1);
            // The watch is told the answer's own limit when the request is written.
            assert_eq!(*told.lock().unwrap(), Some(Duration::from_secs(10)));
            runtime.stop();
        }

        #[test]
        fn an_explain_the_reader_could_not_have_asked_starts_nothing() {
            let (runtime, asked) = with(greets);
            for request in [
                explain_request("   ", "en"),
                explain_request("FAKE murmur", "xx"),
            ] {
                let ticket = runtime.reserve_answer();
                assert_eq!(
                    runtime.explain_for(ticket, request, Box::new(|_| ())).err(),
                    Some(AiError::Failed)
                );
            }
            assert_eq!(asked.load(SeqCst), 0);
            assert!(!runtime.runner.is_running());
            assert_eq!(runtime.answered_model(), None);
        }

        #[test]
        fn a_speed_check_runs_on_the_model_but_fails_when_the_helper_reports_no_counts() {
            let (runtime, asked) = with(greets);
            let ticket = runtime.reserve_answer();
            assert_eq!(
                runtime.speed_check_for(ticket, Box::new(|_| ())).err(),
                Some(AiError::Failed)
            );
            // It did ask the model (the fake one answers without counts), and a speed check is
            // never an answer the vault could keep.
            assert_eq!(asked.load(SeqCst), 1);
            assert!(runtime.runner.is_running());
            assert_eq!(runtime.answered_model(), None);
            runtime.stop();
        }
    }

    #[test]
    fn without_an_installed_model_the_apps_source_has_none() {
        assert_eq!(NoModel.installed_size(), None);
        assert!(matches!(NoModel.verified(), Err(Unavailable::NotInstalled)));
    }

    /// A memfd holding a FAKE model, with `seals` added.
    #[cfg(target_os = "linux")]
    fn memfd_sealed_with(seals: libc::c_int) -> std::fs::File {
        use std::io::Write as _;
        use std::os::fd::{AsRawFd as _, FromRawFd as _};
        // SAFETY: a NUL-terminated name and known flags.
        let fd = unsafe {
            libc::memfd_create(
                c"FAKE-model".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            )
        };
        assert!(fd >= 0);
        // SAFETY: `fd` is fresh and held by nothing else.
        let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
        file.write_all(b"GGUF FAKE weights").unwrap();
        // SAFETY: F_ADD_SEALS on the descriptor this test owns.
        assert_eq!(
            unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) },
            0
        );
        file
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_sealed_model_goes_to_the_sandboxed_helper_by_descriptor_with_its_limits() {
        let all = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
        // Control: one seal short is not sealed.
        assert!(!sealed(&memfd_sealed_with(all & !libc::F_SEAL_SHRINK)));
        let info = ModelInfo {
            name: "FAKE model".to_owned(),
            sha256: "cd".repeat(32),
        };
        let verified = Verified {
            file: memfd_sealed_with(all),
            path: PathBuf::from("/FAKE/model.gguf"),
            info: info.clone(),
            size_bytes: 3 * GIB,
            chat_format: model_helper::ChatFormat::Builtin,
            card: None,
        };
        let executable = PathBuf::from("/FAKE/mycarlos-helper");
        let config = launch_at(executable.clone(), &verified).unwrap();
        assert_eq!(config.command, executable);
        assert!(config.sandboxed);
        assert_eq!(config.expected_model, Some(info));
        assert_eq!(
            config.needed_bytes,
            needed_after_verifying_for(3 * GIB, None)
        );
        assert_eq!(config.memory_limit_bytes, Some(limit_for(3 * GIB, None)));
        assert_eq!(config.start_timeout, START_TIMEOUT);
        assert_eq!(config.generation_threads, Some(threads()));
        let args: Vec<String> = config
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let fd = model_helper::MODEL_FD.to_string();
        let sha256 = "cd".repeat(32);
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--model-fd", fd.as_str()]));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--sha256", sha256.as_str()]));
        assert!(!args.iter().any(|arg| arg == "--model-path"));
        // The helper is handed the very memfd, still sealed.
        assert!(sealed(config.model_file.as_deref().unwrap()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_fully_sealed_memfd_is_handed_to_the_helper() {
        assert!(!sealed(&tempfile::tempfile().unwrap()));
        let verified = Verified {
            file: tempfile::tempfile().unwrap(),
            path: PathBuf::from("/FAKE/model.gguf"),
            info: ModelInfo {
                name: "FAKE model".to_owned(),
                sha256: "ab".repeat(32),
            },
            size_bytes: 1024,
            chat_format: model_helper::ChatFormat::Builtin,
            card: None,
        };
        assert_eq!(helper_launch(&verified).err(), Some(AiError::Damaged));
    }
}

/// For tests/model_helper.rs only (test builds with the `ai-helper-stub` feature): the real
/// runner and launcher, started on the stub helper at `executable`, so that CI drives the
/// sandbox, cancel, lock and timeouts without a model. No command reaches it.
#[doc(hidden)]
#[cfg(all(feature = "ai-helper-stub", any(target_os = "linux", windows)))]
pub mod testing {
    use super::engine_testing::words;
    use super::*;

    /// Plenty of memory, whatever the computer: the stub needs little.
    struct Plenty;

    impl MemoryProbe for Plenty {
        fn available_bytes(&self) -> Option<u64> {
            Some(u64::MAX)
        }
    }

    /// The stub, started through the app's launcher, sandboxed as the model helper is.
    pub struct StubRunner {
        runner: Arc<Runner>,
    }

    impl StubRunner {
        /// The stub at `executable`, answering after `delay_ms`. `expected_sha256`: the hash a
        /// start expects in the hello, as a production start expects the verified model's;
        /// `None` expects the stub's own (all zeros).
        pub fn new(
            executable: &std::path::Path,
            delay_ms: u64,
            answer_timeout: Duration,
            expected_sha256: Option<&str>,
        ) -> Self {
            let config = RunnerConfig {
                command: executable.to_owned(),
                args: vec![
                    model_helper::HELPER_ARG.into(),
                    model_helper::STUB_ARG.into(),
                    delay_ms.to_string().into(),
                ],
                needed_bytes: 0,
                start_timeout: Duration::from_secs(30),
                answer_limit: crate::local_runner::AnswerLimit::fixed(answer_timeout),
                memory_limit_bytes: Some(1024 * 1024 * 1024),
                expected_model: Some(ModelInfo {
                    name: model_helper::STUB_NAME.to_owned(),
                    sha256: expected_sha256.map_or_else(|| "0".repeat(64), str::to_owned),
                }),
                model_file: None,
                sandboxed: true,
                generation_threads: None,
            };
            Self {
                runner: Arc::new(Runner::new(config)),
            }
        }

        /// Starts it: the name it greeted with, or why not.
        pub fn start(&self) -> Result<String, String> {
            self.runner
                .start(&Plenty)
                .map(|model| model.name)
                .map_err(|error| words(&error))
        }

        /// A summary of `pages` (index, text): its sentences (text, quote) and the last page.
        pub fn summarize(
            &self,
            pages: &[(u32, &str)],
        ) -> Result<(Vec<(String, String)>, u32), String> {
            let request = SummaryRequest {
                lang: "en".to_owned(),
                pages: pages
                    .iter()
                    .map(|(index, text)| Page {
                        index: *index,
                        text: (*text).to_owned(),
                    })
                    .collect(),
                max_sentences: model_helper::MAX_SENTENCES,
            };
            self.runner
                .summarize(self.runner.ticket(), &request)
                .map(|summary| {
                    (
                        summary
                            .sentences
                            .into_iter()
                            .map(|sentence| (sentence.text, sentence.quote))
                            .collect(),
                        summary.last_page,
                    )
                })
                .map_err(|error| words(&error))
        }

        pub fn explain(&self, term: &str) -> Result<String, String> {
            self.runner
                .explain(self.runner.ticket(), term, "FAKE sentence.", "en")
                .map(|(text, _)| text)
                .map_err(|error| words(&error))
        }

        /// What the sandbox lets the stub do (`model_helper::confine::probe`).
        pub fn probe(&self, what: &str) -> Result<String, String> {
            self.runner
                .probe(self.runner.ticket(), what)
                .map_err(|error| words(&error))
        }

        /// Ends the request in flight, as a closing reader does.
        pub fn cancel(&self) {
            self.runner.cancel_all();
        }

        /// Stops it as a lock does: installed as the app's runner, then the lock hook.
        pub fn lock(&self) {
            local_runner::install(Arc::clone(&self.runner));
            local_runner::on_lock();
            local_runner::uninstall();
        }

        pub fn is_running(&self) -> bool {
            self.runner.is_running()
        }

        pub fn stop(&self) {
            self.runner.stop();
        }
    }
}

/// For tests/model_engine.rs only: the app's own helper start (`helper_launch`) on a model file a
/// test wrote, handed over as `local_model` hands one over, so that CI runs the real engine in
/// its sandbox on each desktop system. No command reaches it.
#[doc(hidden)]
#[cfg(any(target_os = "linux", windows))]
pub mod engine_testing {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};

    /// A runner failure as these tests read it: its kind and, for the kinds that carry words, the
    /// words (an assertion on "ended before its hello" needs them). Test support over FAKE documents
    /// only: in the app these words never leave the runner, which is why `Debug` of `RunnerError`
    /// prints just its name in a release build, and this function must not move into app code.
    pub(super) fn words(error: &RunnerError) -> String {
        match error {
            RunnerError::Start(words)
            | RunnerError::Protocol(words)
            | RunnerError::Model(words) => {
                format!("{}: {words}", error.code())
            }
            RunnerError::Budget {
                needed_bytes,
                available_bytes,
            } => format!("budget: needed {needed_bytes}, available {available_bytes:?}"),
            other => other.code().to_owned(),
        }
    }

    struct Plenty;

    impl MemoryProbe for Plenty {
        fn available_bytes(&self) -> Option<u64> {
            Some(u64::MAX)
        }
    }

    pub struct ModelRunner {
        runner: Arc<Runner>,
        /// Original model quotes rejected before post-steps, for diagnostics;
        /// final measured sentences separately report their current source location.
        unlocated: std::sync::Mutex<Vec<String>>,
        /// The model file's SHA-256 as it was handed over, and its size.
        model_sha256: String,
        model_bytes: u64,
    }

    /// A summary with what a measurement needs (the evaluation run in tests/model_engine.rs).
    #[derive(Debug, Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Measured {
        pub sentences: Vec<MeasuredSentence>,
        /// The index of the last page read, and whether only its start fitted.
        pub last_page: u32,
        pub last_page_cut: bool,
        /// The document's last page, read after a gap.
        pub tail_page: Option<u32>,
        /// The answer's `Stats` as the helper reports them: counts and times, never words.
        pub stats: Option<serde_json::Value>,
        /// The time limit the runner gave this answer.
        pub answer_limit_ms: u64,
        /// K17: the post-step's name, and every sentence it rewrote (before and after).
        pub post_step: &'static str,
        pub rewrites: Vec<MeasuredRewrite>,
        /// K19: the glossary's name, and every sentence it explained (before and after).
        pub glossary: &'static str,
        pub explained: Vec<MeasuredExplained>,
        /// K20: the safety checks' name, and every fallback (before: none when a quote was added).
        pub safety: &'static str,
        pub fallbacks: Vec<MeasuredFallback>,
        /// The unsourced absence-shaped sentences dropped before the post-steps (before: the
        /// words; index: where the model wrote it).
        pub dropped: Vec<MeasuredFallback>,
        /// The helper's answer as it came back, before any step of the app: with it a later run
        /// applies the steps again without the model (`ModelRunner::finish_measured`). It is the
        /// model's own words over a FAKE document, kept in the run's record like the sentences.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub raw_answer: Option<serde_json::Value>,
    }

    /// K20: one fallback of the safety checks (`safety`).
    #[derive(Debug, Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct MeasuredFallback {
        pub check: &'static str,
        pub index: usize,
        pub before: Option<String>,
        pub after: String,
    }

    /// K19: one sentence the glossary step explained (`glossary`).
    #[derive(Debug, Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct MeasuredExplained {
        pub index: usize,
        pub before: String,
        pub after: String,
        pub terms: Vec<String>,
    }

    /// K17: one sentence the post-step rewrote (`addressee`): its place, the rewrite's kind, and
    /// the words before and after.
    #[derive(Debug, Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct MeasuredRewrite {
        pub index: usize,
        pub kind: &'static str,
        pub before: String,
        pub after: String,
    }

    /// One summary sentence: its words, the quote the model wrote, and whether that quote was
    /// found in the pages read (the app shows "No source found" when it was not).
    #[derive(Debug, Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct MeasuredSentence {
        pub text: String,
        pub quote: String,
        pub located: bool,
    }

    /// What a summary is made under in this build, for telling measurements apart: the system
    /// text, the summary request and grammar for `lang`, the caps, and a SHA-256 over all of them.
    pub fn summary_build(lang: &str) -> Result<serde_json::Value, String> {
        let language =
            model_helper::language_name(lang).ok_or_else(|| format!("unknown language {lang}"))?;
        let prompt = model_helper::summary_prompt(language, model_helper::MAX_SENTENCES);
        let grammar = model_helper::summary_grammar(model_helper::MAX_SENTENCES);
        let caps = serde_json::json!({
            "maxSentences": model_helper::MAX_SENTENCES,
            "summaryTokens": model_helper::SUMMARY_TOKENS,
            "contextTokens": model_helper::CONTEXT_TOKENS,
            "maxTextChars": model_helper::MAX_TEXT_CHARS,
            "maxQuoteChars": model_helper::MAX_QUOTE_CHARS,
        });
        let caps_text = caps.to_string();
        let system = model_helper::summary_system_prompt();
        let mut hash = Sha256::new();
        for part in [system.as_str(), &prompt, &grammar, &caps_text] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        Ok(serde_json::json!({
            "fingerprint": format!("{:x}", hash.finalize()),
            "systemPrompt": system,
            "summaryPrompt": prompt,
            "grammar": grammar,
            "caps": caps,
        }))
    }

    /// What the generation runs on, for telling measurements apart where the build fingerprint
    /// (prompt, grammar, caps) says nothing: the llama.cpp binding's version as Cargo.lock pins it,
    /// and llama.cpp's own system information (CPU features and backends) as this machine reports it.
    /// A different CPU feature set can change greedy tokens, so a recorded answer is reused only when
    /// this is equal (`tests/model_engine.rs`). Not part of the fingerprint: that would change it
    /// for every machine and every old record.
    #[cfg(any(target_os = "linux", windows))]
    pub fn engine_info() -> serde_json::Value {
        let version = include_str!("../Cargo.lock")
            .split("[[package]]")
            .find(|block| block.trim_start().starts_with("name = \"llama-cpp-2\""))
            .and_then(|block| {
                block
                    .lines()
                    .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
            })
            .map(str::to_owned);
        // SAFETY: llama.cpp returns a NUL-terminated string it owns for the life of the process.
        let system =
            unsafe { std::ffi::CStr::from_ptr(llama_cpp_sys_2::llama_print_system_info()) }
                .to_string_lossy()
                .into_owned();
        serde_json::json!({ "llamaCpp2": version, "system": system })
    }

    impl ModelRunner {
        /// Starts the helper at `executable` on the model at `path`: on Linux copied into a
        /// sealed memfd as it is hashed, on Windows held open with writers denied (the file must
        /// be readable by AppContainers). The reason, when it does not start.
        pub fn start(executable: &std::path::Path, path: &std::path::Path) -> Result<Self, String> {
            Self::start_with(executable, path, "builtin")
        }

        /// As [`Self::start`], with the model's chat format by its word (`builtin`, `gemma4`).
        pub fn start_with(
            executable: &std::path::Path,
            path: &std::path::Path,
            chat_format: &str,
        ) -> Result<Self, String> {
            let chat_format = match chat_format {
                "builtin" => model_helper::ChatFormat::Builtin,
                "gemma4" => model_helper::ChatFormat::Gemma4,
                other => return Err(format!("unknown chat format {other}")),
            };
            let (file, sha256, size_bytes) = handed_over(path)?;
            let model_sha256 = sha256.clone();
            let verified = Verified {
                file,
                path: path.to_owned(),
                info: ModelInfo {
                    name: "FAKE test model".to_owned(),
                    sha256,
                },
                size_bytes,
                chat_format,
                card: None,
            };
            let config = launch_at(executable.to_owned(), &verified)
                .map_err(|failure| format!("{failure:?}"))?;
            // The runner keeps no model file of its own: this one start hands the sealed copy
            // over and lets it go once the helper has greeted, as the app does. So a test holds
            // the model once, in the helper, not twice (Linux: a 3 GB memfd beside the weights).
            let runner = Arc::new(Runner::new(RunnerConfig {
                model_file: None,
                ..config.clone()
            }));
            runner
                .start_with(&Plenty, move || Ok(config))
                .map_err(|error| words(&error))?;
            Ok(Self {
                runner,
                unlocated: std::sync::Mutex::default(),
                model_sha256,
                model_bytes: size_bytes,
            })
        }

        /// The model file's SHA-256, taken while it was read for the helper, and its size.
        pub fn model_file(&self) -> (String, u64) {
            (self.model_sha256.clone(), self.model_bytes)
        }

        /// A summary of `pages` (index, text) in `lang`, as the app asks for one, with each
        /// sentence's own quote (also one that was not found), the fit, the stats and the limit.
        pub fn summarize_measured(
            &self,
            lang: &str,
            pages: &[(u32, &str)],
        ) -> Result<Measured, String> {
            let request = Self::summary_request(lang, pages);
            let answer_limit_ms = Self::answer_limit_ms(pages);
            // The two halves of `Runner::summarize`: the helper's answer, kept as it came back,
            // then the app's steps on it. The raw answer goes in the record so that a later run
            // can apply the steps again without the model (`finish_measured`).
            let (answer, model) = self
                .runner
                .ask_summary(self.runner.ticket(), &request, &mut |_| ())
                .map_err(|error| words(&error))?;
            let raw_answer = serde_json::to_value(&answer).ok();
            let summary =
                Runner::finish_summary(answer, model, &request).map_err(|error| words(&error))?;
            let stats = self
                .runner
                .last_stats()
                .and_then(|stats| serde_json::to_value(stats).ok());
            Ok(Self::measured_from(
                summary,
                answer_limit_ms,
                stats,
                raw_answer,
            ))
        }

        /// The app's steps on a raw answer recorded by an earlier run (`Measured::raw_answer`),
        /// with no helper and no model: what `summarize_measured` would have returned had the
        /// helper given that same answer. The caller decides that the earlier run is the same
        /// measurement (same model file, same build fingerprint, same pages, same language: see
        /// `tests/model_engine.rs`); the stats are the earlier run's own, kept in the answer.
        pub fn finish_measured(
            lang: &str,
            pages: &[(u32, &str)],
            raw_answer: &serde_json::Value,
            model_sha256: &str,
        ) -> Result<Measured, String> {
            let request = Self::summary_request(lang, pages);
            let answer_limit_ms = Self::answer_limit_ms(pages);
            let answer: crate::local_runner::Answer = serde_json::from_value(raw_answer.clone())
                .map_err(|error| format!("the recorded answer cannot be read: {error}"))?;
            let model = ModelInfo {
                name: "FAKE test model".to_owned(),
                sha256: model_sha256.to_owned(),
            };
            let summary =
                Runner::finish_summary(answer, model, &request).map_err(|error| words(&error))?;
            let stats = summary
                .stats
                .and_then(|stats| serde_json::to_value(stats).ok());
            Ok(Self::measured_from(
                summary,
                answer_limit_ms,
                stats,
                Some(raw_answer.clone()),
            ))
        }

        /// The request the app builds for a summary of `pages` in `lang`.
        fn summary_request(lang: &str, pages: &[(u32, &str)]) -> SummaryRequest {
            SummaryRequest {
                lang: lang.to_owned(),
                pages: pages
                    .iter()
                    .map(|(index, text)| Page {
                        index: *index,
                        text: (*text).to_owned(),
                    })
                    .collect(),
                max_sentences: model_helper::MAX_SENTENCES,
            }
        }

        /// The time limit the runner gives a summary of `pages`.
        fn answer_limit_ms(pages: &[(u32, &str)]) -> u64 {
            let text_bytes = pages.iter().map(|(_, text)| text.len()).sum();
            let (prompt, answer) = crate::local_runner::summary_request_size(text_bytes);
            ANSWER_LIMIT.for_request(prompt, answer).as_millis() as u64
        }

        /// What a measurement keeps of a finished summary.
        fn measured_from(
            summary: crate::local_runner::Summary,
            answer_limit_ms: u64,
            stats: Option<serde_json::Value>,
            raw_answer: Option<serde_json::Value>,
        ) -> Measured {
            let fallbacks = summary
                .fallbacks
                .into_iter()
                .map(|f| MeasuredFallback {
                    check: f.check,
                    index: f.index,
                    before: f.before,
                    after: f.after,
                })
                .collect();
            let dropped = summary
                .dropped
                .into_iter()
                .map(|f| MeasuredFallback {
                    check: f.check,
                    index: f.index,
                    before: f.before,
                    after: f.after,
                })
                .collect();
            let explained = summary
                .explained
                .into_iter()
                .map(|e| MeasuredExplained {
                    index: e.index,
                    before: e.before,
                    after: e.after,
                    terms: e.terms,
                })
                .collect();
            let rewrites = summary
                .rewrites
                .into_iter()
                .map(|rewrite| MeasuredRewrite {
                    index: rewrite.index,
                    kind: rewrite.kind.name(),
                    before: rewrite.before,
                    after: rewrite.after,
                })
                .collect();
            // Post-steps can repair an unfound model quote. Original missing quotes stay
            // keyed to their sentence, so a repair cannot shift the next sentence's quote.
            let missing = summary.unlocated_quotes;
            let sentences = summary
                .sentences
                .into_iter()
                .enumerate()
                .map(|(index, sentence)| {
                    let (quote, located) = missing.for_measurement(index, sentence.quote);
                    MeasuredSentence {
                        text: sentence.text,
                        quote,
                        located,
                    }
                })
                .collect();
            Measured {
                sentences,
                last_page: summary.last_page,
                last_page_cut: summary.last_page_cut,
                tail_page: summary.tail_page,
                stats,
                answer_limit_ms,
                post_step: crate::addressee::NAME,
                rewrites,
                glossary: crate::glossary::NAME,
                explained,
                safety: crate::safety::NAME,
                fallbacks,
                dropped,
                raw_answer,
            }
        }

        /// What the helper said it found in the model file (model limits), as JSON, and why
        /// the app did not keep it, when it did not.
        pub fn card(&self) -> Option<(serde_json::Value, Option<String>)> {
            self.runner.last_card().map(|(card, rejected)| {
                (
                    serde_json::to_value(card).unwrap_or_default(),
                    rejected.map(|why| format!("{why:?}")),
                )
            })
        }

        /// A summary of `pages` (index, text) in `lang`: sentences (text, quote), last page.
        pub fn summarize(
            &self,
            lang: &str,
            pages: &[(u32, &str)],
        ) -> Result<(Vec<(String, String)>, u32), String> {
            let request = SummaryRequest {
                lang: lang.to_owned(),
                pages: pages
                    .iter()
                    .map(|(index, text)| Page {
                        index: *index,
                        text: (*text).to_owned(),
                    })
                    .collect(),
                max_sentences: model_helper::MAX_SENTENCES,
            };
            self.runner
                .summarize(self.runner.ticket(), &request)
                .map(|summary| {
                    *self.unlocated.lock().unwrap() = summary.unlocated_quotes.into_quotes();
                    (
                        summary
                            .sentences
                            .into_iter()
                            .map(|sentence| (sentence.text, sentence.quote))
                            .collect(),
                        summary.last_page,
                    )
                })
                .map_err(|error| words(&error))
        }

        /// Original rejected model quotes, including any source later repaired.
        pub fn last_unlocated(&self) -> Vec<String> {
            self.unlocated.lock().unwrap().clone()
        }

        /// How the last answer was made: prompt and answer tokens, and their times.
        /// The last card the helper sent, as text (and why it was not kept, when it was not), for
        /// measuring by hand.
        pub fn last_card(&self) -> String {
            format!("{:?}", self.runner.last_card())
        }

        pub fn last_stats(&self) -> String {
            self.runner.last_stats().map_or_else(
                || "no stats".to_owned(),
                |s| {
                    format!(
                        "prompt {} tokens {:.1} s on {} threads (prefix {} tokens, {}, {} bytes), \
                         answer {} tokens {:.1} s{} on {} threads, {} grammar scans",
                        s.prompt_tokens,
                        s.prompt_ms as f64 / 1000.0,
                        s.batch_threads,
                        s.prefix_len,
                        if s.cache_hit { "put back" } else { "read" },
                        s.snapshot_bytes,
                        s.answer_tokens,
                        s.answer_ms as f64 / 1000.0,
                        if s.capped { " (capped)" } else { "" },
                        s.threads,
                        s.grammar_scans
                    )
                },
            )
        }

        /// The last answer's instruction prefix: its length in tokens, whether its state was put
        /// back rather than read, and the size of that kept state.
        pub fn last_prefix(&self) -> Option<(u32, bool, u64)> {
            self.runner
                .last_stats()
                .map(|stats| (stats.prefix_len, stats.cache_hit, stats.snapshot_bytes))
        }

        /// The hash of the token ids the last answer was written in (see `Stats::answer_hash`).
        pub fn last_answer_hash(&self) -> Option<u64> {
            self.runner.last_stats().map(|stats| stats.answer_hash)
        }

        /// The threads the last answer was written on, and its prompt read on.
        pub fn last_threads(&self) -> Option<(u32, u32)> {
            self.runner
                .last_stats()
                .map(|stats| (stats.threads, stats.batch_threads))
        }

        /// Answers are written on `threads` threads from now on, whatever the computer's load;
        /// `None` goes back to the app's own number.
        pub fn override_threads(&self, threads: Option<u32>) {
            self.runner.override_threads(threads);
        }

        /// What `term` means in `context`, in `lang`.
        pub fn explain(&self, lang: &str, term: &str, context: &str) -> Result<String, String> {
            self.runner
                .explain(self.runner.ticket(), term, context, lang)
                .map(|(text, _)| text)
                .map_err(|error| words(&error))
        }

        pub fn stop(&self) {
            self.runner.stop();
        }
    }

    /// The file read once and hashed as it is read: the handle the helper gets (Linux: a sealed
    /// memfd written in the same pass), its SHA-256 and its size.
    fn handed_over(path: &std::path::Path) -> Result<(std::fs::File, String, u64), String> {
        let text = |error: std::io::Error| error.to_string();
        let mut source = std::fs::File::open(path).map_err(text)?;
        let mut copy = copy_for_helper()?;
        let mut hash = Sha256::new();
        let mut size = 0u64;
        let mut buffer = vec![0u8; 1 << 20];
        loop {
            let read = source.read(&mut buffer).map_err(text)?;
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
            size += read as u64;
            if let Some(copy) = copy.as_mut() {
                copy.write_all(&buffer[..read]).map_err(text)?;
            }
        }
        let file = match copy {
            Some(copy) => seal(copy)?,
            None => held_open(path)?,
        };
        Ok((file, format!("{:x}", hash.finalize()), size))
    }

    /// Linux: the memfd the bytes are copied into.
    #[cfg(target_os = "linux")]
    fn copy_for_helper() -> Result<Option<std::fs::File>, String> {
        use std::os::fd::FromRawFd;
        // SAFETY: a NUL-terminated name and known flags; the descriptor, when valid, is owned by
        // the File made from it.
        let fd = unsafe {
            libc::memfd_create(
                c"mycarlos-model".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            )
        };
        if fd < 0 {
            return Err("memfd".to_owned());
        }
        // SAFETY: a fresh descriptor nobody else holds.
        Ok(Some(unsafe { std::fs::File::from_raw_fd(fd) }))
    }

    #[cfg(target_os = "linux")]
    fn seal(file: std::fs::File) -> Result<std::fs::File, String> {
        use std::os::fd::AsRawFd;
        let seals =
            libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
        // SAFETY: adds seals to a descriptor this function owns.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) } != 0 {
            return Err("seals".to_owned());
        }
        Ok(file)
    }

    #[cfg(target_os = "linux")]
    fn held_open(_path: &std::path::Path) -> Result<std::fs::File, String> {
        Err("no copy".to_owned())
    }

    /// Windows: no copy; the file itself is held.
    #[cfg(windows)]
    fn copy_for_helper() -> Result<Option<std::fs::File>, String> {
        Ok(None)
    }

    #[cfg(windows)]
    fn seal(file: std::fs::File) -> Result<std::fs::File, String> {
        Ok(file)
    }

    #[cfg(windows)]
    fn held_open(path: &std::path::Path) -> Result<std::fs::File, String> {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ: others may read it, nobody may write it while it is held.
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .map_err(|error| error.to_string())
    }
}
