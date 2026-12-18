//! The AI helper's local summary runner (#172): a model process on this
//! computer, started on first use and kept while the vault is unlocked,
//! asked one thing at a time, stopped when the vault locks and when
//! myCarlos closes.
//!
//! Model-independent: the model is whatever command [`RunnerConfig`] names,
//! as long as it speaks the line contract below. Nothing here downloads,
//! reads a model file, or opens a connection; the choice of model, its
//! download and its hash check come with the model PR. That PR's checklist,
//! in order:
//! 1. verify the model file against its published hash before the first
//!    load, and refuse an unverified file;
//! 2. name the command with an absolute path, the model's licence shown and
//!    the "Built with Llama" line if that is the model;
//! 3. set the model's thread count in its arguments, and bound it on
//!    Windows with a job object as the PDF helper is bounded (on unix the
//!    runner already starts it in its own process group, stops the whole
//!    group, and on Linux caps its data size: [`RunnerConfig::memory_limit_bytes`]);
//!    add the macOS and Windows memory probes, which until then report
//!    unknown, so the budget refuses there;
//! 4. fill [`install`] from the app state so that a lock stops the process;
//! 5. wire `ai_model_status` and the reader's actions to [`Runner`].
//!
//! The contract (JSON, one object per line, over the process's stdin and
//! stdout; a line is at most [`MAX_LINE_BYTES`], and an answer is one line,
//! never spread over several):
//! - on start, the model writes one hello line:
//!   `{"hello":"mycarlos-model/1","model":{"name":…,"sha256":…}}`;
//! - a summary request `{"id":n,"tool":"summary","lang":…,"pages":[{"index":…,
//!   "text":…},…],"maxSentences":k}` is answered by `{"id":n,"sentences":[{"text":…,
//!   "quote":…},…],"lastPage":p,"lastPageCut":c}`: at most k sentences, each part at
//!   most [`MAX_SENTENCE_CHARS`], each quote taken verbatim from the pages read; the
//!   model reads whole pages in order while they fit, and `lastPage` is the index of
//!   the last one (`lastPageCut`: only its start, when the first page alone is too
//!   long);
//! - an explain request `{"id":n,"tool":"explain","term":…,"context":…,
//!   "lang":…}` is answered by `{"id":n,"text":…}`;
//! - `{"id":n,"error":…}` says the model could not answer. Its text is cut
//!   to [`MAX_ERROR_CHARS`] and is the model's own words: shown on its own,
//!   never beside the document's text, and never written anywhere;
//! - before a summary's answer, the model may say how far it is, counts only:
//!   `{"id":n,"progress":"reading","done":d,"total":t}` (prompt tokens read of
//!   those to read) and then `{"id":n,"progress":"writing","done":d,"total":k}`
//!   (sentences closed of the request's cap). Checked strictly ([`ProgressCheck`]):
//!   exactly those keys, whole numbers, counts that only go up, reading before
//!   writing; a line that breaks this is a protocol error, as a malformed answer
//!   is. Another request's progress is ignored, as its answer would be.
//!
//! A request in flight is cancelled by the vault locking ([`on_lock`], which
//! also stops the installed runner's process) or by the reader leaving the
//! document (a newer [`Ticket`] from the same runner): the model process is
//! stopped, its partial answer discarded, nothing written anywhere. Before a
//! start, the device budget is checked against the memory the model needs
//! at the context asked: not enough, or not known, refuses.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The longest line the model may write; a longer one ends the exchange
/// and the process.
pub(crate) const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
/// How many of the model's lines may wait unread (#691). The reader stops reading when this many
/// wait, so a model that writes without being asked fills its own pipe and stops, and the app holds
/// at most this many lines of it (16 MiB at `MAX_LINE_BYTES`). A request reads its lines as they come,
/// so a well-behaved model never meets the bound.
const LINE_QUEUE: usize = 4;
/// The longest sentence or quote taken from an answer.
pub(crate) const MAX_SENTENCE_CHARS: usize = 2_000;
/// How much of a model's error text is kept.
pub(crate) const MAX_ERROR_CHARS: usize = 200;

/// Which model answers: its name and the hash of its file, as the renderer
/// shows them with every result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ModelInfo {
    pub(crate) name: String,
    pub(crate) sha256: String,
}

/// How long one answer may take, from the size of its request: a fixed part, a cost for each
/// prompt token (reading the prompt is most of an answer's time on a computer's processor) and
/// for each answer token allowed, kept between a floor and a ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AnswerLimit {
    pub(crate) fixed: Duration,
    pub(crate) per_prompt_token: Duration,
    pub(crate) per_answer_token: Duration,
    pub(crate) floor: Duration,
    pub(crate) ceiling: Duration,
}

impl AnswerLimit {
    /// The same limit whatever the request.
    #[allow(dead_code)] // Tests' runners, and the runtime's test helpers.
    pub(crate) const fn fixed(limit: Duration) -> Self {
        Self {
            fixed: limit,
            per_prompt_token: Duration::ZERO,
            per_answer_token: Duration::ZERO,
            floor: limit,
            ceiling: limit,
        }
    }

    /// The limit for a request whose prompt is about `prompt_tokens` and whose answer may run
    /// to `answer_tokens`.
    pub(crate) fn for_request(&self, prompt_tokens: u32, answer_tokens: u32) -> Duration {
        self.fixed
            .saturating_add(self.per_prompt_token.saturating_mul(prompt_tokens))
            .saturating_add(self.per_answer_token.saturating_mul(answer_tokens))
            .max(self.floor)
            .min(self.ceiling)
    }
}

/// About how many tokens a prompt is: the helper's own words (`fixed`: system text,
/// instructions, the answer's shape) and `text_bytes` of the document's or the term's words at
/// three bytes a token. That is a cautious rate (English runs about 4.5, accented and CJK text
/// fewer), so the estimate errs long, and so does the limit. At most the model's context.
fn prompt_tokens(fixed: u32, text_bytes: usize) -> u32 {
    let tokens = u64::from(fixed).saturating_add((text_bytes as u64).div_ceil(3));
    tokens.min(u64::from(crate::model_helper::CONTEXT_TOKENS)) as u32
}

/// The helper's own words around a summary's pages, and around a term and its sentence, in
/// tokens, with room to spare (about 450 and 300 today).
pub(crate) const SUMMARY_PROMPT_TOKENS: u32 = 750;
const EXPLAIN_PROMPT_TOKENS: u32 = 400;
/// The answer a summary's limit allows for: about 53 tokens a sentence were measured (5 Nov
/// 2026), so ten sentences (`MAX_SENTENCES`) run to about 530; its cap (`SUMMARY_TOKENS`, 900)
/// stops it anyway, keeping the sentences it finished.
const SUMMARY_ANSWER_TOKENS: u32 = 600;

/// The size a summary's limit is reckoned from, for `text_bytes` of pages: its prompt's
/// estimated tokens and the answer tokens it allows (`AnswerLimit::for_request`).
pub(crate) fn summary_request_size(text_bytes: usize) -> (u32, u32) {
    (
        prompt_tokens(SUMMARY_PROMPT_TOKENS, text_bytes),
        SUMMARY_ANSWER_TOKENS,
    )
}

/// What a runner starts and how much it may use.
#[derive(Debug, Clone)]
pub(crate) struct RunnerConfig {
    /// The model process, by absolute path: an executable, or an interpreter
    /// with its script in `args`.
    pub(crate) command: PathBuf,
    pub(crate) args: Vec<OsString>,
    /// The memory the model needs at the context the app asks for: its
    /// weights, its cache for that context, and the runtime's own.
    pub(crate) needed_bytes: u64,
    /// The longest wait for the hello line after the start.
    pub(crate) start_timeout: Duration,
    /// The longest wait for one answer, from the size of its request.
    pub(crate) answer_limit: AnswerLimit,
    /// The most data memory the process may take (Linux, `RLIMIT_DATA`):
    /// above it, allocations fail and the model ends instead of taking the
    /// computer down. `None` sets no limit. Other platforms do not enforce it.
    /// It counts the heap and private writable mappings only: weights the
    /// model maps read-only from its file are outside it, so a budget for
    /// those belongs to `needed_bytes` and the device check, not this cap.
    pub(crate) memory_limit_bytes: Option<u64>,
    /// The model the process must name in its hello, exactly: the verified one, which every
    /// answer is attributed to. A process that names any other (the test stub, which says
    /// all zeros, among them) is refused and stopped. `None` takes whatever it names: tests
    /// with a fake model only.
    pub(crate) expected_model: Option<ModelInfo>,
    /// The verified model file. On unix it is handed to the process as descriptor 3 and let
    /// go once the process has greeted; on Windows it is held, writers denied, until the
    /// process ends.
    pub(crate) model_file: Option<Arc<std::fs::File>>,
    /// Started through the helpers' launcher (Windows: its own AppContainer and a job that
    /// caps its memory at `memory_limit_bytes`); on unix the helper sandboxes itself.
    pub(crate) sandboxed: bool,
    /// The most threads the model writes an answer on (the helper's `--threads`). With it, each
    /// answer is sent with [`answer_threads`] of them; `None` sends none (fakes, and the stub's
    /// tests).
    pub(crate) generation_threads: Option<u32>,
}

// --- Threads an answer is written on ----------------------------------------------------

/// Answers are written on this many threads, or on all of the helper's when it has fewer,
/// whatever the computer's load. The words a model writes depend on the number of threads it
/// writes them on (measured 17 Nov 2026: one long FAKE letter came out as three different
/// summaries on 1, 2 and 3 threads), so a number chosen from the load at the time made the same
/// computer word the same letter differently when it was busy. Fixed, the same computer always
/// writes the same summary; the cost is speed on a busy computer, where threads that share
/// cores wait for each other (2 to 4 times slower, measured 5 Nov 2026). The helper never
/// writes on more threads than it reads prompts on (one core left for myCarlos), so this never
/// asks for more threads than the computer has. `None` chooses from the load again
/// ([`generation_threads`]).
const FIXED_ANSWER_THREADS: Option<u32> = Some(3);

/// The threads an answer is sent with when the helper has `most`: [`FIXED_ANSWER_THREADS`], at
/// most `most`; `None` when they are chosen from the load instead.
pub(crate) fn answer_threads(most: u32) -> Option<u32> {
    FIXED_ANSWER_THREADS.map(|fixed| fixed.min(most).max(1))
}

// --- Threads from the computer's load (when not fixed) ---------------------------------

/// How long the computer's processor use is sampled before an answer.
const LOAD_SAMPLE: Duration = Duration::from_millis(250);
/// The threads an answer is written on when the rest of the computer is busy.
const BUSY_THREADS: u32 = 2;

/// The computer's processor time so far, busy and in all, in one unit (all cores together).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CpuTimes {
    pub(crate) busy: u64,
    pub(crate) total: u64,
}

/// `/proc/stat`'s first line in clock ticks: busy is all of it but idle and waiting for I/O
/// (guest time is already in user time, so it is not counted twice).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // Linux reads it; tests everywhere.
fn parse_proc_stat(text: &str) -> Option<CpuTimes> {
    let line = text.lines().next()?;
    let mut fields = line.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    let ticks: Vec<u64> = fields
        .take(8)
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;
    let [user, nice, system, idle, iowait, irq, softirq, steal] = ticks[..] else {
        return None;
    };
    let busy = user + nice + system + irq + softirq + steal;
    Some(CpuTimes {
        busy,
        total: busy + idle + iowait,
    })
}

/// The computer's processor time so far, where it can be read.
fn cpu_times() -> Option<CpuTimes> {
    #[cfg(target_os = "linux")]
    {
        parse_proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::GetSystemTimes;
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: three FILETIMEs of ours for the call to fill.
        unsafe {
            GetSystemTimes(
                Some(std::ptr::addr_of_mut!(idle)),
                Some(std::ptr::addr_of_mut!(kernel)),
                Some(std::ptr::addr_of_mut!(user)),
            )
        }
        .ok()?;
        let ticks =
            |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        // Kernel time includes the idle time.
        let total = ticks(kernel) + ticks(user);
        Some(CpuTimes {
            busy: total.saturating_sub(ticks(idle)),
            total,
        })
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// The share of the computer's processor time that was busy between two samples (0 to 1).
pub(crate) fn busy_share(before: CpuTimes, after: CpuTimes) -> Option<f64> {
    let total = after.total.checked_sub(before.total)?;
    let busy = after.busy.checked_sub(before.busy)?;
    (total > 0).then(|| busy.min(total) as f64 / total as f64)
}

/// How busy the computer is now, over [`LOAD_SAMPLE`], as a share of all its processors (the
/// counters are the whole computer's). Between answers the model's own threads rest, so this
/// is the rest of the computer's work.
fn sample_busy_share() -> Option<f64> {
    let before = cpu_times()?;
    std::thread::sleep(LOAD_SAMPLE);
    busy_share(before, cpu_times()?)
}

/// The threads to write an answer on: all of `most` when, of the `cores` this process may use,
/// that many and half a core more are free, else [`BUSY_THREADS`]. The computer's `busy` share
/// is taken to hold on these cores too, so a process kept to some of the computer's cores
/// compares like with like. An answer is written a token at a time, and each token waits for
/// its slowest thread: on a busy computer, threads that have to share cores make it 2 to 4 times
/// slower than fewer threads (measured 5 Nov 2026). Unknown load counts as quiet.
pub(crate) fn generation_threads(most: u32, cores: usize, busy: Option<f64>) -> u32 {
    match busy {
        Some(busy) if (1.0 - busy.clamp(0.0, 1.0)) * (cores as f64) < f64::from(most) + 0.5 => {
            most.min(BUSY_THREADS)
        }
        _ => most,
    }
}

/// Reads how much memory this device has free for a model.
pub(crate) trait MemoryProbe: Send + Sync {
    /// `None` when it cannot be read here: that counts as not enough.
    fn available_bytes(&self) -> Option<u64>;
}

/// Linux: `MemAvailable` from /proc/meminfo, the kernel's estimate of what a
/// new program can use without swapping. Other platforms are not read yet.
pub(crate) struct ProcMemInfo;

impl MemoryProbe for ProcMemInfo {
    fn available_bytes(&self) -> Option<u64> {
        #[cfg(target_os = "linux")]
        {
            let text = std::fs::read_to_string("/proc/meminfo").ok()?;
            parse_mem_available(&text)
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }
}

/// `MemAvailable:   12345 kB` → bytes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_mem_available(meminfo: &str) -> Option<u64> {
    let line = meminfo
        .lines()
        .find(|line| line.starts_with("MemAvailable:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kib.checked_mul(1024)
}

/// Whether the model fits the device now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Budget {
    Fits {
        available_bytes: u64,
    },
    Refused {
        needed_bytes: u64,
        available_bytes: Option<u64>,
    },
}

/// Not enough free memory for the model, or no way to tell, refuses: a model
/// that swaps is a model that never answers.
pub(crate) fn check_budget(needed_bytes: u64, probe: &dyn MemoryProbe) -> Budget {
    match probe.available_bytes() {
        Some(available_bytes) if available_bytes >= needed_bytes => {
            Budget::Fits { available_bytes }
        }
        available_bytes => Budget::Refused {
            needed_bytes,
            available_bytes,
        },
    }
}

/// What the renderer is told about the model on this computer. The first two
/// are the shape `ai_model_status` answers today; the others are the runner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(crate) enum RunnerStatus {
    /// No model on this computer: nothing to start.
    NotInstalled,
    /// A model is here and not running.
    Installed { model: ModelInfo },
    /// The device has not enough memory for it now.
    #[serde(rename_all = "camelCase")]
    BudgetRefused {
        needed_bytes: u64,
        available_bytes: Option<u64>,
    },
    /// Started, waiting for its hello.
    Starting,
    /// Running and idle.
    Ready { model: ModelInfo },
    /// Answering a request.
    Working { model: ModelInfo },
    /// It could not be started, or stopped answering; the next use starts it
    /// again. `reason` is a fixed code (`RunnerError::code`), never the words the process or the
    /// model used (they can hold a path or a piece of the document), so that nothing that is
    /// serialised carries them.
    Failed { reason: &'static str },
}

/// Why a request or a start gave nothing.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum RunnerError {
    /// The device budget refused the start.
    Budget {
        needed_bytes: u64,
        available_bytes: Option<u64>,
    },
    /// The process could not be started, or gave no hello in time.
    Start(String),
    /// No model process is running (start it first).
    NotRunning,
    /// The vault locked, or the reader left the document, while it worked.
    Cancelled,
    /// No answer within the time allowed.
    Timeout,
    /// The model answered, but not as the contract says.
    Protocol(String),
    /// The complete postprocessed answer cannot fit the shared save budget.
    SummaryTooLarge,
    /// The model said it could not answer: its own words, cut short, to be
    /// shown on their own and never beside the document's text.
    Model(String),
}
redact_debug!(RunnerError);

impl RunnerError {
    /// A fixed name for the kind of failure, with none of the free text some kinds carry (a start's
    /// operating-system error can hold a path; the model's words can echo the document).
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Budget { .. } => "budget",
            Self::Start(_) => "start",
            Self::NotRunning => "not_running",
            Self::Cancelled => "cancelled",
            Self::Timeout => "timeout",
            Self::Protocol(_) => "protocol",
            Self::SummaryTooLarge => "summary_too_large",
            Self::Model(_) => "model",
        }
    }
}

/// One page of a document's text, by its index from 0.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Page {
    pub(crate) index: u32,
    pub(crate) text: String,
}
redact_debug!(Page);

/// A summary request: the pages in order, as the reader read them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SummaryRequest {
    pub(crate) lang: String,
    pub(crate) pages: Vec<Page>,
    pub(crate) max_sentences: usize,
}

/// One sentence of a summary: the words, and the words of the document it
/// rests on, verbatim.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Sentence {
    pub(crate) text: String,
    pub(crate) quote: String,
}
redact_debug!(Sentence);

/// The stages of a summary as the reader is told them: the helper reads the prompt, then
/// writes the sentences; then the app checks the answer (the runner's own stage).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Reading,
    Writing,
    Checking,
}

/// How far a summary is: `done` of `total` in its stage. Reading counts prompt tokens, writing
/// sentences of the request's cap; checking is one step (1 of 1). Counts only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) stage: Stage,
    pub(crate) done: u32,
    pub(crate) total: u32,
}

/// A progress line as the helper writes it (`model_helper::progress_line`): these four keys and
/// no other, the counts as whole numbers.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressLine {
    id: u64,
    progress: String,
    done: u32,
    total: u32,
}

/// What a summary's progress lines may say, in order. A line that says anything else is a
/// protocol error: never ignored, never passed on.
#[derive(Debug)]
struct ProgressCheck {
    /// The request's sentence cap, as the helper bounds it: writing's total.
    sentences: u32,
    /// Reading: the total, which never changes, and the count so far.
    reading: Option<(u32, u32)>,
    /// Writing: the sentences closed so far.
    written: Option<u32>,
}

impl ProgressCheck {
    fn new(max_sentences: usize) -> Self {
        Self {
            sentences: max_sentences.clamp(1, crate::model_helper::MAX_SENTENCES) as u32,
            reading: None,
            written: None,
        }
    }

    fn take(&mut self, stage: &str, done: u32, total: u32) -> Result<Progress, RunnerError> {
        let refuse = |what: &str| Err(RunnerError::Protocol(format!("progress: {what}")));
        if done > total {
            return refuse("more done than in all");
        }
        if stage == crate::model_helper::PROGRESS_READING {
            if self.written.is_some() {
                return refuse("reading after writing");
            }
            if total == 0 || total > crate::model_helper::CONTEXT_TOKENS {
                return refuse("reading total out of bounds");
            }
            if let Some((was_total, was_done)) = self.reading {
                if total != was_total {
                    return refuse("reading total changed");
                }
                if done <= was_done {
                    return refuse("reading count not going up");
                }
            }
            self.reading = Some((total, done));
            Ok(Progress {
                stage: Stage::Reading,
                done,
                total,
            })
        } else if stage == crate::model_helper::PROGRESS_WRITING {
            if !self.reading.is_some_and(|(total, done)| done == total) {
                return refuse("writing before reading ended");
            }
            if total != self.sentences {
                return refuse("writing total is not the cap");
            }
            if self.written.is_some_and(|was| done <= was) {
                return refuse("writing count not going up");
            }
            self.written = Some(done);
            Ok(Progress {
                stage: Stage::Writing,
                done,
                total,
            })
        } else {
            refuse("unknown stage")
        }
    }
}

/// A summary as given back. A sentence whose quote is not in the pages read keeps its words,
/// with an empty quote: the reader then says no source was found (AI-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) sentences: Vec<Sentence>,
    pub(crate) model: ModelInfo,
    /// The index of the last page the model read.
    pub(crate) last_page: u32,
    /// Only the start of that page fitted.
    pub(crate) last_page_cut: bool,
    /// The document's last page, when the model read it after a gap: the pages it read are the
    /// first ones up to `last_page`, then this one.
    pub(crate) tail_page: Option<u32>,
    /// How many original model quotes were rejected before post-steps. This is a
    /// model-quoting diagnostic; a repaired final source may now be located.
    pub(crate) unlocated: usize,
    /// Original rejected model quotes, keyed by sentence index even after a source
    /// repair. Measurements use each final source's located flag; never shown.
    #[allow(dead_code)]
    pub(crate) unlocated_quotes: crate::quote_provenance::UnlocatedQuotes,
    /// K17: the sentences the post-step rewrote (`addressee`), for measuring; never shown.
    #[allow(dead_code)]
    pub(crate) rewrites: Vec<crate::addressee::Rewrite>,
    /// K19: the sentences the glossary step explained (`glossary`), for measuring; never shown.
    #[allow(dead_code)]
    pub(crate) explained: Vec<crate::glossary::Explained>,
    /// K20: the safety checks' fallbacks (`safety`), for measuring; never shown.
    #[allow(dead_code)]
    pub(crate) fallbacks: Vec<crate::safety::Fallback>,
    /// The unsourced absence-shaped sentences left out before the post-steps (`safety::
    /// is_absence_sentence`), for measuring: `index` is the place the model wrote it, `before` its
    /// words, `after` empty; never shown.
    #[allow(dead_code)]
    pub(crate) dropped: Vec<crate::safety::Fallback>,
    /// How the helper made this answer, when it said (counts and times only): the measured
    /// speed the next estimate starts from (`summary_progress`).
    pub(crate) stats: Option<crate::model_helper::Stats>,
}

// --- Cancellation -------------------------------------------------------

/// What a load check's stop did ([`Runner::stop_if_current`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckStop {
    /// No model process is left from the check.
    Stopped,
    /// A newer claim (an answer asked meanwhile, a lock) has the runner: left to it.
    Claimed,
    /// Something held the process for a moment: nothing was done.
    Held,
}

/// A request's claim on its runner: current until the vault locks or the
/// reader asks that runner for something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket {
    runner: usize,
    generation: u64,
}

/// The runner the app installed, for the lock to stop. Filled by the state
/// wiring; empty until then, when a lock has nothing to stop.
static INSTALLED: Mutex<Option<Arc<Runner>>> = Mutex::new(None);

/// Makes `runner` the one a lock stops.
pub(crate) fn install(runner: Arc<Runner>) {
    *INSTALLED.lock().unwrap_or_else(|e| e.into_inner()) = Some(runner);
}

/// Forgets the installed runner, without stopping it.
// Used by the tests and the stub's tests only.
#[allow(dead_code)]
pub(crate) fn uninstall() {
    *INSTALLED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The vault locked: the installed runner's request in flight, or its start, is
/// cancelled and its process stopped. Called from the manual and the idle lock,
/// which it never keeps waiting (see [`Runner::stop_without_waiting`]).
pub(crate) fn on_lock() {
    let installed = INSTALLED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(runner) = installed {
        runner.cancel_all();
        runner.stop_without_waiting();
    }
}

// --- The process --------------------------------------------------------

/// The model process while it runs: its input, and its output line by line
/// through a reader thread, so that a wait can be bounded and interrupted.
struct Sidecar {
    process: Process,
    input: Box<dyn Write + Send>,
    lines: Receiver<std::io::Result<String>>,
    model: ModelInfo,
    next_id: u64,
    answer_limit: AnswerLimit,
    generation_threads: Option<u32>,
    /// The model file while the process may still read it (see `RunnerConfig::model_file`).
    model_file: Option<Arc<std::fs::File>>,
    /// What the helper said it found in the model file (model limits), and why it was not
    /// kept, when it was not.
    card: Option<(
        crate::model_limits::ModelCard,
        Option<crate::model_limits::CardRejected>,
    )>,
}

/// The model process: started as it is, or through the helpers' launcher.
enum Process {
    Plain(Child),
    #[cfg(windows)]
    Confined(crate::pdf_unlock::ConfinedHelper),
}

impl Process {
    fn running(&mut self) -> bool {
        match self {
            Self::Plain(child) => matches!(child.try_wait(), Ok(None)),
            #[cfg(windows)]
            Self::Confined(helper) => matches!(helper.try_wait(), Ok(None)),
        }
    }

    /// Stops the process and waits for it, so that nothing of it is left.
    fn stop(&mut self) {
        match self {
            Self::Plain(child) => {
                // On unix the model is its own process group (see `bound`): a
                // wrapper and anything it started go with it.
                #[cfg(unix)]
                if let Ok(group) = libc::pid_t::try_from(child.id()) {
                    // SAFETY: the group is the model's own, made by setpgid before
                    // it started; a group already gone only makes this fail.
                    unsafe { libc::killpg(group, libc::SIGKILL) };
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(windows)]
            Self::Confined(helper) => helper.stop(),
        }
    }
}

impl Sidecar {
    fn stop(&mut self) {
        self.process.stop();
        self.model_file = None;
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The runner: at most one model process, asked one thing at a time.
pub(crate) struct Runner {
    /// The config `start` uses (tests); the app starts with `start_with`.
    #[allow(dead_code)]
    config: RunnerConfig,
    sidecar: Mutex<Option<Sidecar>>,
    status: Mutex<RunnerStatus>,
    /// The generation of requests still wanted from this runner.
    generation: AtomicU64,
    /// How the last answer was made, when the model said.
    last_stats: Mutex<Option<crate::model_helper::Stats>>,
    /// Told the time limit of the answer asked under its ticket, as it is asked.
    answer_watch: Mutex<Option<(Ticket, AnswerWatch)>>,
    /// Threads to write answers on whatever the load (measuring by hand: `engine_testing`).
    threads_override: Mutex<Option<u32>>,
    /// The checked cards of the models started in this session, by their SHA-256 (model
    /// limits): kept after the helper ends, for the settings.
    cards: Mutex<Vec<(String, crate::model_limits::ModelCard)>>,
    /// Told each checked card as it is kept, to save it beside the models (#305 PR 2). A save
    /// that fails changes nothing: the card then lives for this session only.
    card_saver: Mutex<Option<CardSaver>>,
    /// The last card a helper sent, kept or not, and why not, its architecture cut to a short
    /// name: for support and the engine test, never for the settings.
    last_card: Mutex<
        Option<(
            crate::model_limits::ModelCard,
            Option<crate::model_limits::CardRejected>,
        )>,
    >,
}

/// Saves a checked card (the model's SHA-256 and the card).
pub(crate) type CardSaver = Box<dyn Fn(&str, &crate::model_limits::ModelCard) + Send + Sync>;

/// What is told an answer's own time limit as the answer is asked: the idle lock's hold on
/// the answer, and the renderer's (D19).
pub(crate) type AnswerWatch = Box<dyn FnOnce(Duration) + Send>;

#[derive(Deserialize)]
struct Hello {
    hello: String,
    model: ModelInfo,
    /// What the helper found in the file it loaded (model limits). Absent from a helper that
    /// loaded no model (the test stub); kept only when `ModelCard::checked` passes.
    #[serde(default)]
    card: Option<crate::model_limits::ModelCard>,
}

/// The helper's reply to one request. `Clone` and `Serialize` so that the evaluation harness can
/// keep a summary's raw answer and apply the app's steps to it again (`finish_summary`).
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Answer {
    id: u64,
    #[serde(default)]
    sentences: Option<Vec<Sentence>>,
    #[serde(default)]
    last_page: Option<u32>,
    #[serde(default)]
    last_page_cut: bool,
    /// The document's last page, read after a gap.
    #[serde(default)]
    tail_page: Option<u32>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    error: Option<String>,
    /// How the helper made it (counts and times), for measuring.
    #[serde(default)]
    stats: Option<crate::model_helper::Stats>,
}

const HELLO: &str = crate::model_helper::CONTRACT;
/// The most model cards a runner keeps (one per model started in a session).
const MAX_CARDS: usize = 16;
/// The pages' separator in a document's joined text (`documentText.ts`'s PAGE_SEPARATOR).
pub(crate) const PAGE_SEPARATOR: &str = "\n\n";
/// How often a waiting request looks at its ticket.
const CANCEL_POLL: Duration = Duration::from_millis(50);
/// How long the request's writer may still be finishing once its answer is in (#682).
const WRITE_SETTLE: Duration = Duration::from_secs(2);

impl Runner {
    pub(crate) fn new(config: RunnerConfig) -> Self {
        Self {
            config,
            sidecar: Mutex::new(None),
            status: Mutex::new(RunnerStatus::NotInstalled),
            generation: AtomicU64::new(0),
            last_stats: Mutex::new(None),
            answer_watch: Mutex::new(None),
            threads_override: Mutex::new(None),
            cards: Mutex::new(Vec::new()),
            card_saver: Mutex::new(None),
            last_card: Mutex::new(None),
        }
    }

    /// The last card a helper sent, and why it was not kept, when it was not.
    pub(crate) fn last_card(
        &self,
    ) -> Option<(
        crate::model_limits::ModelCard,
        Option<crate::model_limits::CardRejected>,
    )> {
        self.last_card
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Names who saves each card the helper makes (the models store).
    pub(crate) fn set_card_saver(&self, saver: CardSaver) {
        *self.card_saver.lock().unwrap_or_else(|e| e.into_inner()) = Some(saver);
    }

    /// The checked card of the model with this SHA-256, when the helper has run it in this
    /// session (model limits). Readers go to the models store (`Store::stored_card`), which this
    /// feeds; kept for the runner's own tests.
    #[cfg(test)]
    pub(crate) fn card_for(&self, sha256: &str) -> Option<crate::model_limits::ModelCard> {
        let cards = self.cards.lock().unwrap_or_else(|e| e.into_inner());
        cards
            .iter()
            .find(|(hash, _)| hash == sha256)
            .map(|(_, card)| card.clone())
    }

    /// Keeps a started model's card, in place of an older one for the same file. At most
    /// [`MAX_CARDS`] are kept: the oldest goes.
    fn remember_card(&self, sha256: &str, card: crate::model_limits::ModelCard) {
        if let Some(save) = self
            .card_saver
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            save(sha256, &card);
        }
        let mut cards = self.cards.lock().unwrap_or_else(|e| e.into_inner());
        cards.retain(|(hash, _)| hash != sha256);
        if cards.len() >= MAX_CARDS {
            cards.remove(0);
        }
        cards.push((sha256.to_owned(), card));
    }

    /// Tells `watch` the time limit of the answer asked under `ticket`, as it is asked; never,
    /// if none is (a failed start, a cancel first). Takes the place of an earlier watch.
    pub(crate) fn watch_answer(&self, ticket: Ticket, watch: AnswerWatch) {
        let mut slot = self.answer_watch.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_current(ticket) {
            *slot = Some((ticket, watch));
        }
    }

    /// Answers are written on `threads` threads from now on, whatever the computer's load;
    /// `None` goes back to the app's own number ([`answer_threads`]). For measuring by hand.
    #[allow(dead_code)] // `engine_testing` only.
    pub(crate) fn override_threads(&self, threads: Option<u32>) {
        *self
            .threads_override
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = threads;
    }

    pub(crate) fn status(&self) -> RunnerStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_status(&self, status: RunnerStatus) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }

    /// A new claim on this runner, which ends every older one: the reader
    /// takes one when it asks for a document, and the old document's request
    /// is cancelled by it.
    pub(crate) fn ticket(&self) -> Ticket {
        let _watch = self.answer_watch.lock().unwrap_or_else(|e| e.into_inner());
        Ticket {
            runner: self as *const Self as usize,
            generation: self.generation.fetch_add(1, Ordering::SeqCst) + 1,
        }
    }

    pub(crate) fn is_current(&self, ticket: Ticket) -> bool {
        ticket.runner == self as *const Self as usize
            && self.generation.load(Ordering::SeqCst) == ticket.generation
    }

    /// Ends every request in flight on this runner: when the vault locks,
    /// and when the reader closes the panel.
    pub(crate) fn cancel_all(&self) {
        let _watch = self.answer_watch.lock().unwrap_or_else(|e| e.into_inner());
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// The claim in force now, without ending any (as [`Self::start_with`] uses): a load check
    /// starts under it, so it never cancels an answer, and a newer claim (an answer asked
    /// meanwhile, a lock) ends the check instead.
    pub(crate) fn current_ticket(&self) -> Ticket {
        Ticket {
            runner: self as *const Self as usize,
            generation: self.generation.load(Ordering::SeqCst),
        }
    }

    /// Starts the model process if it is not running, with the config it was made with.
    #[allow(dead_code)] // The tests' way in; the app uses `start_with`.
    pub(crate) fn start(&self, probe: &dyn MemoryProbe) -> Result<ModelInfo, RunnerError> {
        self.start_with(probe, || Ok(self.config.clone()))
    }

    /// Starts the model process if it is not running: `prepare` gives the config for this
    /// start (the model verified again, its file opened), then the budget, then the process,
    /// then its hello within `start_timeout`. The model it names, which must be the expected
    /// one when there is one, is what every answer is attributed to.
    ///
    /// A cancel meanwhile (a lock, a closing reader, a newer request) ends the
    /// start: the process, if started, is stopped, and nothing is kept.
    pub(crate) fn start_with(
        &self,
        probe: &dyn MemoryProbe,
        prepare: impl FnOnce() -> Result<RunnerConfig, RunnerError>,
    ) -> Result<ModelInfo, RunnerError> {
        self.start_for(self.current_ticket(), probe, prepare)
    }

    /// An answer's ticket is reserved at admission, never when its worker resumes.
    pub(crate) fn start_for(
        &self,
        ticket: Ticket,
        probe: &dyn MemoryProbe,
        prepare: impl FnOnce() -> Result<RunnerConfig, RunnerError>,
    ) -> Result<ModelInfo, RunnerError> {
        let wanted = || self.is_current(ticket);
        let mut slot = self.sidecar.lock().unwrap_or_else(|e| e.into_inner());
        // Before inspecting or changing the resident helper, status or config.
        if !wanted() {
            return Err(RunnerError::Cancelled);
        }
        if let Some(running) = slot.as_mut() {
            if running.process.running() {
                return Ok(running.model.clone());
            }
            // It ended on its own: start afresh below.
            *slot = None;
        }
        let config = match prepare() {
            Ok(config) => config,
            Err(error) => {
                self.set_status(RunnerStatus::Failed {
                    reason: error.code(),
                });
                return Err(error);
            }
        };
        if !config.command.is_absolute() {
            let error = RunnerError::Start("command must be an absolute path".to_owned());
            self.set_status(RunnerStatus::Failed {
                reason: error.code(),
            });
            return Err(error);
        }
        if let Budget::Refused {
            needed_bytes,
            available_bytes,
        } = check_budget(config.needed_bytes, probe)
        {
            self.set_status(RunnerStatus::BudgetRefused {
                needed_bytes,
                available_bytes,
            });
            return Err(RunnerError::Budget {
                needed_bytes,
                available_bytes,
            });
        }
        let not_started = || match config.expected_model.clone() {
            Some(model) => RunnerStatus::Installed { model },
            None => RunnerStatus::NotInstalled,
        };
        if !wanted() {
            self.set_status(not_started());
            return Err(RunnerError::Cancelled);
        }
        self.set_status(RunnerStatus::Starting);
        let started = spawn(&config, &wanted);
        match started {
            // Cancelled as it greeted: not kept (dropping it stops it).
            Ok(_) if !wanted() => {
                self.set_status(not_started());
                Err(RunnerError::Cancelled)
            }
            Err(RunnerError::Cancelled) => {
                self.set_status(not_started());
                Err(RunnerError::Cancelled)
            }
            Ok(sidecar) => {
                let model = sidecar.model.clone();
                if let Some((card, rejected)) = sidecar.card.clone() {
                    if rejected.is_none() {
                        self.remember_card(&model.sha256, card.clone());
                    }
                    // Its numbers as sent, its architecture cut as a checked card's is: no
                    // more of the helper's own text is kept than a short name.
                    let architecture = crate::model_limits::clean_architecture(&card.architecture);
                    *self.last_card.lock().unwrap_or_else(|e| e.into_inner()) = Some((
                        crate::model_limits::ModelCard {
                            architecture,
                            ..card
                        },
                        rejected,
                    ));
                }
                *slot = Some(sidecar);
                self.set_status(RunnerStatus::Ready {
                    model: model.clone(),
                });
                Ok(model)
            }
            Err(error) => {
                self.set_status(RunnerStatus::Failed {
                    reason: error.code(),
                });
                Err(error)
            }
        }
    }

    /// Stops the model process, if any: on lock, on exit, and after a
    /// cancelled request. The model stays installed; the next use starts it.
    pub(crate) fn stop(&self) {
        let mut slot = self.sidecar.lock().unwrap_or_else(|e| e.into_inner());
        let model = slot.as_ref().map(|running| running.model.clone());
        *slot = None;
        self.set_status(match model {
            Some(model) => RunnerStatus::Installed { model },
            None => match self.status() {
                RunnerStatus::NotInstalled => RunnerStatus::NotInstalled,
                other => other,
            },
        });
    }

    /// Stops the model process, as [`Self::stop`] does, only while `ticket` is still the claim
    /// in force: after a load check, so that an answer asked meanwhile keeps the model it may
    /// already be using. `release` is called as soon as that is decided, before the process
    /// is waited for: the caller's own locks go first, so nothing waits for a model to exit
    /// while holding them. The process lock is kept until the process has ended, so the next
    /// start finds its memory free. Never waits for that lock: `Held` when something has it.
    pub(crate) fn stop_if_current(&self, ticket: Ticket, release: impl FnOnce()) -> CheckStop {
        let mut slot = match self.sidecar.try_lock() {
            Ok(slot) => slot,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                release();
                return CheckStop::Held;
            }
        };
        if !self.is_current(ticket) {
            release();
            return CheckStop::Claimed;
        }
        let taken = slot.take();
        if let Some(running) = &taken {
            self.set_status(RunnerStatus::Installed {
                model: running.model.clone(),
            });
        }
        release();
        drop(taken);
        CheckStop::Stopped
    }

    /// How the last answer was made, when the model said (counts and times only).
    #[allow(dead_code)] // For measuring: the real-model test prints it.
    pub(crate) fn last_stats(&self) -> Option<crate::model_helper::Stats> {
        *self.last_stats.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Stops the model process now if nothing holds it; otherwise as soon as its
    /// holder lets go (a start or a request, which a cancel has ended by then), on
    /// a thread of its own. A lock calls this, and must never wait for a model.
    pub(crate) fn stop_without_waiting(self: &Arc<Self>) {
        match self.sidecar.try_lock() {
            Ok(slot) => {
                drop(slot);
                self.stop();
            }
            Err(std::sync::TryLockError::Poisoned(_)) => self.stop(),
            Err(std::sync::TryLockError::WouldBlock) => {
                let runner = Arc::clone(self);
                std::thread::spawn(move || runner.stop());
            }
        }
    }

    /// A load check's running probe: never waits for the process, and says nothing if a
    /// newer claim owns it. Check the claim again under the lock and after the process probe.
    pub(crate) fn is_running_for(&self, ticket: Ticket) -> Option<bool> {
        if !self.is_current(ticket) {
            return None;
        }
        let mut slot = match self.sidecar.try_lock() {
            Ok(slot) => slot,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        if !self.is_current(ticket) {
            return None;
        }
        let running = slot
            .as_mut()
            .is_some_and(|running| running.process.running());
        self.is_current(ticket).then_some(running)
    }

    /// Whether a model process is running now (ordinary callers may wait for it).
    #[allow(dead_code)] // Tests and optional engine-testing callers.
    pub(crate) fn is_running(&self) -> bool {
        let mut slot = self.sidecar.lock().unwrap_or_else(|e| e.into_inner());
        match slot.as_mut() {
            Some(running) => running.process.running(),
            None => false,
        }
    }

    /// Asks for a summary under `ticket`. One request at a time: a second
    /// caller waits for the first. Cancelled as soon as the ticket is no
    /// longer current; the model process is then stopped and its partial
    /// answer discarded. At most `max_sentences` come back; a quote that is not
    /// in the pages read is emptied, its sentence kept.
    pub(crate) fn summarize(
        &self,
        ticket: Ticket,
        request: &SummaryRequest,
    ) -> Result<Summary, RunnerError> {
        self.summarize_with_progress(ticket, request, &mut |_| ())
    }

    /// [`Runner::summarize`], telling `progress` how far it is: the helper's reading and
    /// writing as it reports them (checked strictly, see [`ProgressCheck`]), then the checks
    /// once the answer is in (1 of 1). Counts only; the answer is the same without it.
    pub(crate) fn summarize_with_progress(
        &self,
        ticket: Ticket,
        request: &SummaryRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Summary, RunnerError> {
        let (answer, model) = self.ask_summary(ticket, request, progress)?;
        Self::finish_summary(answer, model, request)
    }

    /// The first half of [`Runner::summarize_with_progress`]: the helper's own answer to a summary
    /// request, exactly as it came back and before any step of the app is applied to it, and the
    /// model it is attributed to. [`Runner::finish_summary`] is the second half. The evaluation
    /// harness records the first and can run the second again without a model.
    pub(crate) fn ask_summary(
        &self,
        ticket: Ticket,
        request: &SummaryRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(Answer, ModelInfo), RunnerError> {
        let request_json = serde_json::to_value(request)
            .map_err(|error| RunnerError::Protocol(error.to_string()))?;
        let text_bytes = request.pages.iter().map(|page| page.text.len()).sum();
        let mut check = ProgressCheck::new(request.max_sentences);
        let (answer, model) = self.ask_with_sampler(
            ticket,
            "summary",
            request_json,
            summary_request_size(text_bytes),
            sample_busy_share,
            Some((&mut check, &mut *progress)),
        )?;
        progress(Progress {
            stage: Stage::Checking,
            done: 1,
            total: 1,
        });
        Ok((answer, model))
    }

    /// The second half of [`Runner::summarize_with_progress`]: every check and step the app
    /// applies to the helper's answer (the sentence and page checks, the absence drop, the
    /// addressee rewrite, the safety fallbacks, the glossary), a pure function of the answer, the
    /// model's identity and the request: it needs no helper and no model.
    pub(crate) fn finish_summary(
        answer: Answer,
        model: ModelInfo,
        request: &SummaryRequest,
    ) -> Result<Summary, RunnerError> {
        let stats = answer.stats;
        let Some(sentences) = answer.sentences else {
            return Err(RunnerError::Protocol("no sentences".to_owned()));
        };
        if sentences.is_empty() {
            return Err(RunnerError::Protocol("no sentences".to_owned()));
        }
        if sentences.iter().any(|sentence| {
            sentence.text.chars().count() > MAX_SENTENCE_CHARS
                || sentence.quote.chars().count() > MAX_SENTENCE_CHARS
        }) {
            return Err(RunnerError::Protocol("sentence too long".to_owned()));
        }
        let last_page = answer
            .last_page
            .ok_or_else(|| RunnerError::Protocol("no last page".to_owned()))?;
        let Some(read) = request
            .pages
            .iter()
            .position(|page| page.index == last_page)
        else {
            return Err(RunnerError::Protocol("last page not sent".to_owned()));
        };
        let mut read_pages: Vec<&Page> = request.pages[..=read].iter().collect();
        if let Some(tail_page) = answer.tail_page {
            let Some(tail) = request.pages[read + 1..]
                .iter()
                .find(|page| page.index == tail_page)
            else {
                return Err(RunnerError::Protocol("tail page not sent".to_owned()));
            };
            read_pages.push(tail);
        }
        let text = read_pages
            .iter()
            .map(|page| page.text.as_str())
            .collect::<Vec<_>>()
            .join(PAGE_SEPARATOR);
        let incoming: Vec<Sentence> = sentences.into_iter().take(request.max_sentences).collect();
        let found: Vec<bool> = incoming
            .iter()
            .map(|sentence| {
                quote_in(&text, &sentence.quote) && !quote_is_heading(&text, &sentence.quote)
            })
            .collect();
        // A sentence that only says what the document does NOT say ("The document does not give
        // instructions for taking medicine.") has no true quote, and the model was told to leave
        // out a sentence it has no quote for. When its quote is not in the pages read either, it
        // is dropped here (English summaries only, never the last one left): it would otherwise
        // reach the screen as "No source found", and may be wrong (the letter may list the very
        // thing). A sentence whose quote IS found is kept only when that quote itself states an
        // absence ("No known allergies"); a quote that exists but says nothing of the kind (B0,
        // 1 December 2026: a referral's first line under "does not give instructions") would show
        // an unsupported claim as if it were sourced, so that sentence goes too
        // (`safety::absence_unsupported`): only when the sentence is nothing but the absence
        // claim, and not when the quote states a negative in positive words ("normal", "NKDA").
        // The step only ever removes a sentence and errs toward keeping: a word missing from its
        // lists loses no more than the unfound-quote rule always did, and a word too many keeps
        // one unsupported sentence. The model's answer is not touched.
        let absent: Vec<bool> = incoming
            .iter()
            .zip(&found)
            .map(|(sentence, &found)| {
                request.lang == "en"
                    && crate::safety::absence_unsupported(&sentence.text, &sentence.quote, found)
            })
            .collect();
        let drop_absent = absent.iter().any(|&a| a) && absent.iter().any(|&a| !a);
        let mut dropped = Vec::new();
        let mut unlocated_quotes = crate::quote_provenance::UnlocatedQuotes::default();
        let mut sentences: Vec<Sentence> = Vec::new();
        for (index, ((mut sentence, found), absent)) in
            incoming.into_iter().zip(found).zip(absent).enumerate()
        {
            if drop_absent && absent {
                dropped.push(crate::safety::Fallback {
                    check: "absence",
                    index,
                    before: Some(sentence.text),
                    after: String::new(),
                });
                continue;
            }
            if !found {
                unlocated_quotes.record(sentences.len(), std::mem::take(&mut sentence.quote));
            }
            sentences.push(sentence);
        }
        // K17 (evaluation only): a sentence that words a line the letter writes to another doctor
        // as the patient's own says who the line is for (`addressee`). English summaries only,
        // sentences with a found quote only; nothing is dropped, and the words of each rewrite go
        // in `rewrites` for measuring, never into a log.
        let contract_error = |error| match error {
            crate::summary_contract::Error::TooLarge => RunnerError::SummaryTooLarge,
            crate::summary_contract::Error::Invalid => {
                RunnerError::Protocol("invalid final summary".to_owned())
            }
        };
        crate::summary_contract::reserve(
            sentences
                .iter()
                .map(|s| (s.text.as_str(), s.quote.as_str())),
            &model.name,
            &model.sha256,
            &request.lang,
        )
        .map_err(contract_error)?;
        let mut rewrites = Vec::new();
        if request.lang == "en" {
            for index in 0..sentences.len() {
                let sentence = &sentences[index];
                if sentence.quote.is_empty() {
                    continue;
                }
                if let Some((kind, after)) =
                    crate::addressee::rewrite(&text, &sentence.text, &sentence.quote)
                {
                    crate::summary_contract::reserve_edit(
                        sentences
                            .iter()
                            .map(|s| (s.text.as_str(), s.quote.as_str())),
                        Some(index),
                        &after,
                        &sentence.quote,
                        &model.name,
                        &model.sha256,
                        &request.lang,
                    )
                    .map_err(contract_error)?;
                    let before = std::mem::replace(&mut sentences[index].text, after.clone());
                    rewrites.push(crate::addressee::Rewrite {
                        index,
                        kind,
                        before,
                        after,
                    });
                }
            }
        }
        // K20 (evaluation only): the safety checks after the addressee step: a number not in the
        // pages, or a get-help rule not carried whole, falls back to the document's own sentence,
        // quoted (`safety`); the words go in `fallbacks` for measuring, never into a log.
        let mut fallbacks = Vec::new();
        if request.lang == "en" {
            let mut lines: Vec<crate::safety::Line> = sentences
                .iter()
                .map(|s| crate::safety::Line {
                    text: s.text.clone(),
                    quote: s.quote.clone(),
                })
                .collect();
            fallbacks =
                crate::safety::check_guarded(&text, &mut lines, |lines, replace, after, quote| {
                    crate::summary_contract::reserve_edit(
                        lines.iter().map(|s| (s.text.as_str(), s.quote.as_str())),
                        replace,
                        after,
                        quote,
                        &model.name,
                        &model.sha256,
                        &request.lang,
                    )
                })
                .map_err(contract_error)?;
            if !fallbacks.is_empty() {
                sentences = lines
                    .into_iter()
                    .map(|line| Sentence {
                        text: line.text,
                        quote: line.quote,
                    })
                    .collect();
                // A rule put in between two sentences moves the ones after it: the unfound
                // quotes and the rewrites, recorded by index before the checks, move with them.
                let moved = crate::safety::moved_to(&fallbacks, sentences.len());
                unlocated_quotes.remap(&moved);
                for rewrite in &mut rewrites {
                    rewrite.index = moved[rewrite.index];
                }
            }
        }
        // K21 (evaluation only): a "must"/"should"/"needs to" over a hedged quote ("as needed",
        // "may", PRN) is shown as the document's own words (Ben, 1 Dec 2026: the document said it
        // loosely, so the summary does not say it as an order); an instruction with no located
        // quote is only named. A firm plan keeps its "must" and nothing else is rewritten. Each
        // is named in `fallbacks` (check "obligation-hedged" with the words before and after, or
        // "obligation-unsourced", text unchanged) for measuring, and nothing is logged.
        if request.lang == "en" {
            for index in 0..sentences.len() {
                let sentence = &sentences[index];
                let found = !sentence.quote.is_empty();
                let Some((kind, _)) =
                    crate::obligation::flag(&sentence.text, &sentence.quote, found)
                else {
                    continue;
                };
                let before = sentence.text.clone();
                let after = if kind == crate::obligation::Kind::Hedged {
                    let after = crate::safety::quoted(&sentence.quote);
                    crate::summary_contract::reserve_edit(
                        sentences
                            .iter()
                            .map(|s| (s.text.as_str(), s.quote.as_str())),
                        Some(index),
                        &after,
                        &sentence.quote,
                        &model.name,
                        &model.sha256,
                        &request.lang,
                    )
                    .map_err(contract_error)?;
                    sentences[index].text = after.clone();
                    after
                } else {
                    before.clone()
                };
                fallbacks.push(crate::safety::Fallback {
                    check: kind.check(),
                    index,
                    before: Some(before),
                    after,
                });
            }
        }
        // K19 (evaluation only): after the addressee step, a short plain explanation beside the
        // first use of each medical word, germ, test or unit (`glossary`); it only inserts, and
        // the words go in `explained` for measuring, never into a log. A fallback quote is the
        // document's own words and stays as it is.
        let mut explained = Vec::new();
        for index in 0..sentences.len() {
            let sentence = &sentences[index];
            if sentence.text.starts_with(crate::safety::QUOTE_MARK) {
                continue;
            }
            if let Some((after, terms)) = crate::glossary::explain(&sentence.text, &request.lang) {
                crate::summary_contract::reserve_edit(
                    sentences
                        .iter()
                        .map(|s| (s.text.as_str(), s.quote.as_str())),
                    Some(index),
                    &after,
                    &sentence.quote,
                    &model.name,
                    &model.sha256,
                    &request.lang,
                )
                .map_err(contract_error)?;
                let before = std::mem::replace(&mut sentences[index].text, after.clone());
                explained.push(crate::glossary::Explained {
                    index,
                    before,
                    after,
                    terms: terms.into_iter().map(|(term, _)| term).collect(),
                });
            }
        }
        crate::summary_contract::reserve(
            sentences
                .iter()
                .map(|s| (s.text.as_str(), s.quote.as_str())),
            &model.name,
            &model.sha256,
            &request.lang,
        )
        .map_err(contract_error)?;
        Ok(Summary {
            sentences,
            model,
            last_page,
            last_page_cut: answer.last_page_cut,
            tail_page: answer.tail_page,
            unlocated: unlocated_quotes.len(),
            unlocated_quotes,
            rewrites,
            explained,
            fallbacks,
            dropped,
            stats,
        })
    }

    /// Asks what a term means in its sentence, under `ticket`: the answer, and the model it is
    /// attributed to.
    pub(crate) fn explain(
        &self,
        ticket: Ticket,
        term: &str,
        context: &str,
        lang: &str,
    ) -> Result<(String, ModelInfo), RunnerError> {
        let (answer, model) = self.ask(
            ticket,
            "explain",
            serde_json::json!({ "term": term, "context": context, "lang": lang }),
            (
                prompt_tokens(EXPLAIN_PROMPT_TOKENS, term.len() + context.len()),
                crate::model_helper::EXPLAIN_TOKENS as u32,
            ),
        )?;
        let text = answer
            .text
            .ok_or_else(|| RunnerError::Protocol("no text".to_owned()))?;
        if text.chars().count() > MAX_SENTENCE_CHARS {
            return Err(RunnerError::Protocol("text too long".to_owned()));
        }
        Ok((text, model))
    }

    /// Test builds only: asks the stub helper what its sandbox allows (`model_helper`).
    #[cfg(all(feature = "ai-helper-stub", any(target_os = "linux", windows)))]
    pub(crate) fn probe(&self, ticket: Ticket, what: &str) -> Result<String, RunnerError> {
        let (answer, _model) =
            self.ask(ticket, "probe", serde_json::json!({ "what": what }), (0, 0))?;
        answer
            .text
            .ok_or_else(|| RunnerError::Protocol("no text".to_owned()))
    }

    /// One request, one answer, bounded by the answer limit for its `size` (prompt tokens,
    /// answer tokens allowed) and by the ticket. Holds the process for the whole exchange; the
    /// answer comes with the model it is attributed to.
    fn ask(
        &self,
        ticket: Ticket,
        tool: &str,
        request: serde_json::Value,
        size: (u32, u32),
    ) -> Result<(Answer, ModelInfo), RunnerError> {
        self.ask_with_sampler(ticket, tool, request, size, sample_busy_share, None)
    }

    /// Keep sampling outside the process lock; a per-call sampler also lets tests
    /// control cancellation during that interval without a shared timing hook. With
    /// `progress`, this request's progress lines are checked and passed on; without, a
    /// progress line for it is a protocol error.
    fn ask_with_sampler(
        &self,
        ticket: Ticket,
        tool: &str,
        mut request: serde_json::Value,
        size: (u32, u32),
        sample: impl FnOnce() -> Option<f64>,
        progress: Option<(&mut ProgressCheck, &mut dyn FnMut(Progress))>,
    ) -> Result<(Answer, ModelInfo), RunnerError> {
        if !self.is_current(ticket) {
            return Err(RunnerError::Cancelled);
        }
        // The computer's load, sampled before the process is held, so that a cancel, a stop or
        // a lock never waits for it.
        let forced = *self
            .threads_override
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let chooses = matches!(tool, "summary" | "explain")
            && forced.is_none()
            && FIXED_ANSWER_THREADS.is_none()
            && self
                .sidecar
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|running| running.generation_threads.is_some());
        let busy = if chooses { sample() } else { None };
        let mut slot = self.sidecar.lock().unwrap_or_else(|e| e.into_inner());
        // A newer request may have reused this helper while sampling ran. The
        // stale caller must not send to it, change its status, or drop it.
        if !self.is_current(ticket) {
            return Err(RunnerError::Cancelled);
        }
        // A failed answer leaves none: never the stats of the one before.
        *self.last_stats.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let Some(running) = slot.as_mut() else {
            return Err(RunnerError::NotRunning);
        };
        let id = running.next_id;
        running.next_id += 1;
        if let Some(object) = request.as_object_mut() {
            object.insert("id".to_owned(), serde_json::json!(id));
            object.insert("tool".to_owned(), serde_json::json!(tool));
            // The threads to write this answer on: fixed, else from the computer's load now.
            if let (Some(most), "summary" | "explain") = (running.generation_threads, tool) {
                let threads = forced.or_else(|| answer_threads(most)).unwrap_or_else(|| {
                    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
                    generation_threads(most, cores, busy)
                });
                object.insert("threads".to_owned(), serde_json::json!(threads));
            }
        }
        let model = running.model.clone();
        self.set_status(RunnerStatus::Working {
            model: model.clone(),
        });
        let answer_timeout = running.answer_limit.for_request(size.0, size.1);
        // Only this ticket's watch: a newer request's waits for its own answer.
        let watch = {
            let mut slot = self.answer_watch.lock().unwrap_or_else(|e| e.into_inner());
            match slot.take() {
                Some((watched, watch)) if watched == ticket => Some(watch),
                other => {
                    *slot = other;
                    None
                }
            }
        };
        if let Some(watch) = watch {
            watch(answer_timeout);
        }
        let mut outcome = exchange(
            running,
            || self.is_current(ticket),
            &request,
            answer_timeout,
            id,
            progress,
        );
        // Cancelled while the answer was already in: the reader has left,
        // and the answer belongs to nobody.
        if outcome.is_ok() && !self.is_current(ticket) {
            outcome = Err(RunnerError::Cancelled);
        }
        if let Ok(answer) = &outcome {
            *self.last_stats.lock().unwrap_or_else(|e| e.into_inner()) = answer.stats;
        }
        match &outcome {
            Ok(_) => self.set_status(RunnerStatus::Ready {
                model: model.clone(),
            }),
            Err(RunnerError::Cancelled) | Err(RunnerError::Timeout) => {
                // Whatever it was still writing is not wanted: stop it.
                *slot = None;
                self.set_status(RunnerStatus::Installed {
                    model: model.clone(),
                });
            }
            Err(RunnerError::Model(_)) => self.set_status(RunnerStatus::Ready {
                model: model.clone(),
            }),
            Err(error) => {
                *slot = None;
                self.set_status(RunnerStatus::Failed {
                    reason: error.code(),
                });
            }
        }
        outcome.map(|answer| (answer, model))
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts the process `config` names and waits for its hello, which must name the expected
/// model when there is one, looking every `CANCEL_POLL` whether it is still `wanted`.
fn spawn(config: &RunnerConfig, wanted: &dyn Fn() -> bool) -> Result<Sidecar, RunnerError> {
    let mut command = Command::new(&config.command);
    // No console window on Windows (a sandboxed start goes through the confined launcher, which has its own flag).
    crate::process_flags::hide_console(&mut command);
    command.args(&config.args);
    let (process, input, output) = start_process(command, config)?;
    let (sender, lines) = mpsc::sync_channel(LINE_QUEUE);
    std::thread::spawn(move || read_lines(output, &sender));
    let mut sidecar = Sidecar {
        process,
        input,
        lines,
        model: ModelInfo {
            name: String::new(),
            sha256: String::new(),
        },
        next_id: 1,
        answer_limit: config.answer_limit,
        generation_threads: config.generation_threads,
        model_file: config.model_file.clone(),
        card: None,
    };
    let deadline = Instant::now() + config.start_timeout;
    let hello = loop {
        let now = Instant::now();
        if now >= deadline {
            sidecar.stop();
            return Err(RunnerError::Start("no hello in time".to_owned()));
        }
        match sidecar.lines.recv_timeout(CANCEL_POLL.min(deadline - now)) {
            Ok(Ok(line)) => break line,
            Ok(Err(error)) => {
                sidecar.stop();
                return Err(RunnerError::Start(format!("cannot read: {error}")));
            }
            Err(RecvTimeoutError::Timeout) if !wanted() => {
                sidecar.stop();
                return Err(RunnerError::Cancelled);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                sidecar.stop();
                return Err(RunnerError::Start("ended before its hello".to_owned()));
            }
        }
    };
    let hello: Hello = match serde_json::from_str(&hello) {
        Ok(hello) => hello,
        Err(_) => {
            sidecar.stop();
            return Err(RunnerError::Start("hello not understood".to_owned()));
        }
    };
    if hello.hello != HELLO {
        sidecar.stop();
        return Err(RunnerError::Start(format!(
            "unknown contract {}",
            cut(&hello.hello, 64)
        )));
    }
    if config
        .expected_model
        .as_ref()
        .is_some_and(|expected| *expected != hello.model)
    {
        sidecar.stop();
        return Err(RunnerError::Start("not the verified model".to_owned()));
    }
    sidecar.model = hello.model;
    // Kept only in range, and only for a context no larger than the one asked for: the rest is
    // dropped, and the catalogue's limits stay (model limits, slice 1: nothing is refused yet).
    sidecar.card =
        hello.card.map(
            |card| match card.clone().checked(crate::model_helper::CONTEXT_TOKENS) {
                Ok(card) => (card, None),
                Err(rejected) => (card, Some(rejected)),
            },
        );
    // The process holds its own copy of the descriptor now, closed once it has loaded.
    #[cfg(unix)]
    {
        sidecar.model_file = None;
    }
    Ok(sidecar)
}

/// The started process, its input, and its output.
type Started = (Process, Box<dyn Write + Send>, Box<dyn Read + Send>);

/// Starts `command` as `config` says: through the helpers' launcher on Windows when
/// sandboxed, otherwise with pipes and `bound`; a sandboxed one gets no environment.
fn start_process(mut command: Command, config: &RunnerConfig) -> Result<Started, RunnerError> {
    if config.sandboxed {
        command.env_clear();
    }
    #[cfg(windows)]
    if config.sandboxed {
        let limit = config
            .memory_limit_bytes
            .ok_or_else(|| RunnerError::Start("no memory limit".to_owned()))?;
        let (helper, input, output) = crate::pdf_unlock::start_confined(
            command,
            crate::pdf_unlock::HelperProfile::Model {
                memory_limit_bytes: limit,
            },
        )
        .map_err(|_| RunnerError::Start("cannot start in its sandbox".to_owned()))?;
        return Ok((Process::Confined(helper), Box::new(input), Box::new(output)));
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    bound(
        &mut command,
        config.memory_limit_bytes,
        config.model_file.as_deref(),
    );
    let mut child = command
        .spawn()
        .map_err(|error| RunnerError::Start(format!("cannot start: {error}")))?;
    let input = child.stdin.take();
    let output = child.stdout.take();
    let (Some(input), Some(output)) = (input, output) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(RunnerError::Start("no pipes".to_owned()));
    };
    Ok((Process::Plain(child), Box::new(input), Box::new(output)))
}

/// Starts the model in its own process group, so that stopping it stops
/// whatever it started too, without core dumps, on Linux with its data
/// size capped, and with the model file, if any, as descriptor 3.
#[cfg(unix)]
fn bound(
    command: &mut Command,
    memory_limit_bytes: Option<u64>,
    model_file: Option<&std::fs::File>,
) {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    const MODEL_FD: libc::c_int = crate::model_helper::MODEL_FD;
    let model = model_file.map(|file| file.as_raw_fd());
    // Computed before the fork: nothing is allocated between fork and exec.
    #[cfg(target_os = "linux")]
    let data = memory_limit_bytes.map(|bytes| (libc::RLIMIT_DATA, bytes as libc::rlim_t));
    #[cfg(not(target_os = "linux"))]
    let data: Option<(libc::c_int, libc::rlim_t)> = {
        let _ = memory_limit_bytes;
        None
    };
    let limits = [Some((libc::RLIMIT_CORE, 0 as libc::rlim_t)), data];
    // SAFETY: only setpgid, setrlimit, dup2 and fcntl, which are async-signal-safe,
    // run between fork and exec, on values computed before the fork.
    unsafe {
        command.pre_exec(move || {
            if libc::setpgid(0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            for (resource, value) in limits.into_iter().flatten() {
                let limit = libc::rlimit {
                    rlim_cur: value,
                    rlim_max: value,
                };
                if libc::setrlimit(resource as _, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            let handed_over = match model {
                // Already there: it only has to survive the exec.
                Some(MODEL_FD) => libc::fcntl(MODEL_FD, libc::F_SETFD, 0) == 0,
                // The copy dup2 makes is not closed on exec.
                Some(fd) => libc::dup2(fd, MODEL_FD) == MODEL_FD,
                None => true,
            };
            if !handed_over {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Elsewhere a plain start is not bounded: the model helper starts sandboxed
/// there (`RunnerConfig::sandboxed`).
#[cfg(not(unix))]
fn bound(
    _command: &mut Command,
    _memory_limit_bytes: Option<u64>,
    _model_file: Option<&std::fs::File>,
) {
}

/// Feeds the model's output to the channel, one line at a time, each at
/// most `MAX_LINE_BYTES`: a longer one is an error, and the end of reading.
fn read_lines(output: Box<dyn Read + Send>, sender: &mpsc::SyncSender<std::io::Result<String>>) {
    let mut reader = BufReader::new(output).take(0);
    let mut line = Vec::new();
    loop {
        line.clear();
        reader.set_limit(MAX_LINE_BYTES as u64 + 1);
        let read = match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) => {
                let _ = sender.send(Err(error));
                break;
            }
        };
        if read > MAX_LINE_BYTES {
            let _ = sender.send(Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "line too long",
            )));
            break;
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        // Taken, not copied: a 4 MiB line is held once, not twice (#691).
        let text = match String::from_utf8(std::mem::take(&mut line)) {
            Ok(text) => text,
            Err(_) => {
                let _ = sender.send(Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "line not UTF-8",
                )));
                break;
            }
        };
        if sender.send(Ok(text)).is_err() {
            break;
        }
    }
}

/// `request` as one line of JSON and its newline, in a buffer wiped when it is dropped. The
/// length is measured first, so the buffer is allocated once at its final size and never grows:
/// growing would move the text and leave the old copy unwiped. Copies outside this buffer (the
/// caller's `request`, the pipe, the helper) are not this function's to wipe.
fn request_line(request: &serde_json::Value) -> Result<zeroize::Zeroizing<Vec<u8>>, RunnerError> {
    /// Counts what would be written, and keeps none of it.
    struct Measure(usize);
    impl Write for Measure {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let protocol = |error: serde_json::Error| RunnerError::Protocol(error.to_string());
    let mut size = Measure(0);
    serde_json::to_writer(&mut size, request).map_err(protocol)?;
    let mut line = zeroize::Zeroizing::new(Vec::with_capacity(size.0 + 1));
    let capacity = line.capacity();
    serde_json::to_writer(&mut *line, request).map_err(protocol)?;
    line.push(b'\n');
    debug_assert_eq!(line.capacity(), capacity, "the request line grew");
    Ok(line)
}

/// Writes the request and waits for its answer, looking at the ticket every
/// `CANCEL_POLL`. Progress lines on the way (see the contract above) go to `progress`, checked;
/// they change neither the time limit nor the cancel.
fn exchange(
    running: &mut Sidecar,
    current: impl Fn() -> bool,
    request: &serde_json::Value,
    timeout: Duration,
    id: u64,
    progress: Option<(&mut ProgressCheck, &mut dyn FnMut(Progress))>,
) -> Result<Answer, RunnerError> {
    // The request line holds the document's text: this one buffer is wiped when this returns.
    // The caller's `request` is not (see `request_line`).
    let line = request_line(request)?;
    let Sidecar {
        process,
        input,
        lines,
        ..
    } = running;
    // Between requests the model writes nothing (#691): every line answers the request in flight,
    // and a request that ends any other way than with its answer stops the model. A line already
    // waiting was written unasked, so the model is not to be trusted with this request: refused
    // before any of it is written.
    if lines.try_recv().is_ok() {
        return Err(RunnerError::Protocol(
            "wrote without being asked".to_owned(),
        ));
    }
    let deadline = Instant::now() + timeout;
    // Written on a thread of its own (#682). A request is larger than a pipe holds, so a helper
    // that has stopped reading would block the write for ever, and the caller holds the runner's
    // process lock: no lock, cancel or time limit could then stop the helper. This way the wait
    // below sees a cancel or the limit while the write is still stuck, and ends the process,
    // which is what frees the writer.
    let write_error: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            if let Err(error) = input.write_all(&line).and_then(|()| input.flush()) {
                let _ = write_error.set(error.to_string());
            }
        });
        let outcome = await_answer(lines, &write_error, current, deadline, id, progress);
        let answered = matches!(outcome, Ok(_) | Err(RunnerError::Model(_)));
        if answered {
            // A helper that answered has read the request: the writer is a moment from done.
            let until = Instant::now() + WRITE_SETTLE;
            while !writer.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        if writer.is_finished() {
            return outcome;
        }
        // Still writing to a helper that is not reading. Only its end frees the writer, and the
        // scope waits for the writer.
        process.stop();
        if answered {
            // An answer from a helper that never took the request is no answer to it.
            return Err(RunnerError::Protocol(
                "answered without reading the request".to_owned(),
            ));
        }
        outcome
    })
}

/// The wait of [`exchange`]: the answer to request `id`, a cancel, the time limit, or a failed
/// write, whichever comes first.
fn await_answer(
    lines: &Receiver<std::io::Result<String>>,
    write_error: &std::sync::OnceLock<String>,
    current: impl Fn() -> bool,
    deadline: Instant,
    id: u64,
    mut progress: Option<(&mut ProgressCheck, &mut dyn FnMut(Progress))>,
) -> Result<Answer, RunnerError> {
    let cannot_write = || {
        write_error
            .get()
            .map(|error| RunnerError::Protocol(format!("cannot write: {error}")))
    };
    loop {
        if !current() {
            return Err(RunnerError::Cancelled);
        }
        if let Some(error) = cannot_write() {
            return Err(error);
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(RunnerError::Timeout);
        }
        match lines.recv_timeout(CANCEL_POLL.min(deadline - now)) {
            Ok(Ok(text)) => {
                let line: serde_json::Value = serde_json::from_str(&text)
                    .map_err(|_| RunnerError::Protocol("answer not understood".to_owned()))?;
                if line.get("progress").is_some() {
                    // From the text itself, so that a key given twice is refused too.
                    let line: ProgressLine = serde_json::from_str(&text)
                        .map_err(|_| RunnerError::Protocol("progress not understood".to_owned()))?;
                    if line.id != id {
                        // No other request can be in flight (#691): one is asked at a time, and one
                        // that is abandoned stops the model. Another id is a model not keeping to
                        // the protocol, and reading on would let it write without end.
                        return Err(RunnerError::Protocol("unexpected id".to_owned()));
                    }
                    let Some((check, report)) = progress.as_mut() else {
                        return Err(RunnerError::Protocol("progress not asked for".to_owned()));
                    };
                    report(check.take(&line.progress, line.done, line.total)?);
                    continue;
                }
                let answer: Answer = serde_json::from_value(line)
                    .map_err(|_| RunnerError::Protocol("answer not understood".to_owned()))?;
                if answer.sentences.is_none() && answer.text.is_none() && answer.error.is_none() {
                    return Err(RunnerError::Protocol("empty answer".to_owned()));
                }
                if answer.id != id {
                    // As for progress above (#691): no other request's answer can come.
                    return Err(RunnerError::Protocol("unexpected id".to_owned()));
                }
                if let Some(error) = answer.error {
                    return Err(RunnerError::Model(cut(&error, MAX_ERROR_CHARS)));
                }
                return Ok(answer);
            }
            Ok(Err(error)) => return Err(RunnerError::Protocol(format!("cannot read: {error}"))),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(cannot_write().unwrap_or_else(|| {
                    RunnerError::Protocol("ended without answering".to_owned())
                }))
            }
        }
    }
}

/// The first `chars` characters of `text`.
fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// Whether the pages contain the quote as the reader matches one (`locateQuote.ts`, shared as
/// `quote_locate`): white space runs count as one, case, accents and ligatures do not count, a
/// curly quote is a straight one, the space before a comma is not there, and spaces and `.,;:`
/// and quote marks at either end of the quote are not part of it (a model often copies the colon
/// of a "Label: value" line, ": Admitted: 2026-10-01"). A quote may be parts joined by "..."
/// that are found in order, and each part must be worth finding. The renderer places it exactly;
/// here a quote that is not there at all is enough to empty it.
fn quote_in(text: &str, quote: &str) -> bool {
    crate::quote_locate::is_located(text, quote)
}

/// At most this many words make a heading (see [`quote_is_heading`]).
const HEADING_WORDS: usize = 4;

/// Whether the quote is a heading of the pages rather than something they say: a whole line
/// on its own, of at most [`HEADING_WORDS`] words and no digit, that reads as a heading. A
/// line reads as one when it ends with a colon ("Follow-up:"), is in capitals ("DISCHARGE
/// SUMMARY"), or has a list or table under it: its next line with words is indented further
/// than it, a bullet or numbered ("Medications at discharge" over the medicines). A quote must support its
/// sentence, and a heading only names a part of the document; the reader would link the
/// sentence to it. A short finding on a line of its own ("No known allergies", "Non-smoker",
/// "Allergies: none") is no heading, nor is a line with a value in it ("Admitted:
/// 2026-10-01") or a sentence ("Hypertension is treated.").
fn quote_is_heading(text: &str, quote: &str) -> bool {
    // A quote joined from parts is no line of its own.
    let Some(quote) = crate::quote_locate::single_part(quote) else {
        return false;
    };
    if quote.split(' ').count() > HEADING_WORDS || quote.chars().any(char::is_numeric) {
        return false;
    }
    let lines: Vec<&str> = text.lines().collect();
    lines.iter().enumerate().any(|(at, line)| {
        let next = lines[at + 1..].iter().find(|next| !next.trim().is_empty());
        crate::quote_locate::folded_line(line) == quote && reads_as_heading(line, next.copied())
    })
}

/// Whether a short line reads as a heading, from its own shape and from the line with words
/// after it (see [`quote_is_heading`]).
fn reads_as_heading(line: &str, next: Option<&str>) -> bool {
    // In characters, so that any kind of space counts as one (a no-break space is 2 bytes).
    let indent = |text: &str| text.chars().take_while(|c| c.is_whitespace()).count();
    let line_indent = indent(line);
    let line = line.trim();
    if line.ends_with(['.', '!', '?']) {
        // A sentence on a line of its own says something.
        return false;
    }
    // Capitals need an upper-case letter: a script with no case (Chinese, Japanese, Korean,
    // Arabic, Hebrew) has none, so a sentence in it on a line of its own is no heading by this.
    let in_capitals = line.chars().any(char::is_uppercase) && !line.chars().any(char::is_lowercase);
    let over_a_list = next.is_some_and(|next| {
        let item = next.trim_start();
        let numbered = item
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .starts_with(['.', ')'])
            && item.starts_with(|c: char| c.is_ascii_digit());
        // PDF text often indents ordinary lines too: only a line indented further than this
        // one is under it.
        indent(next) > line_indent
            || item.starts_with(['-', '*', '\u{2022}', '\u{2013}'])
            || numbered
    });
    line.ends_with(':') || in_capitals || over_a_list
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The request line is the request's JSON and a newline, built in one buffer of its final
    /// size: text that escaping makes longer (quotes, control characters, a backslash) included.
    /// The function's own check (debug builds) fails if the buffer ever grew.
    #[test]
    fn the_request_line_is_the_json_and_a_newline_in_a_buffer_that_never_grew() {
        let request = serde_json::json!({
            "id": 7,
            "text": "FAKE \"quoted\" line\nwith a tab\t, a backslash \\ and \u{1} é. ".repeat(4096),
        });
        let line = request_line(&request).unwrap();
        let expected = serde_json::to_string(&request).unwrap() + "\n";
        assert_eq!(line.as_slice(), expected.as_bytes());
    }

    /// A card as a Qwen3.5 4B-like model's helper sends it (model limits). FAKE.
    fn card_json(context_made: u32) -> serde_json::Value {
        serde_json::json!({
            "architecture": "qwen35",
            "trainedContext": 262_144,
            "contextMade": context_made,
            "parameters": 4_330_000_000u64,
            "layers": 32,
            "vocabulary": 248_320,
            "recurrent": false,
            "hybrid": true
        })
    }

    #[test]
    fn a_hello_may_carry_a_card_and_it_is_kept_only_when_it_checks() {
        let base = serde_json::json!({
            "hello": HELLO,
            "model": { "name": "FAKE model", "sha256": "ab".repeat(32) }
        });
        // The stub (no model loaded) sends none.
        let hello: Hello = serde_json::from_value(base.clone()).unwrap();
        assert!(hello.card.is_none());
        let with = |card: serde_json::Value| {
            let mut line = base.clone();
            line["card"] = card;
            serde_json::from_value::<Hello>(line).unwrap().card
        };
        let kept = with(card_json(crate::model_helper::CONTEXT_TOKENS))
            .unwrap()
            .checked(crate::model_helper::CONTEXT_TOKENS);
        assert!(kept.is_ok());
        // A context larger than the one asked for is never trusted.
        let more = with(card_json(crate::model_helper::CONTEXT_TOKENS + 1))
            .unwrap()
            .checked(crate::model_helper::CONTEXT_TOKENS);
        assert_eq!(more, Err(crate::model_limits::CardRejected::ContextMade));
        // A card that is not one is no hello at all.
        let mut odd = base.clone();
        odd["card"] = serde_json::json!({ "architecture": "qwen35" });
        assert!(serde_json::from_value::<Hello>(odd).is_err());
        // A null card reads as none.
        assert!(with(serde_json::Value::Null).is_none());
    }

    #[test]
    fn a_runner_keeps_one_card_per_model_and_the_newest_cards() {
        let runner = Runner::new(idle_config());
        let card: crate::model_limits::ModelCard =
            serde_json::from_value(card_json(8_192)).unwrap();
        assert!(runner.card_for("a").is_none());
        runner.remember_card("a", card.clone());
        let smaller = crate::model_limits::ModelCard {
            context_made: 4_096,
            ..card.clone()
        };
        runner.remember_card("a", smaller.clone());
        assert_eq!(runner.card_for("a"), Some(smaller));
        for index in 0..MAX_CARDS {
            runner.remember_card(&format!("other {index}"), card.clone());
        }
        // The oldest went to make room.
        assert!(runner.card_for("a").is_none());
        assert_eq!(runner.card_for("other 0"), Some(card));
    }

    #[test]
    fn each_card_a_runner_keeps_is_handed_to_the_saver_and_a_runner_without_one_still_works() {
        let runner = Runner::new(idle_config());
        let card: crate::model_limits::ModelCard =
            serde_json::from_value(card_json(8_192)).unwrap();
        // No saver: kept for the session, as before.
        runner.remember_card("a", card.clone());
        assert_eq!(runner.card_for("a"), Some(card.clone()));
        let saved = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&saved);
        runner.set_card_saver(Box::new(move |sha256, card| {
            sink.lock().unwrap().push((sha256.to_owned(), card.clone()));
        }));
        runner.remember_card("b", card.clone());
        assert_eq!(saved.lock().unwrap().as_slice(), [("b".to_owned(), card)]);
    }

    #[test]
    fn a_summary_is_sized_as_the_call_sized_it_inline_before_the_extraction() {
        // The words around the pages (750), then three bytes a token of the pages, at most the
        // context; the answer's 600 (this candidate's answer allowance, raised from 400). The same
        // values the summary call built in place before `summary_request_size` was taken out of it.
        assert_eq!(summary_request_size(0), (750, 600));
        assert_eq!(summary_request_size(3), (751, 600));
        assert_eq!(summary_request_size(3_001), (1_751, 600));
        assert_eq!(
            summary_request_size(1_000_000),
            (crate::model_helper::CONTEXT_TOKENS, 600)
        );
        for bytes in [1, 2, 4, 100, 9_999, 22_326] {
            assert_eq!(
                summary_request_size(bytes),
                (
                    prompt_tokens(SUMMARY_PROMPT_TOKENS, bytes),
                    SUMMARY_ANSWER_TOKENS
                )
            );
        }
    }

    #[test]
    fn a_load_check_probe_never_waits_for_a_held_runner_or_uses_a_stale_claim() {
        let runner = Runner::new(idle_config());
        let claim = runner.current_ticket();
        let held = runner.sidecar.lock().unwrap();
        std::thread::scope(|scope| {
            let (send, receive) = std::sync::mpsc::channel();
            let probe = &runner;
            let worker = scope.spawn(move || send.send(probe.is_running_for(claim)).unwrap());
            let result = receive.recv_timeout(Duration::from_secs(1));
            // Release before asserting/joining, so a blocking-probe regression fails rather
            // than leaving the test waiting forever for its worker.
            drop(held);
            worker.join().unwrap();
            assert_eq!(result.unwrap(), None);
        });
        let held = runner.sidecar.lock().unwrap();
        let answer = runner.ticket();
        assert_eq!(runner.is_running_for(claim), None);
        drop(held);
        assert_eq!(runner.is_running_for(claim), None);
        assert_eq!(runner.is_running_for(answer), Some(false));
    }

    struct Fixed(Option<u64>);

    impl MemoryProbe for Fixed {
        fn available_bytes(&self) -> Option<u64> {
            self.0
        }
    }

    const GIB: u64 = 1024 * 1024 * 1024;

    fn model() -> ModelInfo {
        ModelInfo {
            name: "FAKE model".to_owned(),
            sha256: "0".repeat(64),
        }
    }

    #[test]
    fn mem_available_is_read_from_meminfo_in_kib() {
        let text = "MemTotal:       16000000 kB\nMemFree:         1000000 kB\nMemAvailable:    8000000 kB\n";
        assert_eq!(parse_mem_available(text), Some(8_000_000 * 1024));
        assert_eq!(parse_mem_available("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn the_budget_refuses_too_little_memory_and_memory_it_cannot_read() {
        assert_eq!(
            check_budget(3 * GIB, &Fixed(Some(8 * GIB))),
            Budget::Fits {
                available_bytes: 8 * GIB
            }
        );
        assert_eq!(
            check_budget(3 * GIB, &Fixed(Some(GIB))),
            Budget::Refused {
                needed_bytes: 3 * GIB,
                available_bytes: Some(GIB)
            }
        );
        assert_eq!(
            check_budget(3 * GIB, &Fixed(None)),
            Budget::Refused {
                needed_bytes: 3 * GIB,
                available_bytes: None
            }
        );
    }

    #[test]
    fn the_status_keeps_the_shape_the_renderer_reads_today() {
        assert_eq!(
            serde_json::to_value(RunnerStatus::NotInstalled).unwrap(),
            serde_json::json!({ "state": "notInstalled" })
        );
        assert_eq!(
            serde_json::to_value(RunnerStatus::Installed { model: model() }).unwrap(),
            serde_json::json!({ "state": "installed", "model": { "name": "FAKE model", "sha256": "0".repeat(64) } })
        );
        assert_eq!(
            serde_json::to_value(RunnerStatus::BudgetRefused {
                needed_bytes: 3 * GIB,
                available_bytes: None
            })
            .unwrap(),
            serde_json::json!({ "state": "budgetRefused", "neededBytes": 3 * GIB, "availableBytes": null })
        );
        assert_eq!(
            serde_json::to_value(RunnerStatus::Ready { model: model() }).unwrap()["state"],
            "ready"
        );
    }

    #[test]
    fn a_quote_is_found_whatever_the_whitespace_and_an_empty_one_is_not() {
        assert!(quote_in("The  blood\ntest was normal.", "blood test was"));
        assert!(!quote_in("The blood test was normal.", "blood work"));
        assert!(!quote_in("Anything.", "   "));
        // As the reader matches: the ends' punctuation and the case do not count.
        let letter = "Admitted: 2026-10-01\nIt lasts 3 to 5 minutes and settles with rest.";
        assert!(quote_in(letter, ": Admitted: 2026-10-01"));
        assert!(quote_in(
            letter,
            "\"it lasts 3 to 5 minutes and settles with rest\""
        ));
        assert!(quote_in(letter, "settles with rest.;"));
        assert!(quote_in(letter, "“Admitted: 2026-10-01”"));
        assert!(!quote_in(letter, ": Discharged: 2026-10-01"));
        assert!(!quote_in(letter, " :.;'\" "));
        // Inside the quote, the words still have to be there as written.
        assert!(!quote_in(letter, "lasts 3 to 6 minutes"));
    }

    #[test]
    fn a_quote_is_found_in_a_pdfs_text_as_the_reader_finds_it() {
        // A FAKE letter as a PDF's text layer gives it: ligature characters (U+FB01, U+FB03), a
        // comma at the start of a wrapped line, a micro sign (U+00B5), the Bloods line before
        // the Diagnosis line. The reader links each of these quotes; the gate must keep them.
        let letter = "Bloods (3 November 2026): hemoglobin 101 g/L, ferritin 5 \u{b5}g/L\n\
            Diagnosis\nCeliac disease, con\u{fb01}rmed by biopsy\n, with iron de\u{fb01}ciency anemia\n\
            Referral to our clinic dietitian, Robin FAKE-Dietwell; the dietitian's o\u{fb03}ce\n\
            will call within 2\nweeks.";
        for quote in [
            "Celiac disease, confirmed by biopsy, with iron deficiency anemia",
            "Celiac disease, con\u{fb01}rmed by biopsy , with iron de\u{fb01}ciency anemia",
            "hemoglobin 101 g/L, ferritin 5 \u{3bc}g/L",
            "the dietitian\u{2019}s office will call within 2 weeks",
            "Referral to our clinic dietitian, Robin FAKE-Dietwell; the dietitian's office will call within 2 weeks.",
            // Parts joined by dots, found in order (the Bloods line is first in this letter).
            "hemoglobin 101 g/L, ferritin 5 \u{b5}g/L ... Celiac disease, confirmed by biopsy",
            "hemoglobin 101 g/L\u{2026}Celiac disease, confirmed by biopsy",
        ] {
            assert!(quote_in(letter, quote), "{quote}");
            assert!(!quote_is_heading(letter, quote), "{quote}");
        }
        // Still not found: a word that is not in the letter, parts out of order, a part that is
        // too short to mean one place, a made-up quote.
        for quote in [
            "Referral to our clinic dietitian, Robin FAKE-Dietwell; the dietitian's office will phone within 2 weeks.",
            "Celiac disease, confirmed by biopsy ... hemoglobin 101 g/L, ferritin 5 \u{b5}g/L",
            "hemoglobin ... Celiac disease, confirmed by biopsy",
            "The patient must start steroids immediately.",
        ] {
            assert!(!quote_in(letter, quote), "{quote}");
        }
    }

    #[test]
    fn a_heading_is_a_heading_whatever_its_ligatures_and_a_joined_quote_is_none() {
        let letter = "De\u{fb01}nite plan:\nBlood tests in 1 week.\nFollow-up in this clinic.";
        assert!(quote_is_heading(letter, "Definite plan"));
        assert!(quote_is_heading(letter, "\"Definite plan:\""));
        assert!(!quote_is_heading(
            letter,
            "Definite plan ... Follow-up in this clinic"
        ));
    }

    #[test]
    fn a_quote_that_is_only_a_heading_is_one_and_a_line_with_a_value_is_not() {
        let summary = "DISCHARGE SUMMARY\n\nMedications at discharge\n\n  Ticagrelor  90 mg twice daily  NEW\n\
                       Follow-up:\nBlood tests in 1 week.\nAdmitted: 2026-10-01\n\
                       Instructions to the patient\n- Weigh yourself every morning.\n\
                       Diagnoses\n1. Heart attack\nHypertension is treated.";
        // Indented itself, a heading still has its table under it when that is deeper.
        let indented = "  Medications at discharge\n      Ticagrelor  90 mg twice daily  NEW";
        assert!(quote_is_heading(indented, "Medications at discharge"));
        assert!(!quote_is_heading(
            "  Medications at discharge\n  Ticagrelor  90 mg twice daily  NEW",
            "Medications at discharge"
        ));
        for heading in [
            "Discharge summary",
            "Medications at discharge",
            "medications at discharge:",
            "Follow-up",
            "\u{201C}Instructions to the patient\u{201D}",
            "Diagnoses",
        ] {
            assert!(quote_is_heading(summary, heading), "{heading}");
        }
        for content in [
            // A value, words of a longer line, or a sentence.
            ": Admitted: 2026-10-01",
            "Ticagrelor 90 mg twice daily",
            "Medications",
            "Hypertension is treated.",
            "Blood tests in 1 week.",
            "",
        ] {
            assert!(!quote_is_heading(summary, content), "{content}");
        }
    }

    #[test]
    fn a_sentence_in_a_script_without_case_on_a_line_of_its_own_keeps_its_quote() {
        // FAKE sentences, each with no ASCII digit, on a line of their own under a title line.
        // Such a line has no lower-case letter, but no upper-case one either: it is no heading
        // "in capitals", so its sentence keeps its quote (and with it its source and its checks).
        for (title, sentence) in [
            ("\u{51FA}\u{9662}\u{987B}\u{77E5}", "\u{8BF7}\u{5728}\u{5BB6}\u{4F11}\u{606F}\u{FF0C}\u{591A}\u{559D}\u{6C34}\u{3002}"),
            ("\u{9000}\u{9662}\u{6642}\u{306E}\u{6CE8}\u{610F}", "\u{81EA}\u{5B85}\u{3067}\u{5B89}\u{9759}\u{306B}\u{3057}\u{3066}\u{304F}\u{3060}\u{3055}\u{3044}"),
            // Korean, Arabic, Hebrew.
            ("\u{D1F4}\u{C6D0} \u{C548}\u{B0B4}", "\u{C9D1}\u{C5D0}\u{C11C} \u{C26C}\u{C138}\u{C694}"),
            ("\u{62A}\u{639}\u{644}\u{64A}\u{645}\u{627}\u{62A} \u{627}\u{644}\u{62E}\u{631}\u{648}\u{62C}", "\u{627}\u{633}\u{62A}\u{631}\u{62D} \u{641}\u{64A} \u{627}\u{644}\u{645}\u{646}\u{632}\u{644}"),
            ("\u{5D4}\u{5D5}\u{5E8}\u{5D0}\u{5D5}\u{5EA} \u{5E9}\u{5D7}\u{5E8}\u{5D5}\u{5E8}", "\u{5E0}\u{5D5}\u{5D7}\u{5D5} \u{5D1}\u{5D1}\u{5D9}\u{5EA}"),
        ] {
            let letter = format!("{title}\n{sentence}\nFAKE end.");
            assert!(!quote_is_heading(&letter, sentence), "{sentence}");
            assert!(quote_in(&letter, sentence), "{sentence}");
            assert!(!reads_as_heading(sentence, Some("FAKE end.")), "{sentence}");
        }
    }

    #[test]
    fn a_line_in_real_capitals_is_still_a_heading_and_a_line_of_symbols_is_not() {
        let letter = "DISCHARGE SUMMARY\nBlood tests in 1 week.\nSORTIE DE L'H\u{D4}PITAL\nRepos \u{E0} la maison.\n\u{412}\u{42B}\u{41F}\u{418}\u{421}\u{41A}\u{410}\nFAKE text.\n***\nFAKE more text.";
        for heading in [
            "Discharge summary",
            "Sortie de l'h\u{F4}pital",
            "\u{432}\u{44B}\u{43F}\u{438}\u{441}\u{43A}\u{430}",
        ] {
            assert!(quote_is_heading(letter, heading), "{heading}");
        }
        // Capitals with a digit are not a heading (as before); neither is a line with no letter.
        assert!(!quote_is_heading("DISCHARGE 2026\nFAKE.", "Discharge 2026"));
        assert!(!reads_as_heading("***", None));
        assert!(!reads_as_heading("12 / 34 - 56", None));
        assert!(reads_as_heading("DISCHARGE SUMMARY", None));
        // A mixed-case line is not capitals; a colon or a list under it still makes a heading.
        assert!(!reads_as_heading("Discharge Summary", None));
        assert!(reads_as_heading("\u{51FA}\u{9662}\u{987B}\u{77E5}:", None));
        assert!(reads_as_heading(
            "\u{51FA}\u{9662}\u{987B}\u{77E5}",
            Some("- FAKE item")
        ));
    }

    #[test]
    fn a_short_finding_on_a_line_of_its_own_keeps_its_quote() {
        // Each finding as its own line, then as its own paragraph, and over a sentence.
        let findings = [
            "No known allergies",
            "Allergies: none",
            "Lives alone",
            "Non-smoker",
            "Normal sinus rhythm",
            "No acute distress",
        ];
        let lines = format!(
            "Social history\n{}\nPlan as discussed.",
            findings.join("\n")
        );
        let paragraphs = format!("{}\n\nPlan as discussed.", findings.join("\n\n"));
        // PDF text often indents every line alike: one as deep as the line before is not under it.
        let indented = format!(
            "  Social history\n  {}\n  Plan as discussed.",
            findings.join("\n  ")
        );
        // Spaces of other kinds count as one each: a no-break or ideographic space under a
        // plain one is no deeper.
        let mixed = format!(
            " {}\n\u{a0}Lives alone\n  Non-smoker\n\u{3000}Plan as discussed.",
            findings[0]
        );
        assert!(!quote_is_heading(&mixed, findings[0]));
        assert!(!quote_is_heading(&mixed, "Non-smoker"));
        for text in [&lines, &paragraphs, &indented] {
            for finding in findings {
                assert!(quote_in(text, finding), "{finding}");
                assert!(!quote_is_heading(text, finding), "{finding} in {text:?}");
            }
        }
    }

    #[test]
    fn an_answer_limit_grows_with_its_request_between_its_floor_and_ceiling() {
        let fixed = AnswerLimit::fixed(Duration::from_secs(7));
        assert_eq!(fixed.for_request(0, 0), Duration::from_secs(7));
        assert_eq!(
            fixed.for_request(u32::MAX, u32::MAX),
            Duration::from_secs(7)
        );
        let scaled = AnswerLimit {
            fixed: Duration::from_secs(30),
            per_prompt_token: Duration::from_millis(150),
            per_answer_token: Duration::from_millis(600),
            floor: Duration::from_secs(300),
            ceiling: Duration::from_secs(1200),
        };
        assert_eq!(scaled.for_request(0, 0), Duration::from_secs(300));
        assert_eq!(
            scaled.for_request(2_000, 350),
            Duration::from_secs(30 + 300 + 210)
        );
        // No overflow: the ceiling.
        assert_eq!(
            scaled.for_request(u32::MAX, u32::MAX),
            Duration::from_secs(1200)
        );
    }

    #[test]
    fn a_prompt_is_estimated_long_from_its_bytes_and_never_past_the_context() {
        assert_eq!(prompt_tokens(750, 0), 750);
        assert_eq!(prompt_tokens(750, 3_563), 750 + 1_188);
        assert_eq!(
            prompt_tokens(750, usize::MAX),
            crate::model_helper::CONTEXT_TOKENS
        );
    }

    #[test]
    fn a_new_request_forgets_the_last_answers_stats() {
        let runner = Runner::new(idle_config());
        *runner.last_stats.lock().unwrap() = Some(crate::model_helper::Stats::default());
        // Not running: the request fails, and leaves no stats from the one before.
        assert!(matches!(
            runner.explain(runner.ticket(), "FAKE", "FAKE context", "en"),
            Err(RunnerError::NotRunning)
        ));
        assert_eq!(runner.last_stats(), None);
    }

    #[test]
    fn proc_stat_gives_busy_and_all_processor_time() {
        let stat = "cpu  100 5 50 800 20 3 2 0 0 0\ncpu0 50 2 25 400 10 1 1 0 0 0\nintr 1\n";
        assert_eq!(
            parse_proc_stat(stat),
            Some(CpuTimes {
                busy: 100 + 5 + 50 + 3 + 2,
                total: 100 + 5 + 50 + 3 + 2 + 800 + 20
            })
        );
        assert_eq!(parse_proc_stat("cpu0 1 2 3 4 5 6 7 8"), None);
        assert_eq!(parse_proc_stat("cpu 1 2 3"), None);
        assert_eq!(parse_proc_stat("cpu 1 2 x 4 5 6 7 8"), None);
        assert_eq!(parse_proc_stat(""), None);
    }

    #[test]
    fn the_busy_share_comes_from_two_samples() {
        let at = |busy, total| CpuTimes { busy, total };
        assert_eq!(busy_share(at(100, 1_000), at(400, 1_600)), Some(0.5));
        assert_eq!(busy_share(at(100, 1_000), at(100, 1_600)), Some(0.0));
        // Nothing elapsed, or a counter that went back: unknown.
        assert_eq!(busy_share(at(100, 1_000), at(100, 1_000)), None);
        assert_eq!(busy_share(at(400, 1_600), at(100, 1_000)), None);
        #[cfg(any(target_os = "linux", windows))]
        assert!(sample_busy_share().is_some_and(|busy| (0.0..=1.0).contains(&busy)));
    }

    #[test]
    fn an_answer_is_written_on_fewer_threads_when_the_computer_is_busy() {
        // Six cores, at most four threads: four while a quarter of the computer is busy.
        assert_eq!(generation_threads(4, 6, None), 4);
        assert_eq!(generation_threads(4, 6, Some(0.1)), 4);
        assert_eq!(generation_threads(4, 6, Some(0.25)), 4);
        assert_eq!(generation_threads(4, 6, Some(0.26)), 2);
        assert_eq!(generation_threads(4, 6, Some(1.0)), 2);
        // Kept to four of the computer's cores, at most three: the same share counts on them.
        assert_eq!(generation_threads(3, 4, Some(0.1)), 3);
        assert_eq!(generation_threads(3, 4, Some(0.15)), 2);
        // Never more than the most; a share out of range is taken at its bound.
        assert_eq!(generation_threads(1, 2, Some(0.95)), 1);
        assert_eq!(generation_threads(4, 6, Some(-1.0)), 4);
        assert_eq!(generation_threads(4, 6, Some(7.0)), 2);
    }

    #[test]
    fn answers_are_written_on_three_threads_or_all_of_a_smaller_helpers() {
        assert_eq!(FIXED_ANSWER_THREADS, Some(3));
        // Six or more cores (helper 4), four (3), three (2), two (1): never more than the helper.
        assert_eq!(answer_threads(4), Some(3));
        assert_eq!(answer_threads(3), Some(3));
        assert_eq!(answer_threads(2), Some(2));
        assert_eq!(answer_threads(1), Some(1));
        assert_eq!(answer_threads(0), Some(1));
    }

    fn idle_config() -> RunnerConfig {
        RunnerConfig {
            command: PathBuf::from("/nonexistent/FAKE-model"),
            args: Vec::new(),
            needed_bytes: GIB,
            start_timeout: Duration::from_secs(1),
            answer_limit: AnswerLimit::fixed(Duration::from_secs(1)),
            memory_limit_bytes: None,
            expected_model: None,
            model_file: None,
            sandboxed: false,
            generation_threads: None,
        }
    }

    #[test]
    fn a_newer_ticket_ends_an_older_one_of_the_same_runner_only() {
        let runner = Runner::new(idle_config());
        let other = Runner::new(idle_config());
        let first = runner.ticket();
        assert!(runner.is_current(first));
        let second = runner.ticket();
        assert!(!runner.is_current(first));
        assert!(runner.is_current(second));
        // The other runner's claims are its own.
        let elsewhere = other.ticket();
        assert!(runner.is_current(second));
        assert!(other.is_current(elsewhere));
        assert!(!runner.is_current(elsewhere));
        runner.cancel_all();
        assert!(!runner.is_current(second));
        assert!(other.is_current(elsewhere));
    }

    #[test]
    fn a_command_that_is_not_an_absolute_path_is_refused_before_the_budget() {
        let mut config = idle_config();
        config.command = PathBuf::from("python3");
        let runner = Runner::new(config);
        assert_eq!(
            runner.start(&Fixed(Some(8 * GIB))),
            Err(RunnerError::Start(
                "command must be an absolute path".to_owned()
            ))
        );
        assert!(matches!(runner.status(), RunnerStatus::Failed { .. }));
    }

    #[test]
    fn a_failed_status_names_the_kind_of_failure_and_carries_none_of_its_words() {
        let words =
            "FAKE /home/jamie/Documents/Lab result for Jamie Patient.pdf: permission denied";
        for (error, code) in [
            (RunnerError::Start(words.to_owned()), "start"),
            (RunnerError::Protocol(words.to_owned()), "protocol"),
            (RunnerError::Model(words.to_owned()), "model"),
            (
                RunnerError::Budget {
                    needed_bytes: 1,
                    available_bytes: None,
                },
                "budget",
            ),
            (RunnerError::NotRunning, "not_running"),
            (RunnerError::Cancelled, "cancelled"),
            (RunnerError::Timeout, "timeout"),
            (RunnerError::SummaryTooLarge, "summary_too_large"),
        ] {
            assert_eq!(error.code(), code);
            let said = serde_json::to_string(&RunnerStatus::Failed {
                reason: error.code(),
            })
            .unwrap();
            assert_eq!(said, format!(r#"{{"state":"failed","reason":"{code}"}}"#));
        }
        // Through the runner itself: a start that fails for a reason with words in it.
        for failing in [
            RunnerError::Start(words.to_owned()),
            RunnerError::Protocol(words.to_owned()),
            RunnerError::Model(words.to_owned()),
        ] {
            let runner = Runner::new(idle_config());
            let failing_for = failing.clone();
            assert_eq!(
                runner.start_with(&Fixed(Some(8 * GIB)), move || Err(failing_for)),
                Err(failing.clone())
            );
            let said = serde_json::to_string(&runner.status()).unwrap();
            assert!(said.contains(r#""state":"failed""#), "{said}");
            for leaked in [
                "FAKE",
                "jamie",
                "Jamie",
                "/home",
                "Lab result",
                "permission",
            ] {
                assert!(!said.contains(leaked), "{leaked} in {said}");
            }
        }
        // And a process that cannot be started at all (the operating system's own words).
        let runner = Runner::new(idle_config());
        let error = runner.start(&Fixed(Some(8 * GIB))).unwrap_err();
        let said = serde_json::to_string(&runner.status()).unwrap();
        assert_eq!(
            said,
            format!(r#"{{"state":"failed","reason":"{}"}}"#, error.code())
        );
        assert!(!said.contains("nonexistent") && !said.contains("FAKE-model"));
    }

    #[test]
    fn a_lock_with_no_runner_installed_has_nothing_to_stop() {
        // Other tests may install one meanwhile; this only proves the call
        // is safe either way.
        on_lock();
    }

    /// The fake model, through the Python on the test machine (Linux and
    /// macOS CI runners have it; Windows is not where the model runs yet).
    #[cfg(unix)]
    mod with_the_fake_model {
        use super::*;

        const TEXT: &str =
            "The blood test was normal. The next visit is in June. Take one tablet each morning.";

        /// The interpreter, found once on PATH: the runner wants an absolute
        /// path.
        fn python3() -> PathBuf {
            let path = std::env::var_os("PATH").expect("PATH");
            std::env::split_paths(&path)
                .map(|dir| dir.join("python3"))
                .find(|candidate| candidate.is_file())
                .expect("python3 on PATH")
        }

        fn config(fake_args: &[&str], needed_bytes: u64) -> RunnerConfig {
            let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/local-runner/fake-model.py");
            let mut args = vec![script.into_os_string()];
            args.extend(fake_args.iter().map(OsString::from));
            RunnerConfig {
                command: python3(),
                args,
                needed_bytes,
                start_timeout: Duration::from_secs(10),
                answer_limit: AnswerLimit::fixed(Duration::from_secs(10)),
                memory_limit_bytes: None,
                expected_model: None,
                model_file: None,
                sandboxed: false,
                generation_threads: None,
            }
        }

        /// The text on page 0, and a page 2 the fake model reads only when asked to.
        fn request() -> SummaryRequest {
            SummaryRequest {
                lang: "en".to_owned(),
                pages: vec![
                    Page {
                        index: 0,
                        text: TEXT.to_owned(),
                    },
                    Page {
                        index: 2,
                        text: "FAKE page three says the clinic phoned.".to_owned(),
                    },
                ],
                max_sentences: 5,
            }
        }

        /// A rule the fake model's two sentences leave out (it is the document's third).
        const RULE: &str = "If chest pain returns or you have trouble breathing, call 911 now.";

        /// One page the fake model sums up in two sentences: an order over a hedged quote ("As
        /// needed you"), and a lab value whose word the glossary explains. The get-help rule
        /// after them is not carried.
        fn checked_request(lang: &str) -> SummaryRequest {
            SummaryRequest {
                lang: lang.to_owned(),
                pages: vec![Page {
                    index: 0,
                    text: format!(
                        "As needed you must take one tablet. The creatinine was 120 µmol/L. {RULE}"
                    ),
                }],
                max_sentences: 2,
            }
        }

        const ORDER: &str = "In short: As needed you must take one tablet.";

        #[test]
        fn an_english_summary_adds_the_missing_rule_and_quotes_a_hedged_order() {
            let runner = Runner::new(config(&[], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner
                .summarize(runner.ticket(), &checked_request("en"))
                .unwrap();
            let texts: Vec<&str> = summary.sentences.iter().map(|s| s.text.as_str()).collect();
            // K20: the rule left out is added as the document's own words, and named.
            let rule_at = texts
                .iter()
                .position(|text| *text == crate::safety::quoted(RULE))
                .unwrap_or_else(|| panic!("no rule in {texts:?}"));
            assert!(summary
                .fallbacks
                .iter()
                .any(|f| f.index == rule_at && f.before.is_none()));
            // K21: the "must" over a hedged quote is shown as the quote, and named with its words.
            let order_at = summary
                .sentences
                .iter()
                .position(|s| s.quote == "As needed you")
                .unwrap();
            assert_eq!(texts[order_at], crate::safety::quoted("As needed you"));
            assert!(summary.fallbacks.contains(&crate::safety::Fallback {
                check: "obligation-hedged",
                index: order_at,
                before: Some(ORDER.to_owned()),
                after: crate::safety::quoted("As needed you"),
            }));
            assert_eq!(summary.sentences.len(), 3);
        }

        #[test]
        fn a_summary_explains_a_medical_word_in_its_own_sentence_only() {
            let runner = Runner::new(config(&[], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner
                .summarize(runner.ticket(), &checked_request("en"))
                .unwrap();
            let texts: Vec<&str> = summary.sentences.iter().map(|s| s.text.as_str()).collect();
            // K19: the lab word gets its plain explanation; no other sentence is changed by it.
            let lab_at = summary
                .sentences
                .iter()
                .position(|s| s.quote == "The creatinine was")
                .unwrap();
            assert!(
                texts[lab_at].starts_with("In short: The creatinine (a waste product"),
                "{}",
                texts[lab_at]
            );
            assert_eq!(summary.explained.len(), 1);
            assert_eq!(summary.explained[0].index, lab_at);
            assert_eq!(summary.explained[0].terms[0], "creatinine");
            assert_eq!(
                summary.explained[0].before,
                "In short: The creatinine was 120 µmol/L."
            );
        }

        #[test]
        fn an_order_with_no_located_quote_is_named_but_kept_as_written() {
            let runner = Runner::new(config(&["--unlocated"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner
                .summarize(runner.ticket(), &checked_request("en"))
                .unwrap();
            let order_at = summary
                .sentences
                .iter()
                .position(|s| s.text == ORDER)
                .expect("the order is kept as written");
            assert!(summary.fallbacks.contains(&crate::safety::Fallback {
                check: "obligation-unsourced",
                index: order_at,
                before: Some(ORDER.to_owned()),
                after: ORDER.to_owned(),
            }));
        }

        #[test]
        fn a_summary_not_in_english_gets_no_rule_or_order_checks() {
            let runner = Runner::new(config(&[], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner
                .summarize(runner.ticket(), &checked_request("fr"))
                .unwrap();
            assert!(summary.fallbacks.is_empty());
            assert_eq!(summary.sentences.len(), 2);
            assert_eq!(summary.sentences[0].text, ORDER);
        }

        #[test]
        fn a_load_check_stops_the_model_only_while_its_claim_stands() {
            let runner = Runner::new(config(&[], GIB));
            let check = runner.current_ticket();
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            // An answer asked since has a newer claim: the model stays for it.
            let answer = runner.ticket();
            assert_eq!(runner.stop_if_current(check, || ()), CheckStop::Claimed);
            assert!(runner.is_running());
            assert!(runner.is_current(answer));
            // Taking the claim in force ends none; under it, the model stops.
            let check = runner.current_ticket();
            assert!(runner.is_current(answer));
            // Held for a moment by something else: nothing is done, and the caller's locks
            // are released all the same.
            {
                let _held = runner.sidecar.lock().unwrap();
                let mut released = false;
                assert_eq!(
                    runner.stop_if_current(check, || released = true),
                    CheckStop::Held
                );
                assert!(released);
            }
            assert!(runner.is_running());
            let mut released = false;
            assert_eq!(
                runner.stop_if_current(check, || released = true),
                CheckStop::Stopped
            );
            assert!(released);
            assert!(!runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Installed { .. }));
        }

        #[test]
        fn starts_answers_with_located_quotes_and_stops() {
            let runner = Runner::new(config(&[], GIB));
            let model = runner.start(&Fixed(Some(8 * GIB))).unwrap();
            assert_eq!(model.name, "FAKE model");
            assert!(runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Ready { .. }));

            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!(summary.sentences.len(), 3);
            assert_eq!(summary.unlocated, 0);
            assert_eq!((summary.last_page, summary.last_page_cut), (0, false));
            for sentence in &summary.sentences {
                assert!(TEXT.contains(&sentence.quote), "{}", sentence.quote);
                assert!(sentence.text.starts_with("In short: "));
            }
            assert_eq!(summary.model, model);
            assert!(matches!(runner.status(), RunnerStatus::Ready { .. }));

            // No more sentences than asked for.
            let two = runner
                .summarize(
                    runner.ticket(),
                    &SummaryRequest {
                        max_sentences: 2,
                        ..request()
                    },
                )
                .unwrap();
            assert_eq!(two.sentences.len(), 2);
            assert_eq!(two.unlocated, 0);

            let (explained, attributed) = runner
                .explain(
                    runner.ticket(),
                    "tablet",
                    "Take one tablet each morning.",
                    "en",
                )
                .unwrap();
            assert!(explained.starts_with("FAKE: tablet"));
            assert_eq!(attributed, model);

            // A second start while it runs keeps the same process.
            let again = runner.start(&Fixed(Some(8 * GIB))).unwrap();
            assert_eq!(again, model);

            runner.stop();
            assert!(!runner.is_running());
            assert_eq!(runner.status(), RunnerStatus::Installed { model });
            assert_eq!(
                runner.summarize(runner.ticket(), &request()),
                Err(RunnerError::NotRunning)
            );
        }

        fn step(stage: Stage, done: u32, total: u32) -> Progress {
            Progress { stage, done, total }
        }

        /// #691: one request is asked at a time and an abandoned one stops the model, so a line of
        /// another request's id, progress or answer, is a model off the protocol: the request fails
        /// and the model stops. It used to be skipped, so a model could write such lines without end.
        #[test]
        fn a_line_with_another_requests_id_fails_the_request_and_stops_the_model() {
            // The control: the same model without the stray line answers.
            let plain = Runner::new(config(&[], GIB));
            plain.start(&Fixed(Some(8 * GIB))).unwrap();
            assert!(plain.summarize(plain.ticket(), &request()).is_ok());
            for flag in ["--progress-other", "--answer-other"] {
                let runner = Runner::new(config(&[flag], GIB));
                runner.start(&Fixed(Some(8 * GIB))).unwrap();
                assert_eq!(
                    runner.summarize(runner.ticket(), &request()),
                    Err(RunnerError::Protocol("unexpected id".to_owned())),
                    "{flag}"
                );
                assert!(!runner.is_running(), "{flag}");
            }
        }

        /// #691: a model that writes while nobody asked is held to a few waiting lines (its writes
        /// then stop on a full pipe, so the app's memory does not grow with them), and its next
        /// request is refused and the model stopped.
        #[test]
        fn a_model_that_writes_unasked_is_held_up_then_refused_and_stopped() {
            let dir = tempfile::tempdir().unwrap();
            let done = dir.path().join("all-written");
            let done_arg = done.to_str().unwrap().to_owned();
            // 64 lines of 1 MiB: far more than LINE_QUEUE lines and a pipe's worth together.
            let runner = Runner::new(config(&["--chatter", "64", &done_arg], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            std::thread::sleep(Duration::from_secs(2));
            // Held up: an unbounded queue would have taken all 64 by now, and the file would be there.
            assert!(!done.exists(), "the model's unasked writes were all taken");
            assert_eq!(
                runner.summarize(runner.ticket(), &request()),
                Err(RunnerError::Protocol(
                    "wrote without being asked".to_owned()
                ))
            );
            assert!(!runner.is_running());
        }

        #[test]
        fn a_summarys_progress_comes_in_order_and_the_answer_is_the_same_without_it() {
            let plain = Runner::new(config(&[], GIB));
            plain.start(&Fixed(Some(8 * GIB))).unwrap();
            let without = plain.summarize(plain.ticket(), &request()).unwrap();
            // (Another request's line fails the request instead: see #691's tests below.)
            let runner = Runner::new(config(&["--progress"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let mut seen = Vec::new();
            let with = runner
                .summarize_with_progress(runner.ticket(), &request(), &mut |p| seen.push(p))
                .unwrap();
            assert_eq!(with, without);
            assert_eq!(
                seen,
                [
                    step(Stage::Reading, 512, 1100),
                    step(Stage::Reading, 1024, 1100),
                    step(Stage::Reading, 1100, 1100),
                    // Of the request's cap (5), not of the sentences written (3).
                    step(Stage::Writing, 1, 5),
                    step(Stage::Writing, 2, 5),
                    step(Stage::Writing, 3, 5),
                    step(Stage::Checking, 1, 1),
                ]
            );
            // Asked without a listener, the same lines are taken and the same answer given.
            assert_eq!(
                runner.summarize(runner.ticket(), &request()).unwrap(),
                without
            );
            // A model that says nothing of its progress is answered as before: checking only.
            let mut quiet = Vec::new();
            let again = plain
                .summarize_with_progress(plain.ticket(), &request(), &mut |p| quiet.push(p))
                .unwrap();
            assert_eq!(again, without);
            assert_eq!(quiet, [step(Stage::Checking, 1, 1)]);
        }

        #[test]
        fn a_progress_line_that_breaks_the_contract_is_a_protocol_error_and_stops_the_model() {
            // (after the fake's own valid reading lines, ID: the request's id, line)
            let cases = [
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":1,"total":2,"text":"FAKE"}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":1,"total":2,"id":ID}"#,
                ),
                (false, r#"{"id":ID,"progress":"reading","done":1}"#),
                (false, r#"{"progress":"reading","done":1,"total":2}"#),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":1.5,"total":2}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":-1,"total":2}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":"1","total":2}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":3,"total":2}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":0,"total":0}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"reading","done":1,"total":9000}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"checking","done":1,"total":1}"#,
                ),
                (
                    false,
                    r#"{"id":ID,"progress":"thinking","done":1,"total":1}"#,
                ),
                (false, r#"{"id":ID,"progress":1,"done":1,"total":1}"#),
                (false, r#"{"id":ID,"progress":null,"done":1,"total":1}"#),
                (
                    false,
                    r#"{"id":ID,"progress":"writing","done":1,"total":5}"#,
                ),
                (
                    true,
                    r#"{"id":ID,"progress":"reading","done":1100,"total":1100}"#,
                ),
                (
                    true,
                    r#"{"id":ID,"progress":"reading","done":1101,"total":1200}"#,
                ),
                (
                    true,
                    r#"{"id":ID,"progress":"writing","done":1,"total":10}"#,
                ),
                (true, r#"{"id":ID,"progress":"writing","done":6,"total":5}"#),
                (
                    true,
                    "{\"id\":ID,\"progress\":\"writing\",\"done\":2,\"total\":5}\n\
                     {\"id\":ID,\"progress\":\"writing\",\"done\":2,\"total\":5}",
                ),
                (
                    true,
                    "{\"id\":ID,\"progress\":\"writing\",\"done\":1,\"total\":5}\n\
                     {\"id\":ID,\"progress\":\"reading\",\"done\":1100,\"total\":1100}",
                ),
            ];
            for (after_reading, line) in cases {
                let mut args = vec!["--progress-line", line];
                if after_reading {
                    args.insert(0, "--progress");
                }
                let runner = Runner::new(config(&args, GIB));
                runner.start(&Fixed(Some(8 * GIB))).unwrap();
                let mut seen = Vec::new();
                let outcome =
                    runner.summarize_with_progress(runner.ticket(), &request(), &mut |p| {
                        seen.push(p)
                    });
                assert!(
                    matches!(outcome, Err(RunnerError::Protocol(_))),
                    "{line}: {outcome:?}"
                );
                assert!(!runner.is_running(), "{line}");
                // Nothing after the reading the fake did right, and never the checks.
                assert!(
                    seen.iter().all(|p| p.stage != Stage::Checking),
                    "{line}: {seen:?}"
                );
            }
        }

        #[test]
        fn an_explanation_takes_no_progress_line() {
            let runner = Runner::new(config(&["--progress"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let outcome = runner.explain(runner.ticket(), "tablet", TEXT, "en");
            assert_eq!(
                outcome,
                Err(RunnerError::Protocol("progress not asked for".to_owned()))
            );
        }

        #[test]
        fn progress_neither_extends_the_time_limit_nor_holds_off_a_cancel() {
            // Reading lines every 0.1 s, forever, and no answer.
            let timed = Runner::new(RunnerConfig {
                answer_limit: AnswerLimit::fixed(Duration::from_millis(800)),
                ..config(&["--progress-every", "0.1"], GIB)
            });
            timed.start(&Fixed(Some(8 * GIB))).unwrap();
            let mut seen = 0;
            let began = Instant::now();
            let outcome =
                timed.summarize_with_progress(timed.ticket(), &request(), &mut |_| seen += 1);
            assert_eq!(outcome, Err(RunnerError::Timeout));
            assert!(seen >= 2, "{seen}");
            assert!(began.elapsed() < Duration::from_secs(5));
            assert!(!timed.is_running());

            let runner = Arc::new(Runner::new(config(&["--progress-every", "0.1"], GIB)));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let ticket = runner.ticket();
            let canceller = {
                let runner = Arc::clone(&runner);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(400));
                    runner.cancel_all();
                })
            };
            let mut seen = 0;
            let began = Instant::now();
            let outcome = runner.summarize_with_progress(ticket, &request(), &mut |_| seen += 1);
            canceller.join().unwrap();
            assert_eq!(outcome, Err(RunnerError::Cancelled));
            assert!(seen >= 1, "{seen}");
            assert!(began.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
        }

        #[test]
        fn ownership_an_admitted_old_worker_cannot_change_a_new_answers_helper() {
            // Pause A after admission, before start, then admit B either in
            // the same session or after locking and unlocking. Resume A only
            // after B has a resident helper, stats and its own waiting watch.
            for next_session in [false, true] {
                let runner = Arc::new(Runner::new(config(&[], GIB)));
                let idle = Arc::new(crate::idle::IdleDeadline::new(Instant::now()));
                idle.arm(Instant::now());
                let origin = idle.answer_origin().unwrap();
                let (old_hold, old_ticket) = idle
                    .admit_answer(origin, Duration::from_secs(1200), || runner.ticket())
                    .unwrap();
                let (release, resume) = mpsc::channel();
                let worker = Arc::clone(&runner);
                let old = std::thread::spawn(move || {
                    resume.recv_timeout(Duration::from_secs(10)).unwrap();
                    let announced = old_hold.watch(|_| panic!("old answer announced"));
                    worker.watch_answer(old_ticket, announced);
                    let start = worker.start_for(old_ticket, &Fixed(Some(8 * GIB)), || {
                        panic!("old worker prepared a model")
                    });
                    assert_eq!(start, Err(RunnerError::Cancelled));
                    assert_eq!(
                        worker.summarize(old_ticket, &request()),
                        Err(RunnerError::Cancelled)
                    );
                    assert!(!old_hold.finish(true));
                });
                if next_session {
                    runner.cancel_all();
                    idle.disarm();
                    idle.arm(Instant::now());
                }
                let origin = idle.answer_origin().unwrap();
                let (new_hold, new_ticket) = idle
                    .admit_answer(origin, Duration::from_secs(300), || runner.ticket())
                    .unwrap();
                runner
                    .start_for(new_ticket, &Fixed(Some(8 * GIB)), || {
                        Ok(runner.config.clone())
                    })
                    .unwrap();
                runner.summarize(new_ticket, &request()).unwrap();
                let (told, heard) = mpsc::channel();
                runner.watch_answer(new_ticket, Box::new(move |limit| told.send(limit).unwrap()));
                let state = || {
                    let slot = runner.sidecar.lock().unwrap();
                    let running = slot.as_ref().unwrap();
                    let Process::Plain(child) = &running.process;
                    (
                        child.id(),
                        running.next_id,
                        runner.status(),
                        serde_json::to_value(runner.last_stats()).unwrap(),
                    )
                };
                let before = state();
                release.send(()).unwrap();
                old.join().unwrap();
                assert_eq!(state(), before, "new session: {next_session}");
                assert!(new_hold.is_current());
                assert_eq!(heard.try_recv(), Err(mpsc::TryRecvError::Empty));
                runner.summarize(new_ticket, &request()).unwrap();
                assert!(heard.try_recv().is_ok(), "B retained its watch");
                assert!(new_hold.finish(true));
                runner.stop();
            }
        }

        #[test]
        fn every_answer_is_sent_with_the_fixed_threads_and_the_load_is_never_sampled() {
            /// Keeps a copy of every byte written to the helper.
            struct Copy {
                input: Box<dyn Write + Send>,
                bytes: Arc<Mutex<Vec<u8>>>,
            }

            impl Write for Copy {
                fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                    let written = self.input.write(bytes)?;
                    self.bytes
                        .lock()
                        .unwrap()
                        .extend_from_slice(&bytes[..written]);
                    Ok(written)
                }

                fn flush(&mut self) -> std::io::Result<()> {
                    self.input.flush()
                }
            }

            for (most, sent) in [(4, 3), (2, 2)] {
                let mut fixed = config(&[], GIB);
                fixed.generation_threads = Some(most);
                let runner = Runner::new(fixed);
                runner.start(&Fixed(Some(8 * GIB))).unwrap();
                let bytes = Arc::new(Mutex::new(Vec::new()));
                {
                    let mut slot = runner.sidecar.lock().unwrap();
                    let running = slot.as_mut().unwrap();
                    let input = std::mem::replace(&mut running.input, Box::new(std::io::sink()));
                    running.input = Box::new(Copy {
                        input,
                        bytes: Arc::clone(&bytes),
                    });
                }
                for _ in 0..2 {
                    runner
                        .ask_with_sampler(
                            runner.ticket(),
                            "explain",
                            serde_json::json!({ "term": "tablet", "context": TEXT, "lang": "en" }),
                            (
                                prompt_tokens(EXPLAIN_PROMPT_TOKENS, "tablet".len() + TEXT.len()),
                                crate::model_helper::EXPLAIN_TOKENS as u32,
                            ),
                            || panic!("the load must not be sampled"),
                            None,
                        )
                        .unwrap();
                }
                let written = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
                let lines: Vec<serde_json::Value> = written
                    .lines()
                    .map(|line| serde_json::from_str(line).unwrap())
                    .collect();
                assert_eq!(lines.len(), 2, "helper {most}");
                for line in lines {
                    assert_eq!(line["threads"], serde_json::json!(sent), "helper {most}");
                }
                runner.stop();
            }
        }

        #[test]
        fn a_ticket_cancelled_while_sampling_leaves_the_newer_requests_helper_alone() {
            use std::sync::atomic::AtomicUsize;
            use std::sync::mpsc;
            // Nothing is sampled while answers are written on fixed threads; this guards the
            // load-chosen path for when `FIXED_ANSWER_THREADS` is `None` again.
            if FIXED_ANSWER_THREADS.is_some() {
                return;
            }

            struct CountWrites {
                input: Box<dyn Write + Send>,
                bytes: Arc<AtomicUsize>,
            }

            impl Write for CountWrites {
                fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                    let written = self.input.write(bytes)?;
                    self.bytes.fetch_add(written, Ordering::SeqCst);
                    Ok(written)
                }

                fn flush(&mut self) -> std::io::Result<()> {
                    self.input.flush()
                }
            }

            let mut adaptive = config(&[], GIB);
            adaptive.generation_threads = Some(4);
            let runner = Arc::new(Runner::new(adaptive));
            let model = runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let written = Arc::new(AtomicUsize::new(0));
            {
                let mut slot = runner.sidecar.lock().unwrap();
                let running = slot.as_mut().unwrap();
                let input = std::mem::replace(&mut running.input, Box::new(std::io::sink()));
                running.input = Box::new(CountWrites {
                    input,
                    bytes: Arc::clone(&written),
                });
            }
            let helper_state = || {
                let slot = runner.sidecar.lock().unwrap();
                let running = slot.as_ref().expect("the resident helper must remain");
                let Process::Plain(child) = &running.process;
                (child.id(), running.next_id)
            };
            let (pid, next_id) = helper_state();
            assert_eq!(next_id, 1);

            let launch = |ticket, term: &'static str| {
                let (sampled_tx, sampled_rx) = mpsc::channel();
                let (release_tx, release_rx) = mpsc::channel();
                let worker = Arc::clone(&runner);
                let asked = std::thread::spawn(move || {
                    worker.ask_with_sampler(
                        ticket,
                        "explain",
                        serde_json::json!({ "term": term, "context": TEXT, "lang": "en" }),
                        (
                            prompt_tokens(EXPLAIN_PROMPT_TOKENS, term.len() + TEXT.len()),
                            crate::model_helper::EXPLAIN_TOKENS as u32,
                        ),
                        || {
                            sampled_tx.send(()).unwrap();
                            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                            Some(0.0)
                        },
                        None,
                    )
                });
                // Both requests must actually enter the adaptive sampling path.
                sampled_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                (release_tx, asked)
            };

            let (release_old, old) = launch(runner.ticket(), "older");
            let newer = runner.ticket();
            // As the runtime does before its new request: keep the resident helper.
            assert_eq!(runner.start(&Fixed(Some(8 * GIB))).unwrap(), model);
            assert_eq!(helper_state(), (pid, 1));
            let (release_new, new) = launch(newer, "newer");

            // Finish the stale sample first, with the newer request still sampling.
            release_old.send(()).unwrap();
            assert!(matches!(old.join().unwrap(), Err(RunnerError::Cancelled)));
            assert_eq!(written.load(Ordering::SeqCst), 0);
            assert_eq!(helper_state(), (pid, 1));
            assert!(runner.is_running());
            assert_eq!(
                runner.status(),
                RunnerStatus::Ready {
                    model: model.clone()
                }
            );

            release_new.send(()).unwrap();
            let (answer, attributed) = new.join().unwrap().unwrap();
            assert_eq!(
                answer.text.as_deref(),
                Some("FAKE: newer means something plain.")
            );
            assert_eq!(attributed, model);
            assert!(written.load(Ordering::SeqCst) > 0);
            assert_eq!(helper_state(), (pid, 2));
            assert!(runner.is_running());
            runner.stop();
        }

        /// A request far larger than a pipe holds, to a helper that never reads it (#682): the
        /// write cannot finish, and a lock must still end the request and the helper.
        fn large_request() -> SummaryRequest {
            SummaryRequest {
                lang: "en".to_owned(),
                pages: vec![Page {
                    index: 0,
                    // 256 KiB, the most one page may hold; a pipe holds 64 KiB.
                    text: "FAKE sentence of a long letter. ".repeat(8 * 1024),
                }],
                max_sentences: 5,
            }
        }

        #[test]
        fn a_lock_stops_a_helper_that_never_reads_a_request_too_large_for_the_pipe() {
            let runner = Arc::new(Runner::new(config(&["--deaf"], GIB)));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let ticket = runner.ticket();
            let asked = {
                let runner = runner.clone();
                std::thread::spawn(move || runner.summarize(ticket, &large_request()))
            };
            // The write is stuck on the full pipe, then the vault locks (`on_lock`'s two calls).
            std::thread::sleep(Duration::from_millis(500));
            assert!(!asked.is_finished());
            let locked_at = Instant::now();
            runner.cancel_all();
            runner.stop_without_waiting();
            let outcome = asked.join().unwrap();
            assert_eq!(outcome, Err(RunnerError::Cancelled));
            assert!(locked_at.elapsed() < Duration::from_secs(5));
            // Nothing holds the process lock any more, and the helper is gone.
            runner.stop();
            assert!(!runner.is_running());
        }

        #[test]
        fn the_time_limit_stops_a_helper_that_never_reads_a_request_too_large_for_the_pipe() {
            let runner = Runner::new(RunnerConfig {
                answer_limit: AnswerLimit::fixed(Duration::from_millis(800)),
                ..config(&["--deaf"], GIB)
            });
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let asked_at = Instant::now();
            assert_eq!(
                runner.summarize(runner.ticket(), &large_request()),
                Err(RunnerError::Timeout)
            );
            assert!(asked_at.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
        }

        #[test]
        fn an_answer_from_a_helper_that_never_read_the_request_is_refused_and_the_helper_stopped() {
            // The helper answers request 1 while the write of it is still stuck on the full pipe:
            // it cannot have read the request, so its answer is not an answer to it.
            let runner = Runner::new(config(&["--deaf-answers"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let asked_at = Instant::now();
            assert_eq!(
                runner.summarize(runner.ticket(), &large_request()),
                Err(RunnerError::Protocol(
                    "answered without reading the request".to_owned()
                ))
            );
            // The answer came at about 0.3 s, then the writer had WRITE_SETTLE to finish.
            assert!(asked_at.elapsed() >= WRITE_SETTLE);
            assert!(asked_at.elapsed() < WRITE_SETTLE + Duration::from_secs(5));
            assert!(!runner.is_running());
        }

        #[test]
        fn a_request_the_helper_cannot_be_sent_fails_at_once_and_the_helper_is_stopped() {
            // The helper closed its input: the write fails, and nothing waits for an answer.
            let runner = Runner::new(config(&["--closes-input"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let asked_at = Instant::now();
            let outcome = runner.summarize(runner.ticket(), &request());
            assert!(
                matches!(&outcome, Err(RunnerError::Protocol(message)) if message.starts_with("cannot write: ")),
                "{outcome:?}"
            );
            assert!(asked_at.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
        }

        #[test]
        fn a_lock_cancels_the_request_in_flight_and_stops_the_model() {
            let runner = Arc::new(Runner::new(config(&["--slow", "30"], GIB)));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let ticket = runner.ticket();
            let asked = {
                let runner = runner.clone();
                std::thread::spawn(move || runner.summarize(ticket, &request()))
            };
            // The request is under way, then the vault locks.
            std::thread::sleep(Duration::from_millis(300));
            assert!(matches!(runner.status(), RunnerStatus::Working { .. }));
            let locked_at = Instant::now();
            runner.cancel_all();
            let outcome = asked.join().unwrap();
            assert_eq!(outcome, Err(RunnerError::Cancelled));
            assert!(locked_at.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Installed { .. }));
        }

        #[test]
        fn a_watch_is_told_its_own_answers_limit_once_as_it_is_asked() {
            let limit = AnswerLimit {
                fixed: Duration::from_secs(2),
                per_prompt_token: Duration::from_millis(1),
                per_answer_token: Duration::from_millis(1),
                floor: Duration::from_secs(1),
                ceiling: Duration::from_secs(60),
            };
            let runner = Runner::new(RunnerConfig {
                answer_limit: limit,
                ..config(&[], GIB)
            });
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let text_bytes = request().pages.iter().map(|page| page.text.len()).sum();
            let own = limit.for_request(
                prompt_tokens(SUMMARY_PROMPT_TOKENS, text_bytes),
                SUMMARY_ANSWER_TOKENS,
            );
            let (told, heard) = mpsc::channel();
            let ticket = runner.ticket();
            runner.watch_answer(ticket, Box::new(move |limit| told.send(limit).unwrap()));
            runner.summarize(ticket, &request()).unwrap();
            assert_eq!(heard.try_recv(), Ok(own));
            // Told once: the watch is used up.
            runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!(heard.try_recv(), Err(mpsc::TryRecvError::Disconnected));

            // A watch for an older request is not told a newer one's limit.
            let (told, heard) = mpsc::channel();
            let older = runner.ticket();
            runner.watch_answer(older, Box::new(move |limit| told.send(limit).unwrap()));
            runner
                .explain(runner.ticket(), "tablet", "Take one tablet.", "en")
                .unwrap();
            assert_eq!(heard.try_recv(), Err(mpsc::TryRecvError::Empty));
            // Nor is a request cancelled before it was asked.
            assert_eq!(
                runner.summarize(older, &request()),
                Err(RunnerError::Cancelled)
            );
            assert_eq!(heard.try_recv(), Err(mpsc::TryRecvError::Empty));
            runner.stop();
        }

        #[test]
        fn lock_now_during_a_held_answer_stops_it_at_once_and_ends_the_hold() {
            use crate::idle::{IdleDeadline, MARGIN};
            use crate::model_runtime::AiError;
            let runner = Arc::new(Runner::new(config(&["--slow", "30"], GIB)));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let armed_at = Instant::now();
            let idle = Arc::new(IdleDeadline::new(armed_at));
            idle.arm(armed_at);
            let (told, asked) = mpsc::channel();
            let answering = {
                let (runner, idle) = (runner.clone(), idle.clone());
                std::thread::spawn(move || {
                    let origin = idle.answer_origin().unwrap();
                    let (hold, ticket) = idle
                        .admit_answer(origin, crate::model_runtime::ANSWER_LIMIT.ceiling, || {
                            runner.ticket()
                        })
                        .unwrap();
                    tauri::async_runtime::block_on(crate::held_for_answer(
                        hold,
                        move |limit| told.send(limit).unwrap(),
                        move |watch| {
                            runner.watch_answer(ticket, watch);
                            match runner.summarize(ticket, &request()) {
                                Ok(_) => Ok(()),
                                Err(RunnerError::Cancelled) => Err(AiError::Cancelled),
                                Err(_) => Err(AiError::Failed),
                            }
                        },
                    ))
                })
            };
            // The answer is being written, under its limit (10 s here), and
            // the idle lock waits for it.
            assert_eq!(
                asked.recv_timeout(Duration::from_secs(5)),
                Ok(Duration::from_secs(10))
            );
            // Unheld, the delay would have run out a second past this.
            let heard_at = Instant::now();
            assert!(!idle
                .is_due(heard_at + Duration::from_secs(15 * 60) + MARGIN + Duration::from_secs(1)));
            // Lock now, as vault_lock does it: the model stops, and the vault
            // locks, which ends every hold.
            install(runner.clone());
            let locked_at = Instant::now();
            on_lock();
            idle.disarm();
            assert!(locked_at.elapsed() < Duration::from_millis(200));
            uninstall();
            assert_eq!(answering.join().unwrap(), Err(AiError::Cancelled));
            assert!(locked_at.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
            // The next session's delay runs from its unlock.
            let unlocked_at = Instant::now();
            idle.arm(unlocked_at);
            assert!(idle.is_due(unlocked_at + Duration::from_secs(15 * 60) + MARGIN));
        }

        #[test]
        fn the_installed_runner_is_stopped_by_the_lock_even_when_idle() {
            let runner = Arc::new(Runner::new(config(&[], GIB)));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let ticket = runner.ticket();
            install(runner.clone());
            // As vault_lock and lock_if_idle call it. (Another test's lock
            // may run meanwhile, which only stops it sooner.)
            on_lock();
            uninstall();
            assert!(!runner.is_running());
            assert!(!runner.is_current(ticket));
            assert!(matches!(runner.status(), RunnerStatus::Installed { .. }));
        }

        #[test]
        fn a_lock_during_a_start_ends_it_and_never_waits_for_it() {
            // A model that takes its time to greet, as a large one loading does.
            let mut slow = config(&["--greet-after", "30"], GIB);
            slow.start_timeout = Duration::from_secs(60);
            let runner = Arc::new(Runner::new(slow));
            let starting = {
                let runner = runner.clone();
                std::thread::spawn(move || runner.start(&Fixed(Some(8 * GIB))))
            };
            std::thread::sleep(Duration::from_millis(500));
            assert!(matches!(runner.status(), RunnerStatus::Starting));
            install(runner.clone());
            let locked_at = Instant::now();
            on_lock();
            // The lock itself returns at once.
            assert!(locked_at.elapsed() < Duration::from_millis(200));
            uninstall();
            assert_eq!(starting.join().unwrap(), Err(RunnerError::Cancelled));
            assert!(locked_at.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
        }

        #[test]
        fn the_reader_leaving_the_document_cancels_the_same_way() {
            let runner = Arc::new(Runner::new(config(&["--slow", "30"], GIB)));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let ticket = runner.ticket();
            let asked = {
                let runner = runner.clone();
                std::thread::spawn(move || runner.summarize(ticket, &request()))
            };
            std::thread::sleep(Duration::from_millis(300));
            // Another document: a newer ticket, as the panel would take.
            let _newer = runner.ticket();
            assert_eq!(asked.join().unwrap(), Err(RunnerError::Cancelled));
            assert!(!runner.is_running());
        }

        #[test]
        fn too_little_memory_refuses_before_anything_starts() {
            // A command that cannot exist: a start would fail as Start, not Budget.
            let mut config = config(&[], 3 * GIB);
            config.command = PathBuf::from("/nonexistent/FAKE-model");
            let runner = Runner::new(config);
            assert_eq!(
                runner.start(&Fixed(Some(GIB))),
                Err(RunnerError::Budget {
                    needed_bytes: 3 * GIB,
                    available_bytes: Some(GIB)
                })
            );
            assert_eq!(
                runner.status(),
                RunnerStatus::BudgetRefused {
                    needed_bytes: 3 * GIB,
                    available_bytes: Some(GIB)
                }
            );
            assert!(!runner.is_running());
            assert_eq!(
                runner.start(&Fixed(None)),
                Err(RunnerError::Budget {
                    needed_bytes: 3 * GIB,
                    available_bytes: None
                })
            );
        }

        #[test]
        fn a_model_that_never_greets_is_stopped_after_the_start_timeout() {
            let mut config = config(&["--mute"], GIB);
            config.start_timeout = Duration::from_millis(500);
            let runner = Runner::new(config);
            let started_at = Instant::now();
            assert_eq!(
                runner.start(&Fixed(Some(8 * GIB))),
                Err(RunnerError::Start("no hello in time".to_owned()))
            );
            assert!(started_at.elapsed() < Duration::from_secs(5));
            assert!(!runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Failed { .. }));
        }

        #[test]
        fn a_quote_not_in_the_pages_read_is_emptied_and_its_sentence_kept() {
            let runner = Runner::new(config(&["--unlocated"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!(summary.unlocated, 3);
            assert!(summary
                .sentences
                .iter()
                .all(|sentence| sentence.quote.is_empty() && !sentence.text.is_empty()));
            assert!(runner.is_running());
        }

        #[test]
        fn given_a_point_with_no_source_among_sourced_ones_when_summarized_then_it_is_kept_with_no_source(
        ) {
            // #581: a general point of the letter is never dropped (it may be a real finding the
            // model misquoted); it keeps its words and an empty quote, and the reader groups it
            // after the sourced points under its own heading.
            let plain = Runner::new(config(&[], GIB));
            plain.start(&Fixed(Some(8 * GIB))).unwrap();
            let before = plain.summarize(plain.ticket(), &request()).unwrap();

            let runner = Runner::new(config(&["--gist"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();

            assert_eq!(summary.sentences.len(), before.sentences.len() + 1);
            assert!(summary.dropped.is_empty());
            let general = summary.sentences.last().unwrap();
            assert!(general.text.contains("The letter is about"));
            assert!(general.quote.is_empty());
            // The sourced points are the same, in the same order, each with its quote.
            assert_eq!(
                &summary.sentences[..before.sentences.len()],
                &before.sentences[..]
            );
            assert!(before.sentences.iter().all(|s| !s.quote.is_empty()));
            assert_eq!(summary.unlocated, 1);
        }

        #[test]
        fn given_an_absence_sentence_with_a_quote_not_in_the_pages_when_summarized_then_it_is_dropped(
        ) {
            let plain = Runner::new(config(&[], GIB));
            plain.start(&Fixed(Some(8 * GIB))).unwrap();
            let before = plain.summarize(plain.ticket(), &request()).unwrap();

            let runner = Runner::new(config(&["--absence"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();

            // The same sentences as without the absence sentence, in the same order.
            let words = |s: &Summary| {
                s.sentences
                    .iter()
                    .map(|x| x.text.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(words(&summary), words(&before));
            assert_eq!(summary.unlocated, 0);
            assert_eq!(summary.dropped.len(), 1);
            let dropped = &summary.dropped[0];
            assert_eq!(dropped.check, "absence");
            assert_eq!(dropped.index, before.sentences.len());
            assert_eq!(
                dropped.before.as_deref(),
                Some("The document does not give instructions for taking medicine.")
            );
            assert_eq!(dropped.after, "");
            // The step runs after the model: its own figures (the answer hash among them) come
            // back as the helper reported them.
            assert_eq!(summary.stats, before.stats);
        }

        #[test]
        fn given_an_absence_sentence_with_a_found_quote_that_says_nothing_of_it_when_summarized_then_it_is_dropped(
        ) {
            // B0, 1 December 2026: the quote exists (the letter's first words) and supports nothing.
            let plain = Runner::new(config(&[], GIB));
            plain.start(&Fixed(Some(8 * GIB))).unwrap();
            let before = plain.summarize(plain.ticket(), &request()).unwrap();

            let runner = Runner::new(config(&["--absence-found"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();

            let words = |s: &Summary| {
                s.sentences
                    .iter()
                    .map(|x| x.text.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(words(&summary), words(&before));
            // The quote was found, so it was never counted as unlocated; the sentence is simply gone.
            assert_eq!(summary.unlocated, 0);
            assert_eq!(summary.dropped.len(), 1);
            assert_eq!(summary.dropped[0].check, "absence");
            assert_eq!(
                summary.dropped[0].before.as_deref(),
                Some("The document does not give instructions for the patient to do.")
            );
        }

        #[test]
        fn given_an_absence_sentence_whose_found_quote_states_a_normal_result_when_summarized_then_it_is_kept(
        ) {
            // The quote ("The blood test was normal") is in the pages and states the negative in
            // positive words: the sentence has support, so only a quote that does not is dropped.
            let runner = Runner::new(config(&["--absence-normal"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert!(summary.dropped.is_empty());
            assert_eq!(summary.unlocated, 0);
            assert!(summary.sentences.iter().any(|s| s.text
                == "The report does not describe any abnormal result."
                && s.quote == "The blood test was normal"));
        }

        #[test]
        fn given_unfound_quotes_and_an_absence_sentence_when_summarized_then_only_the_absence_sentence_goes(
        ) {
            let runner = Runner::new(config(&["--unlocated", "--absence"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!(summary.dropped.len(), 1);
            assert_eq!(summary.unlocated, 3);
            assert_eq!(summary.sentences.len(), 3);
            assert!(summary.sentences.iter().all(|s| s.quote.is_empty()));
            assert!(summary
                .sentences
                .iter()
                .all(|s| !s.text.contains("does not give instructions")));
        }

        #[test]
        fn given_an_absence_sentence_and_another_unsourced_point_when_summarized_then_only_the_absence_goes(
        ) {
            // Ben, 30 November 2026: "the document does not say X" is dropped (it may be wrong),
            // while every other point with no source stays, empty quote and all, for the reader
            // to show under "General points".
            let plain = Runner::new(config(&[], GIB));
            plain.start(&Fixed(Some(8 * GIB))).unwrap();
            let before = plain.summarize(plain.ticket(), &request()).unwrap();

            let runner = Runner::new(config(&["--absence", "--gist"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();

            // The sourced points, then the one general point; the absence sentence is gone.
            assert_eq!(summary.sentences.len(), before.sentences.len() + 1);
            assert_eq!(
                &summary.sentences[..before.sentences.len()],
                &before.sentences[..]
            );
            let general = summary.sentences.last().unwrap();
            assert!(general.text.contains("The letter is about"));
            assert!(general.quote.is_empty());
            assert!(summary
                .sentences
                .iter()
                .all(|s| !s.text.contains("does not give instructions")));
            // Only the general point counts as unsourced; the absence sentence was dropped, not
            // kept without a source.
            assert_eq!(summary.unlocated, 1);
            assert_eq!(summary.dropped.len(), 1);
            assert_eq!(summary.dropped[0].check, "absence");
        }

        #[test]
        fn given_a_negative_finding_with_an_unfound_quote_when_summarized_then_it_is_kept() {
            // "does not show any sign of ..." is a real result the model misquoted, not an absence of saying.
            let runner = Runner::new(config(&["--negative-finding"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert!(summary.dropped.is_empty());
            assert_eq!(summary.unlocated, 1);
            assert!(summary
                .sentences
                .iter()
                .any(|s| s.text.contains("does not show any sign") && s.quote.is_empty()));
        }

        #[test]
        fn given_an_absence_sentence_in_another_language_when_summarized_then_it_is_kept() {
            let runner = Runner::new(config(&["--absence"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let mut french = request();
            french.lang = "fr".to_owned();
            let summary = runner.summarize(runner.ticket(), &french).unwrap();
            assert!(summary.dropped.is_empty());
            assert!(summary
                .sentences
                .iter()
                .any(|s| s.text.contains("does not give instructions") && s.quote.is_empty()));
        }

        #[test]
        fn a_quote_from_a_page_the_model_did_not_read_is_not_located() {
            // The fake model reads page 0 only, but quotes page 2.
            let runner = Runner::new(config(&["--quote-unread"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!(summary.last_page, 0);
            assert_eq!(summary.unlocated, 1);
        }

        #[test]
        fn a_last_page_read_after_a_gap_comes_back_and_its_quotes_are_located() {
            let runner = Runner::new(config(&["--head-tail"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!((summary.last_page, summary.tail_page), (0, Some(2)));
            // The quote from page 3 (index 2) is found in what was read.
            assert!(summary
                .sentences
                .iter()
                .any(|sentence| sentence.quote.contains("FAKE page three")));
            assert_eq!(summary.unlocated, 0);
            for tail in ["1", "0"] {
                let wrong = Runner::new(config(&["--head-tail", "--tail-page", tail], GIB));
                wrong.start(&Fixed(Some(8 * GIB))).unwrap();
                assert_eq!(
                    wrong.summarize(wrong.ticket(), &request()),
                    Err(RunnerError::Protocol("tail page not sent".to_owned())),
                    "tail page {tail}"
                );
            }
        }

        #[test]
        fn the_last_page_read_and_its_cut_come_back_and_must_be_a_page_sent() {
            let runner = Runner::new(config(&["--read-all"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = runner.summarize(runner.ticket(), &request()).unwrap();
            assert_eq!((summary.last_page, summary.last_page_cut), (2, false));
            let cut = Runner::new(config(&["--cut-first"], GIB));
            cut.start(&Fixed(Some(8 * GIB))).unwrap();
            let summary = cut.summarize(cut.ticket(), &request()).unwrap();
            assert_eq!((summary.last_page, summary.last_page_cut), (0, true));
            let wrong = Runner::new(config(&["--last-page", "1"], GIB));
            wrong.start(&Fixed(Some(8 * GIB))).unwrap();
            assert_eq!(
                wrong.summarize(wrong.ticket(), &request()),
                Err(RunnerError::Protocol("last page not sent".to_owned()))
            );
        }

        #[test]
        fn a_model_that_greets_as_another_model_is_refused_and_stopped() {
            // The fake greets as "FAKE model" with an all-zero hash, as the stub does: a
            // production config expects the verified model's own hash.
            let mut expecting = config(&[], GIB);
            expecting.expected_model = Some(ModelInfo {
                name: "FAKE model".to_owned(),
                sha256: "ab".repeat(32),
            });
            let runner = Runner::new(expecting);
            assert_eq!(
                runner.start(&Fixed(Some(8 * GIB))),
                Err(RunnerError::Start("not the verified model".to_owned()))
            );
            assert!(!runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Failed { .. }));
            // The same model, expected as it greets, starts.
            let mut matching = config(&[], GIB);
            matching.expected_model = Some(model());
            Runner::new(matching).start(&Fixed(Some(8 * GIB))).unwrap();
        }

        #[test]
        fn a_start_prepared_per_use_hands_over_the_model_file_as_descriptor_3() {
            let dir = tempfile::tempdir().unwrap();
            let model_path = dir.path().join("FAKE-model.gguf");
            std::fs::write(&model_path, b"GGUF FAKE weights").unwrap();
            let runner = Runner::new(idle_config());
            let prepared = || {
                let mut config = config(&["--read-fd"], GIB);
                config.model_file = Some(Arc::new(std::fs::File::open(&model_path).unwrap()));
                Ok(config)
            };
            runner.start_with(&Fixed(Some(8 * GIB)), prepared).unwrap();
            let (explained, _) = runner
                .explain(runner.ticket(), "fd", "descriptor three", "en")
                .unwrap();
            assert_eq!(explained, "GGUF FAKE weights");
            // A refused preparation starts nothing.
            runner.stop();
            assert_eq!(
                runner.start_with(&Fixed(Some(8 * GIB)), || Err(RunnerError::NotRunning)),
                Err(RunnerError::NotRunning)
            );
            assert!(!runner.is_running());
        }

        #[test]
        fn a_line_too_long_ends_the_exchange_and_the_process() {
            let runner = Runner::new(config(&["--long-line"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let outcome = runner.summarize(runner.ticket(), &request());
            assert!(
                matches!(&outcome, Err(RunnerError::Protocol(reason)) if reason.contains("line too long")),
                "{outcome:?}"
            );
            assert!(!runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Failed { .. }));
        }

        #[test]
        fn stopping_the_model_stops_what_it_started() {
            let dir = tempfile::tempdir().unwrap();
            let pid_file = dir.path().join("child.pid");
            let pid_arg = pid_file.to_str().unwrap().to_owned();
            let runner = Runner::new(config(&["--spawn-child", &pid_arg], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let child: libc::pid_t = std::fs::read_to_string(&pid_file)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            // SAFETY: signal 0 only asks whether the process exists.
            assert_eq!(unsafe { libc::kill(child, 0) }, 0);
            runner.stop();
            let deadline = Instant::now() + Duration::from_secs(5);
            // Gone, or a zombie its new parent has yet to reap: either way not
            // running. Read its state where /proc has it.
            loop {
                let state = std::fs::read_to_string(format!("/proc/{child}/stat")).ok();
                // SAFETY: as above.
                let exists = unsafe { libc::kill(child, 0) } == 0;
                let zombie = state
                    .as_deref()
                    .and_then(|stat| stat.rsplit(')').next())
                    .is_some_and(|rest| rest.trim_start().starts_with('Z'));
                if !exists || zombie {
                    break;
                }
                assert!(Instant::now() < deadline, "the model's child still runs");
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn a_model_over_its_memory_limit_ends_instead_of_starting() {
            let mut limited = config(&["--allocate", "536870912"], GIB);
            limited.memory_limit_bytes = Some(256 * 1024 * 1024);
            let runner = Runner::new(limited);
            assert_eq!(
                runner.start(&Fixed(Some(8 * GIB))),
                Err(RunnerError::Start("ended before its hello".to_owned()))
            );
            assert!(!runner.is_running());
            // The same model with no limit starts.
            let free = Runner::new(config(&["--allocate", "536870912"], GIB));
            free.start(&Fixed(Some(8 * GIB))).unwrap();
            assert!(free.is_running());
        }

        #[test]
        fn a_model_refusal_is_kept_short_and_leaves_the_model_running() {
            let runner = Runner::new(config(&["--refuse"], GIB));
            runner.start(&Fixed(Some(8 * GIB))).unwrap();
            let outcome = runner.summarize(runner.ticket(), &request());
            match outcome {
                Err(RunnerError::Model(text)) => {
                    assert_eq!(text.chars().count(), MAX_ERROR_CHARS);
                    assert!(text.starts_with("FAKE refusal"));
                }
                other => panic!("{other:?}"),
            }
            assert!(runner.is_running());
            assert!(matches!(runner.status(), RunnerStatus::Ready { .. }));
        }
    }
}
