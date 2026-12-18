//! The AI helper's model on this computer (#72): a short list of accepted
//! models shipped with the app, and the patient adding one of them as a file.
//!
//! The patient gets the file themselves (the list says where, as text) and
//! picks it, or has the app download it from its pinned address
//! ([`crate::model_download`], native code, on a click). Either way the app checks its size
//! against the list before reading anything, streams it through SHA-256
//! into `models/` beside the vault folder (never inside it, so never in a
//! backup) as `<name>.part`, and renames it only when the hash matches. The
//! original stays where the patient put it. A `.part` left behind (a crash,
//! a lock) is removed at the next start and before the next add.
//!
//! At each use the file is checked again ([`Store::verified_model`]): size
//! on the open handle, hash while reading. The caller gets that open
//! read-only handle and loads the model from it, never from a path.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::local_runner::{MemoryProbe, ModelInfo};

/// How much of a document one summary reads (#301), in the model's tokens: the context the
/// helper runs the model with, and what is left of it for the document's text once the prompt
/// around the pages, the answer and the margin between them are set aside
/// ([`crate::model_helper::document_budget`]). The renderer turns the room into "about" pages
/// and characters; only the model's tokenizer knows the exact count, so the helper's own fit
/// (`lastPage`, `lastPageCut`) stays what an answer reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Capacity {
    pub(crate) context_tokens: u32,
    pub(crate) document_tokens: u32,
}

impl Capacity {
    /// A model the helper runs at its own context ([`crate::model_helper::CONTEXT_TOKENS`]).
    /// Every catalogue model is made for a longer context than that, so the helper's is the
    /// limit. The prompt is reserved as [`crate::local_runner::SUMMARY_PROMPT_TOKENS`] (about
    /// 450 to 600 are used, by language and chat format), so this room is 150 to 300 tokens
    /// smaller than the helper's own. How many tokens a text takes is the renderer's estimate
    /// (`capacity.ts`), a separate matter.
    pub(crate) const HELPER: Capacity = Capacity::at(crate::model_helper::CONTEXT_TOKENS);

    /// The room in a context of `context_tokens` (model limits: the context the helper made),
    /// with the same reserve for the prompt and the same answer.
    pub(crate) const fn at(context_tokens: u32) -> Capacity {
        Capacity {
            context_tokens,
            document_tokens: crate::model_helper::document_budget_at(
                context_tokens,
                crate::local_runner::SUMMARY_PROMPT_TOKENS as usize,
                crate::model_helper::SUMMARY_TOKENS,
            ) as u32,
        }
    }
}

/// One accepted model. Swapping the model is a change to [`CATALOG`] only.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Accepted {
    pub(crate) name: &'static str,
    pub(crate) file_name: &'static str,
    pub(crate) size_bytes: u64,
    pub(crate) sha256: &'static str,
    pub(crate) licence: &'static str,
    /// Notice lines the licence requires the app to show.
    pub(crate) notices: &'static [&'static str],
    /// Where to get the file: shown as text with a Copy button. The app
    /// opens nothing.
    pub(crate) source_url: &'static str,
    /// How the helper puts a conversation to this model.
    pub(crate) chat_format: crate::model_helper::ChatFormat,
    /// How much of a document it reads at a time. Per entry, so that a model whose own
    /// context is shorter than the helper's can say so; a model added from any file would take
    /// it from the file's header (not yet: catalogue models only).
    pub(crate) capacity: Capacity,
    /// Whether Preferences lists it (name, address, Copy). An entry that is
    /// not listed is still accepted by "Add a model file…": its size and hash
    /// are on the list.
    #[serde(skip)]
    pub(crate) listed: bool,
}

/// The models the app accepts. The demo build's pick (the bake-off's best on
/// both blind graders, and the one that works through the engine): Qwen3.5 4B.
// Indented by hand: rustfmt leaves this array alone (the pinned addresses are
// longer than its line width).
pub(crate) const CATALOG: &[Accepted] = &[
    Accepted {
        name: "Qwen3.5 4B (Q4_K_M)",
        file_name: "Qwen_Qwen3.5-4B-Q4_K_M.gguf",
        size_bytes: 3_013_027_808,
        sha256: "13c16f426047e2de38cd075bdade4a7bcbc8c774384876f677740cda65f8a983",
        licence: "Apache-2.0",
        notices: &[],
        source_url: "https://huggingface.co/bartowski/Qwen_Qwen3.5-4B-GGUF/resolve/4168f45a16a1290d65a4ec0fa312ae917a4c15d6/Qwen_Qwen3.5-4B-Q4_K_M.gguf",
        chat_format: crate::model_helper::ChatFormat::Builtin,
        capacity: Capacity::HELPER,
        listed: true,
    },
    // Listed since #276 (several models, one in use). The default is the first
    // entry. Gemma 4's chat template is not applied by llama.cpp's built-in
    // code, so its turns are written by the helper.
    Accepted {
        name: "Gemma 4 E2B Instruct (Q4_0)",
        file_name: "gemma-4-E2B-it-Q4_0.gguf",
        size_bytes: 2_841_481_184,
        sha256: "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
        licence: "Apache-2.0",
        notices: &[],
        source_url: "https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF/resolve/6938c58e698502037401a5f19f6905f2fb2f7dee/gemma-4-E2B-it-Q4_0.gguf",
        chat_format: crate::model_helper::ChatFormat::Gemma4,
        capacity: Capacity::HELPER,
        listed: true,
    },
];

/// The entries Preferences lists, in catalog order.
pub(crate) fn listed(catalog: &[Accepted]) -> Vec<Accepted> {
    catalog.iter().filter(|m| m.listed).copied().collect()
}

/// Where the choice of the model in use is kept: beside the models folder (which holds model
/// files only), outside the vault.
const CHOICE_FILE: &str = "models-in-use.json";

/// Which model writes the answers, and which were added from a file rather than downloaded:
/// public model hashes, nothing of the patient's.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Choice {
    #[serde(default)]
    in_use: Option<String>,
    #[serde(default)]
    added_by_you: Vec<String>,
}

/// One row of the models list (#276).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelRow {
    /// The model's place in the catalog, which Download, Use and Remove name.
    pub(crate) index: usize,
    pub(crate) model: Accepted,
    pub(crate) state: RowState,
    /// Added from a file rather than downloaded.
    pub(crate) added_by_you: bool,
    /// The one that writes summaries and explanations.
    pub(crate) in_use: bool,
}

/// A row's model on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RowState {
    NotDownloaded,
    Installed,
    /// A file is there but its size or hash is wrong: the row offers Remove.
    Damaged,
}

fn info(model: &Accepted) -> ModelInfo {
    ModelInfo {
        name: model.name.to_owned(),
        sha256: model.sha256.to_owned(),
    }
}

/// What the renderer is told about the model in use on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(crate) enum ModelStatus {
    NotInstalled,
    Installed {
        model: ModelInfo,
        /// How much of a document it reads at a time, when known (the reader warns before a
        /// summary that will not read it all). `None` leaves the reader as before.
        capacity: Option<Capacity>,
    },
    /// This computer cannot run the helper: the row explains, no Add button.
    Unsupported {
        reason: Unsupported,
    },
    /// A file is there but its size or hash is wrong: the row offers Remove.
    Damaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Unsupported {
    Ram,
    Cpu,
    Platform,
}

/// Why adding or using a model was refused. `code` is what the renderer maps
/// to its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ModelError {
    Unsupported(Unsupported),
    /// The file is not the size of any accepted model, and is not larger
    /// than all of them.
    NotOnList,
    /// Larger than any accepted model: refused before anything is read.
    TooBig,
    /// The file ended before its size, or changed while being read.
    Truncated,
    /// The size matches but the content does not: not the file we expect.
    WrongHash,
    NotEnoughDisk,
    /// The picked file could not be opened as a regular file.
    Unreadable,
    /// The models folder could not be written.
    Storage,
    /// The installed file no longer matches (at use).
    Damaged,
    NotInstalled,
    /// A run holds the model: not removed or replaced meanwhile.
    Busy,
    /// The patient stopped the add; nothing is left.
    Cancelled,
    /// The download could not reach the address, or lost the connection.
    Network,
    /// The address refused (401, 403, 404, 410): not available to download.
    Unavailable,
    /// Not enough free memory to hold the model for a run now (checked
    /// before the sealed copy is made). The runner maps it to `aiMemory`.
    Memory,
}

impl ModelError {
    /// The word the renderer maps to its text.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Unsupported(_) => "unsupported",
            Self::NotOnList => "notListed",
            Self::TooBig => "tooBig",
            Self::Truncated => "incomplete",
            Self::WrongHash => "wrongHash",
            Self::NotEnoughDisk => "noDisk",
            Self::Unreadable => "unreadable",
            Self::Storage => "storage",
            Self::Damaged => "damaged",
            Self::NotInstalled => "notInstalled",
            Self::Busy => "busy",
            Self::Cancelled => "cancelled",
            Self::Memory => "memory",
            Self::Network => "network",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Where a download's bytes come from: the real network ([`crate::model_download::Https`])
/// or a fake in tests.
pub(crate) trait Opener {
    /// Opens the model's pinned address, from byte `from` when the server
    /// can resume there (it may answer from 0 instead: see [`Opened::start`]).
    /// `cancelled` is looked at while waiting for bytes.
    fn open<'a>(
        &self,
        model: &Accepted,
        from: u64,
        cancelled: &'a dyn Fn() -> bool,
    ) -> Result<Opened<'a>, OpenerError>;
}

pub(crate) struct Opened<'a> {
    /// The length of the whole file the server announced, when it did.
    pub(crate) size: Option<u64>,
    /// Where `reader` starts: the `from` asked for, or 0 when the server
    /// sent the file from its start.
    pub(crate) start: u64,
    pub(crate) reader: Box<dyn Read + 'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenerError {
    Network,
    /// A redirect to a host that is not allowed.
    BadRedirect,
    /// 401 or 403.
    Denied,
    /// 404 or 410.
    Gone,
}

/// What this computer is, as far as the helper cares.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Machine {
    /// A 64-bit desktop (not a phone, not 32-bit).
    pub(crate) desktop_64: bool,
    pub(crate) ram_total_bytes: Option<u64>,
    pub(crate) avx2: bool,
}

/// An "8 GB" computer reports about 7.6-7.9 GiB (hardware-reserved memory
/// is left out), so the floor is 7 GiB; the free-memory check at each run
/// still protects a busy one.
pub(crate) const MIN_RAM_BYTES: u64 = 7 * 1024 * 1024 * 1024;
/// Free disk needed before an add or download starts (at least; the file's
/// own size plus a margin when that is more).
pub(crate) const MIN_FREE_DISK_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Room kept beyond the file itself while copying.
const DISK_MARGIN_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) trait Hardware: Send + Sync {
    fn machine(&self) -> Machine;
    /// Free bytes on the volume holding `dir`; `None` when unknown.
    fn free_disk_bytes(&self, dir: &Path) -> Option<u64>;
}

/// This computer.
pub(crate) struct Here;

impl Hardware for Here {
    fn machine(&self) -> Machine {
        Machine {
            // macOS joins when its loading rule is built (a private clone of
            // the file, hashed, handed over by descriptor): until then the
            // row says "unsupported: platform" there.
            desktop_64: cfg!(all(
                target_pointer_width = "64",
                any(target_os = "linux", windows)
            )),
            ram_total_bytes: total_memory_bytes(),
            avx2: has_avx2(),
        }
    }

    fn free_disk_bytes(&self, dir: &Path) -> Option<u64> {
        crate::disk_space::free_bytes(dir)
    }
}

fn has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        // The runtime is built with AVX2, FMA, F16C and BMI2: all four are needed.
        std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("fma")
            && std::arch::is_x86_feature_detected!("f16c")
            && std::arch::is_x86_feature_detected!("bmi2")
    }
    // Apple silicon and other ARM64 desktops run the model with NEON.
    #[cfg(not(target_arch = "x86_64"))]
    {
        cfg!(target_arch = "aarch64")
    }
}

/// Whether this computer can run the helper at all (not whether disk is
/// free: that is a refusal at add time).
pub(crate) fn unsupported(machine: &Machine) -> Option<Unsupported> {
    if !machine.desktop_64 {
        Some(Unsupported::Platform)
    } else if !machine.avx2 {
        Some(Unsupported::Cpu)
    } else if machine
        .ram_total_bytes
        .is_none_or(|ram| ram < MIN_RAM_BYTES)
    {
        Some(Unsupported::Ram)
    } else {
        None
    }
}

/// A model that passed its check, open for reading from the start.
pub(crate) struct VerifiedModel {
    /// Holding this, the model is in use: add and remove answer `Busy`.
    _use: UseGuard,
    pub(crate) file: File,
    pub(crate) path: PathBuf,
    pub(crate) info: ModelInfo,
    pub(crate) size_bytes: u64,
    pub(crate) chat_format: crate::model_helper::ChatFormat,
}

impl Store {
    /// The listed size of the model in use, when its file is there at that size, for the
    /// runtime's memory check before anything is read.
    pub(crate) fn installed_size(&self) -> Option<u64> {
        let (_, model) = self.in_use()?;
        (self.present(model) == Some(true)).then_some(model.size_bytes)
    }

    fn choice_path(&self) -> PathBuf {
        self.dir.with_file_name(CHOICE_FILE)
    }

    /// The measured speeds (#305 PR 4), beside the models folder as the cards are.
    fn speeds_path(&self) -> PathBuf {
        self.dir.with_file_name(crate::speed_check::SPEED_FILE)
    }

    /// The saved speeds that are in range; none for a missing, oversized, malformed or
    /// non-regular file.
    fn saved_speeds(&self) -> Vec<crate::speed_check::StoredSpeed> {
        use std::io::Read as _;
        if !is_regular_file(&self.speeds_path()) {
            return Vec::new();
        }
        let Ok(file) = File::open(self.speeds_path()) else {
            return Vec::new();
        };
        let mut bytes = Vec::new();
        if file
            .take(crate::speed_check::MAX_SPEED_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return Vec::new();
        }
        crate::speed_check::parse_speed_file(&bytes)
    }

    /// What was measured for the model with this SHA-256 by this build of the helper on this many
    /// threads, if anything was.
    pub(crate) fn speed_for(
        &self,
        sha256: &str,
        threads: u32,
    ) -> Option<crate::speed_check::Speed> {
        let build = crate::model_limits::helper_build();
        self.saved_speeds()
            .into_iter()
            .find(|entry| {
                entry.sha256 == sha256 && entry.helper_build == build && entry.threads == threads
            })
            .map(|entry| entry.speed)
    }

    /// Saves one measurement in place of an older one for the same model, build and threads. A
    /// failure is reported so the screen can say the result was not kept.
    pub(crate) fn save_speed(
        &self,
        sha256: &str,
        threads: u32,
        speed: crate::speed_check::Speed,
        at_ms: u64,
    ) -> bool {
        let _one_writer = self.speeds_lock.lock().unwrap_or_else(|e| e.into_inner());
        let build = crate::model_limits::helper_build();
        let mut entries = self.saved_speeds();
        entries.retain(|entry| {
            !(entry.sha256 == sha256 && entry.helper_build == build && entry.threads == threads)
        });
        entries.push(crate::speed_check::StoredSpeed {
            sha256: sha256.to_owned(),
            helper_build: build,
            threads,
            speed,
            at_ms,
        });
        self.write_speeds(&entries)
    }

    /// The SHA-256 of the model in use, when there is one.
    pub(crate) fn in_use_sha256(&self) -> Option<&'static str> {
        self.in_use().map(|(_, model)| model.sha256)
    }

    fn forget_speeds(&self, sha256: &str) {
        let _one_writer = self.speeds_lock.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.saved_speeds();
        let kept: Vec<_> = before
            .iter()
            .filter(|entry| entry.sha256 != sha256)
            .cloned()
            .collect();
        if kept.len() != before.len() {
            self.write_speeds(&kept);
        }
    }

    fn write_speeds(&self, entries: &[crate::speed_check::StoredSpeed]) -> bool {
        let Some(bytes) = crate::speed_check::speed_file_bytes(entries) else {
            return false;
        };
        let path = self.speeds_path();
        let part = path.with_extension("json.part");
        if fs::symlink_metadata(&part).is_ok_and(|meta| !meta.is_file())
            || fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_file())
        {
            return false;
        }
        let written = create_plain(&part).and_then(|mut file| {
            file.write_all(&bytes)?;
            file.sync_all()
        });
        if written.is_ok() && fs::rename(&part, &path).is_ok() {
            if let Some(parent) = path.parent() {
                sync_dir(parent);
            }
            true
        } else {
            let _ = remove_model_file(&part);
            false
        }
    }

    /// The checked model cards (#305), beside the models folder as the choice is: not where the
    /// sandboxed helper reads, and not in the vault.
    fn cards_path(&self) -> PathBuf {
        self.dir.with_file_name(crate::model_limits::CARDS_FILE)
    }

    /// The saved cards that are in range; none for a missing, oversized or malformed file (the
    /// catalogue's limits then apply). Read each time: the file is small, and another program may
    /// have changed it.
    fn saved_cards(&self) -> Vec<crate::model_limits::StoredCard> {
        use std::io::Read as _;
        // A regular file only: another program could leave a pipe or a device here, and opening
        // one would hang the synchronous commands that read this.
        if !is_regular_file(&self.cards_path()) {
            return Vec::new();
        }
        let Ok(file) = File::open(self.cards_path()) else {
            return Vec::new();
        };
        let mut bytes = Vec::new();
        // One byte past the limit is enough to see that it is too large.
        if file
            .take(crate::model_limits::MAX_CARDS_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return Vec::new();
        }
        crate::model_limits::parse_card_file(&bytes)
    }

    /// The card the helper made for the model with this SHA-256, saved by this build of the
    /// helper in an earlier session.
    pub(crate) fn stored_card(&self, sha256: &str) -> Option<crate::model_limits::ModelCard> {
        // This run's card first (written to disk a moment later), else the saved one.
        if let Some(card) = self
            .session_cards
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(hash, _)| hash == sha256)
            .map(|(_, card)| card.clone())
        {
            return Some(card);
        }
        let build = crate::model_limits::helper_build();
        self.saved_cards()
            .into_iter()
            .find(|entry| entry.sha256 == sha256 && entry.helper_build == build)
            .map(|entry| entry.card)
    }

    /// Keeps a checked card where every reader sees it at once; the disk copy is `save_card`'s.
    pub(crate) fn remember_card(&self, sha256: &str, card: &crate::model_limits::ModelCard) {
        let mut cards = self.session_cards.lock().unwrap_or_else(|e| e.into_inner());
        cards.retain(|(hash, _)| hash != sha256);
        if cards.len() >= crate::model_limits::MAX_STORED_CARDS {
            cards.remove(0);
        }
        cards.push((sha256.to_owned(), card.clone()));
    }

    /// Saves a checked card for a model, in place of an older one for the same file and build.
    /// A failure is ignored: the card then lives for this session only.
    pub(crate) fn save_card(&self, sha256: &str, card: &crate::model_limits::ModelCard) {
        let _one_writer = self.cards_lock.lock().unwrap_or_else(|e| e.into_inner());
        let build = crate::model_limits::helper_build();
        let mut entries = self.saved_cards();
        entries.retain(|entry| !(entry.sha256 == sha256 && entry.helper_build == build));
        entries.push(crate::model_limits::StoredCard {
            sha256: sha256.to_owned(),
            helper_build: build,
            card: card.clone(),
        });
        self.write_cards(&entries);
    }

    /// Forgets every saved card of a model whose file is removed.
    fn forget_cards(&self, sha256: &str) {
        self.session_cards
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(hash, _)| hash != sha256);
        let _one_writer = self.cards_lock.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.saved_cards();
        let kept: Vec<_> = before
            .iter()
            .filter(|entry| entry.sha256 != sha256)
            .cloned()
            .collect();
        if kept.len() != before.len() {
            self.write_cards(&kept);
        }
    }

    fn write_cards(&self, entries: &[crate::model_limits::StoredCard]) {
        let Some(bytes) = crate::model_limits::card_file_bytes(entries) else {
            return;
        };
        let path = self.cards_path();
        let part = path.with_extension("json.part");
        // Never create over something that is not a regular file (a pipe would hang the create).
        if fs::symlink_metadata(&part).is_ok_and(|meta| !meta.is_file())
            || fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_file())
        {
            return;
        }
        let written = create_plain(&part).and_then(|mut file| {
            file.write_all(&bytes)?;
            file.sync_all()
        });
        if written.is_ok() && fs::rename(&part, &path).is_ok() {
            if let Some(parent) = path.parent() {
                sync_dir(parent);
            }
        } else {
            let _ = remove_model_file(&part);
        }
    }

    /// The choice as saved; none, or one that can't be read, is no choice.
    fn choice(&self) -> Choice {
        // A regular file only: a pipe or a device in its place would hang this call.
        if !is_regular_file(&self.choice_path()) {
            return Choice::default();
        }
        fs::read(self.choice_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Saves the choice whole (written beside it, then renamed over it).
    fn save_choice(&self, choice: &Choice) -> Result<(), ModelError> {
        let path = self.choice_path();
        let part = path.with_extension("json.part");
        let bytes = serde_json::to_vec(choice).map_err(|_| ModelError::Storage)?;
        let mut file = create_plain(&part).map_err(|_| ModelError::Storage)?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| ModelError::Storage)?;
        drop(file);
        fs::rename(&part, &path).map_err(|_| ModelError::Storage)?;
        if let Some(parent) = path.parent() {
            sync_dir(parent);
        }
        Ok(())
    }

    /// Whether `model`'s file is in the folder: `Some(true)` at its listed size, `Some(false)`
    /// at another (damaged), `None` when it isn't there.
    fn present(&self, model: &Accepted) -> Option<bool> {
        let meta = fs::symlink_metadata(self.dir.join(model.file_name)).ok()?;
        Some(meta.is_file() && meta.len() == model.size_bytes)
    }

    /// The model in use: the chosen one while its file is there, else the first in the list
    /// whose file is (#276: the first installed becomes In use).
    fn in_use(&self) -> Option<(usize, &'static Accepted)> {
        let catalog = self.catalog;
        let present = |model: &Accepted| self.present(model).is_some();
        let chosen = self.choice().in_use;
        catalog
            .iter()
            .enumerate()
            .find(|(_, model)| chosen.as_deref() == Some(model.sha256) && present(model))
            .or_else(|| catalog.iter().enumerate().find(|(_, model)| present(model)))
    }

    /// Every model the app offers, and any other accepted one that is on this computer, with
    /// its state, whether it was added from a file, and whether it is the one in use.
    pub(crate) fn models(&self) -> Vec<ModelRow> {
        let choice = self.choice();
        let in_use = self.in_use().map(|(index, _)| index);
        self.catalog
            .iter()
            .enumerate()
            .filter_map(|(index, model)| {
                let present = self.present(model);
                if !model.listed && present.is_none() {
                    return None;
                }
                let state = match present {
                    None => RowState::NotDownloaded,
                    Some(true) if !(in_use == Some(index) && self.damaged()) => RowState::Installed,
                    Some(_) => RowState::Damaged,
                };
                Some(ModelRow {
                    index,
                    model: *model,
                    state,
                    added_by_you: present.is_some()
                        && choice.added_by_you.iter().any(|sha| sha == model.sha256),
                    in_use: in_use == Some(index),
                })
            })
            .collect()
    }

    /// Makes catalog entry `index`, which must be installed, the model in use. The helper that
    /// holds the old one ends first, as at a lock, so an answer it is writing stops; the next
    /// run starts with the new one. Choosing the one in use already changes nothing.
    pub(crate) fn use_model(&self, index: usize) -> Result<ModelInfo, ModelError> {
        let _one_at_a_time = self.lock()?;
        let model = self.catalog.get(index).ok_or(ModelError::NotOnList)?;
        if self.present(model) != Some(true) {
            return Err(ModelError::NotInstalled);
        }
        if self.in_use().map(|(at, _)| at) == Some(index) {
            return Ok(info(model));
        }
        if self.uses.load(Ordering::SeqCst) > 0 {
            return Err(ModelError::Busy);
        }
        self.run_before_replace();
        let mut choice = self.choice();
        choice.in_use = Some(model.sha256.to_owned());
        self.save_choice(&choice)?;
        self.set_damaged(false);
        Ok(info(model))
    }
}

/// Where the AI runtime gets its model: this store, checked again at each
/// helper start.
pub(crate) struct RuntimeSource(pub(crate) Arc<Store>);

impl crate::model_runtime::ModelSource for RuntimeSource {
    fn installed_size(&self) -> Option<u64> {
        self.0.installed_size()
    }

    /// The card an earlier session of this build's helper made for the model in use.
    fn card(&self) -> Option<crate::model_limits::ModelCard> {
        let (_, model) = self.0.in_use()?;
        self.0.stored_card(model.sha256)
    }

    fn verified(
        &self,
    ) -> Result<crate::model_runtime::Verified, crate::model_runtime::Unavailable> {
        use crate::model_runtime::Unavailable;
        if unsupported(&Here.machine()).is_some() {
            return Err(Unavailable::Unsupported);
        }
        let model = self.0.verified_model().map_err(|error| match error {
            ModelError::NotInstalled => Unavailable::NotInstalled,
            ModelError::Damaged => Unavailable::Damaged,
            ModelError::Memory => Unavailable::Memory,
            ModelError::Busy => Unavailable::Busy,
            ModelError::Unsupported(_) => Unavailable::Unsupported,
            _ => Unavailable::Storage,
        })?;
        let sha256 = model.info.sha256.clone();
        Ok(crate::model_runtime::Verified {
            file: model.file,
            path: model.path,
            info: model.info,
            size_bytes: model.size_bytes,
            chat_format: model.chat_format,
            card: self.0.stored_card(&sha256),
        })
    }
}

/// Counts a use of the model while it lives.
struct UseGuard(Arc<AtomicUsize>);

impl UseGuard {
    fn new(uses: &Arc<AtomicUsize>) -> Self {
        uses.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(uses))
    }
}

impl Drop for UseGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The models folder and the list it is checked against.
pub(crate) struct Store {
    dir: PathBuf,
    catalog: &'static [Accepted],
    /// Set when a use-time check found the file wrong; cleared by remove or
    /// a successful add.
    damaged: Mutex<bool>,
    /// One remove, switch, use-check or placing of an added file at a time.
    busy: Mutex<()>,
    /// One add or download at a time. Its copy runs outside `busy`, so the model in use keeps
    /// answering meanwhile; only the placing takes `busy`.
    adding: Mutex<()>,
    /// Run, with the lock held, before the model file is replaced or removed:
    /// the app ends the helper that holds it. A new run cannot start meanwhile
    /// (its use-check finds the lock taken and answers busy).
    before_replace: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Per-instance unit-test barrier at the cancellable placement boundary.
    #[cfg(test)]
    after_placement_lock: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Runs holding the model now (see [`VerifiedModel`]).
    uses: Arc<AtomicUsize>,
    /// Asked to stop the add in progress.
    cancel_add: AtomicBool,
    /// One writer of the cards file at a time: a read-modify-write of the same file and its
    /// `.part` from two threads would lose cards (#305).
    cards_lock: Mutex<()>,
    /// The cards the helper made in this run of the app, by SHA-256, readable at once (the disk
    /// copy is written on a thread of its own): the one place a start, the settings and the
    /// reader's question all read a card from, so they never disagree.
    session_cards: Mutex<Vec<(String, crate::model_limits::ModelCard)>>,
    /// One writer of the speed file at a time (as `cards_lock`).
    speeds_lock: Mutex<()>,
}

/// The one place a file is removed here. The models folder holds a public
/// model file and its half-copied `.part`, never anything of the patient's,
/// so #71's "nothing of theirs is deleted" does not apply: Remove the model
/// really deletes it.
#[allow(clippy::disallowed_methods)]
fn remove_model_file(path: impl AsRef<Path>) -> std::io::Result<()> {
    fs::remove_file(path)
}

const BUFFER_BYTES: usize = 1024 * 1024;
const PART_SUFFIX: &str = ".part";

impl Store {
    pub(crate) fn new(dir: PathBuf, catalog: &'static [Accepted]) -> Self {
        Self {
            dir,
            catalog,
            damaged: Mutex::new(false),
            busy: Mutex::new(()),
            adding: Mutex::new(()),
            before_replace: Mutex::new(None),
            #[cfg(test)]
            after_placement_lock: Mutex::new(None),
            uses: Arc::new(AtomicUsize::new(0)),
            cancel_add: AtomicBool::new(false),
            cards_lock: Mutex::new(()),
            session_cards: Mutex::new(Vec::new()),
            speeds_lock: Mutex::new(()),
        }
    }

    #[cfg(windows)]
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn catalog(&self) -> &'static [Accepted] {
        self.catalog
    }

    fn largest(&self) -> u64 {
        self.catalog.iter().map(|m| m.size_bytes).max().unwrap_or(0)
    }

    /// Names what runs, under the lock, before the model file is replaced or
    /// removed (adds, downloads and removes).
    pub(crate) fn set_before_replace(&self, hook: Box<dyn Fn() + Send + Sync>) {
        *self
            .before_replace
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    fn run_before_replace(&self) {
        if let Some(hook) = self
            .before_replace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            hook();
        }
    }

    /// The add/remove/use lock, or `Busy` when another holds it (an add or
    /// download takes minutes: nothing waits behind it).
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ()>, ModelError> {
        match self.busy.try_lock() {
            Ok(guard) => Ok(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => Ok(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => Err(ModelError::Busy),
        }
    }

    /// The one-add lock (taken before `busy` whenever both are), or `Busy` while another add,
    /// download or remove holds it.
    fn add_lock(&self) -> Result<std::sync::MutexGuard<'_, ()>, ModelError> {
        match self.adding.try_lock() {
            Ok(guard) => Ok(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => Ok(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => Err(ModelError::Busy),
        }
    }

    fn damaged(&self) -> bool {
        *self.damaged.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_damaged(&self, value: bool) {
        *self.damaged.lock().unwrap_or_else(|e| e.into_inner()) = value;
    }

    /// Makes the models folder (private to the user; on Windows readable by
    /// the model helper's AppContainer, which files in it inherit). Also run
    /// at start for a folder that already exists.
    pub(crate) fn prepare_dir(&self) -> Result<(), ModelError> {
        fs::create_dir_all(&self.dir).map_err(|_| ModelError::Storage)?;
        restrict_dir(&self.dir);
        #[cfg(windows)]
        if !crate::model_acl::grant_read(&self.dir, crate::model_acl::APP_CONTAINER) {
            return Err(ModelError::Storage);
        }
        Ok(())
    }

    /// Stops the add in progress, if any: it ends with `Cancelled` and
    /// leaves nothing behind.
    pub(crate) fn cancel_add(&self) {
        self.cancel_add.store(true, Ordering::SeqCst);
    }

    /// Removes any `.part` left by an add that did not finish. (A download
    /// that was cut short keeps its own `.part` to resume: see `download`.)
    pub(crate) fn clean_leftovers(&self) {
        self.clean_leftovers_except(None);
    }

    fn clean_leftovers_except(&self, keep: Option<&str>) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(PART_SUFFIX) && Some(name.as_str()) != keep {
                let _ = remove_model_file(entry.path());
            }
        }
    }

    /// The state for the row. Cheap: sizes only; the hash is checked at use
    /// and sets `Damaged` when it fails.
    pub(crate) fn status(&self, hardware: &dyn Hardware) -> ModelStatus {
        if let Some(reason) = unsupported(&hardware.machine()) {
            return ModelStatus::Unsupported { reason };
        }
        match self.in_use() {
            None => ModelStatus::NotInstalled,
            Some((_, model)) if self.present(model) == Some(true) && !self.damaged() => {
                ModelStatus::Installed {
                    model: info(model),
                    capacity: Some(model.capacity),
                }
            }
            Some(_) => ModelStatus::Damaged,
        }
    }

    /// Adds the file at `source`. `progress(done, total)` is called as
    /// bytes are copied. Nothing is left in the folder on a refusal.
    pub(crate) fn add(
        &self,
        source: &Path,
        hardware: &dyn Hardware,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<ModelInfo, ModelError> {
        let _one_add = self.add_lock()?;
        // Reset inside the lock: only an add that is about to run is not cancelled.
        self.cancel_add.store(false, Ordering::SeqCst);
        if let Some(reason) = unsupported(&hardware.machine()) {
            return Err(ModelError::Unsupported(reason));
        }
        let mut input =
            crate::vault::open_regular_read(source).map_err(|_| ModelError::Unreadable)?;
        let size = input.metadata().map_err(|_| ModelError::Unreadable)?.len();
        self.add_stream(&mut input, size, None, 0, hardware, &mut progress)
    }

    /// The checks and the copy for any byte source (a picked file now; a
    /// download of a pinned address could feed the same): `size` is what the
    /// source says it holds, checked against the list before a byte is read;
    /// then the bytes are streamed through SHA-256 into a `.part` and the
    /// file is kept only on a match. The caller holds the one-add lock; the store lock is taken
    /// only to place the file, so the model in use answers during the copy.
    fn add_stream(
        &self,
        input: &mut dyn Read,
        size: u64,
        want: Option<&Accepted>,
        have: u64,
        hardware: &dyn Hardware,
        progress: &mut impl FnMut(u64, u64),
    ) -> Result<ModelInfo, ModelError> {
        // Size first: nothing larger than the list is read at all.
        if size > self.largest() {
            return Err(ModelError::TooBig);
        }
        let model = self
            .catalog
            .iter()
            .find(|m| m.size_bytes == size && want.is_none_or(|w| w.sha256 == m.sha256))
            .ok_or(ModelError::NotOnList)?;
        self.prepare_dir()?;
        let part_name = format!("{}{PART_SUFFIX}", model.file_name);
        self.clean_leftovers_except((have > 0).then_some(part_name.as_str()));
        let free = hardware.free_disk_bytes(&self.dir);
        // What is still to be written; a resumed `.part` already holds `have`.
        let to_write = size.saturating_sub(have);
        if free.is_none_or(|free| {
            free < to_write
                .saturating_add(DISK_MARGIN_BYTES)
                .max(MIN_FREE_DISK_BYTES)
        }) {
            return Err(ModelError::NotEnoughDisk);
        }
        let part = self.dir.join(&part_name);
        let result = copy_checked(input, &part, model, &self.cancel_add, have, progress);
        if let Err(error) = result {
            // A download cut short (the connection lost, a read that failed)
            // keeps what it has, to resume: only when the source was a
            // download and the file is still short. Cancel is the patient
            // saying no: what arrived is removed (up to the model's size).
            let short = fs::metadata(&part).is_ok_and(|m| m.len() < size);
            let resumable = want.is_some()
                && short
                && matches!(error, ModelError::Unreadable | ModelError::Truncated);
            if !resumable {
                let _ = remove_model_file(&part);
            }
            return Err(error);
        }
        // The placing waits for the store lock (a use-check takes seconds). The model in use
        // when the file arrives stays in use; with none, this one becomes it. The helper ends
        // only when the file it holds is the one replaced.
        let _placing = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(test)]
        if let Some(hook) = self.after_placement_lock.lock().unwrap().as_ref() {
            hook();
        }
        // Cancel can arrive while verification holds the placement lock. It still
        // wins before the staged file replaces anything or the choice changes.
        if self.cancel_add.load(Ordering::SeqCst) {
            let _ = remove_model_file(&part);
            return Err(ModelError::Cancelled);
        }
        let in_use_before = self.in_use().map(|(_, used)| used);
        let replacing_in_use = in_use_before.is_some_and(|used| used.file_name == model.file_name);
        if replacing_in_use {
            if self.uses.load(Ordering::SeqCst) > 0 {
                let _ = remove_model_file(&part);
                return Err(ModelError::Busy);
            }
            self.run_before_replace();
        }
        let target = self.dir.join(model.file_name);
        if fs::rename(&part, &target).is_err() {
            let _ = remove_model_file(&part);
            return Err(ModelError::Storage);
        }
        sync_dir(&self.dir);
        // The damaged mark is the model in use's: only placing that one, or a first one, clears it.
        if replacing_in_use || in_use_before.is_none() {
            self.set_damaged(false);
        }
        let mut choice = self.choice();
        let sha = model.sha256.to_owned();
        choice.added_by_you.retain(|added| *added != sha);
        if want.is_none() {
            choice.added_by_you.push(sha.clone());
        }
        choice.in_use = Some(in_use_before.map_or(sha, |used| used.sha256.to_owned()));
        // A choice that can't be saved leaves the first installed model in use.
        let _ = self.save_choice(&choice);
        Ok(info(model))
    }

    /// Downloads catalog entry `index` from its pinned address through the
    /// same checks as a picked file. Starts only on the patient's click; the
    /// free-disk check comes before any connection.
    pub(crate) fn download(
        &self,
        index: usize,
        opener: &dyn Opener,
        hardware: &dyn Hardware,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<ModelInfo, ModelError> {
        let _one_add = self.add_lock()?;
        // Reset inside the lock: only an add that is about to run is not cancelled.
        self.cancel_add.store(false, Ordering::SeqCst);
        if let Some(reason) = unsupported(&hardware.machine()) {
            return Err(ModelError::Unsupported(reason));
        }
        let model = self.catalog.get(index).ok_or(ModelError::NotOnList)?;
        self.prepare_dir()?;
        // A `.part` from a download that was cut short is resumed (its bytes
        // are hashed again from the start; only the rest is fetched). Any
        // other `.part`, one that cannot be this file's rest, is removed.
        let part_name = format!("{}{PART_SUFFIX}", model.file_name);
        let part = self.dir.join(&part_name);
        let mut have = match fs::symlink_metadata(&part) {
            Ok(meta) if meta.is_file() && meta.len() > 0 && meta.len() < model.size_bytes => {
                meta.len()
            }
            _ => 0,
        };
        self.clean_leftovers_except((have > 0).then_some(part_name.as_str()));
        if have == 0 {
            let _ = remove_model_file(&part);
        }
        let free = hardware.free_disk_bytes(&self.dir);
        if free.is_none_or(|free| {
            free < model
                .size_bytes
                .saturating_sub(have)
                .saturating_add(DISK_MARGIN_BYTES)
                .max(MIN_FREE_DISK_BYTES)
        }) {
            return Err(ModelError::NotEnoughDisk);
        }
        // Publish the accepted download before waiting for the connection or its headers.
        // A row reopened meanwhile can attach, and a Busy second call never reaches here.
        progress(have, model.size_bytes);
        let cancelled = || self.cancel_add.load(Ordering::SeqCst);
        let cancelled_error = || {
            let _ = remove_model_file(&part);
            ModelError::Cancelled
        };
        if cancelled() {
            return Err(cancelled_error());
        }
        let mut opened = opener.open(model, have, &cancelled).map_err(|error| {
            if cancelled() {
                cancelled_error()
            } else {
                match error {
                    OpenerError::Denied | OpenerError::Gone => ModelError::Unavailable,
                    OpenerError::Network | OpenerError::BadRedirect => ModelError::Network,
                }
            }
        })?;
        if opened.start != have {
            // The server sent the file from its start (or from somewhere
            // else): start the `.part` again from nothing.
            if opened.start != 0 {
                return Err(ModelError::Network);
            }
            have = 0;
            let _ = remove_model_file(&part);
        }
        // The server's own length must be the listed size, before a byte is read.
        if opened
            .size
            .is_some_and(|announced| announced != model.size_bytes)
        {
            return Err(ModelError::Network);
        }
        self.add_stream(
            &mut opened.reader,
            model.size_bytes,
            Some(model),
            have,
            hardware,
            &mut progress,
        )
        .map_err(|error| match error {
            // A read that failed here is the connection, not a picked file.
            ModelError::Unreadable | ModelError::Truncated => ModelError::Network,
            other => other,
        })
    }

    /// Deletes catalog entry `index`'s file and its `.part` (the model in use when `None`).
    /// A missing file is not an error. Only removing the model in use ends the helper (which
    /// holds no other); In use then moves to the first installed model left, or to none.
    pub(crate) fn remove(&self, index: Option<usize>) -> Result<(), ModelError> {
        // Not while an add copies: its `.part` is in this folder.
        let _no_add = self.add_lock()?;
        let _one_at_a_time = self.lock()?;
        let in_use = self.in_use().map(|(at, _)| at);
        let Some(index) = index.or(in_use) else {
            self.clean_leftovers();
            return Ok(());
        };
        let model = self.catalog.get(index).ok_or(ModelError::NotOnList)?;
        let removing_in_use = in_use == Some(index);
        if removing_in_use {
            if self.uses.load(Ordering::SeqCst) > 0 {
                return Err(ModelError::Busy);
            }
            self.run_before_replace();
        }
        let part = self.dir.join(format!("{}{PART_SUFFIX}", model.file_name));
        for path in [self.dir.join(model.file_name), part] {
            match remove_model_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(ModelError::Storage),
            }
        }
        self.forget_cards(model.sha256);
        self.forget_speeds(model.sha256);
        let mut choice = self.choice();
        let before = choice.clone();
        choice.added_by_you.retain(|added| added != model.sha256);
        if choice.in_use.as_deref() == Some(model.sha256) {
            choice.in_use = None;
        }
        if choice != before {
            self.save_choice(&choice)?;
        }
        if removing_in_use {
            self.set_damaged(false);
        }
        Ok(())
    }

    /// Checks the installed file again and hands back the open handle: size
    /// on the handle, hash while reading. A mismatch marks the model
    /// damaged.
    pub(crate) fn verified_model(&self) -> Result<VerifiedModel, ModelError> {
        self.verified_model_with(&SystemMemory)
    }

    /// As [`Self::verified_model`], reading free memory from `probe`. On
    /// Linux the sealed copy lives in memory beside the loaded weights, so
    /// what a start needs (`model_runtime::needed_for`: twice the size plus
    /// the working memory, or more when the model's saved card says its
    /// cache is heavy) must be free before it is made; unknown refuses.
    pub(crate) fn verified_model_with(
        &self,
        probe: &dyn MemoryProbe,
    ) -> Result<VerifiedModel, ModelError> {
        let _one_at_a_time = self.lock()?;
        // Windows: the helper's read access to the folder is granted again
        // before each use (cheap, idempotent), so a failure shows here, as
        // "could not be saved", rather than as a silent failed run.
        #[cfg(windows)]
        if self.dir.exists() {
            self.prepare_dir()?;
        }
        // The model in use only: the others stay on disk, unread.
        if let Some((_, model)) = self.in_use() {
            let path = self.dir.join(model.file_name);
            #[cfg(target_os = "linux")]
            {
                let needed = crate::model_runtime::needed_for(
                    model.size_bytes,
                    self.stored_card(model.sha256).as_ref(),
                );
                if probe.available_bytes().is_none_or(|free| free < needed) {
                    return Err(ModelError::Memory);
                }
            }
            #[cfg(not(target_os = "linux"))]
            let _ = probe;
            let file = match open_for_use(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(ModelError::NotInstalled)
                }
                // Windows: another program holds the file open for writing
                // (ERROR_SHARING_VIOLATION): in use, not damaged.
                Err(e) if cfg!(windows) && e.raw_os_error() == Some(32) => {
                    return Err(ModelError::Busy);
                }
                Err(_) => {
                    self.set_damaged(true);
                    return Err(ModelError::Damaged);
                }
            };
            let sized = file.metadata().is_ok_and(|m| m.len() == model.size_bytes);
            let verified = if sized {
                hash_into_handle(file, model.size_bytes, model.sha256)
            } else {
                None
            };
            let Some(file) = verified else {
                self.set_damaged(true);
                return Err(ModelError::Damaged);
            };
            return Ok(VerifiedModel {
                _use: UseGuard::new(&self.uses),
                file,
                path,
                info: ModelInfo {
                    name: model.name.to_owned(),
                    sha256: model.sha256.to_owned(),
                },
                size_bytes: model.size_bytes,
                chat_format: model.chat_format,
            });
        }
        Err(ModelError::NotInstalled)
    }
}

/// Makes `options` open the end of the path as itself: a link there is not followed (#681). On
/// Unix a pipe put there cannot hang the open either.
fn as_itself(options: &mut OpenOptions) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT
        options.custom_flags(0x0020_0000);
    }
}

/// Whether what was opened is a plain file, asked of the handle and not of the path: the path
/// can be changed after any look at it.
fn is_plain(file: &File) -> bool {
    let Ok(metadata) = file.metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT
        if metadata.file_attributes() & 0x0400 != 0 {
            return false;
        }
    }
    metadata.is_file()
}

/// Opens the file at `path` to write it from its start, making it if it is not there. A link
/// where the file should be is refused and what it names is left as it was (#681): the file is
/// emptied only after the handle is known to be a plain file.
fn create_plain(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true);
    as_itself(&mut options);
    let file = options.open(path)?;
    if !is_plain(&file) {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
    }
    file.set_len(0)?;
    Ok(file)
}

/// Opens the installed file for a use. Windows: shared for reading only, so
/// that no other program can write to it while it is held open.
fn open_for_use(path: &Path) -> std::io::Result<File> {
    #[cfg(windows)]
    {
        // The end of the path is opened as itself and checked from the handle (#681): a link
        // put there after a look at the path would otherwise be followed.
        crate::model_identity::open_held(path)
    }
    #[cfg(not(windows))]
    {
        crate::vault::open_regular_read(path)
    }
}

/// Reads exactly `size` bytes from the start, hashing them; when `copy` is
/// given the same bytes are written to it as they are read. `None` when the
/// file is shorter or longer, or a read or write fails.
fn hash_stream(file: &mut File, size: u64, mut copy: Option<&mut File>) -> Option<String> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_BYTES];
    let mut total = 0u64;
    let mut reader = file.take(size + 1);
    loop {
        let n = reader.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > size {
            return None;
        }
        hasher.update(&buffer[..n]);
        if let Some(copy) = copy.as_deref_mut() {
            copy.write_all(&buffer[..n]).ok()?;
        }
    }
    (total == size).then(|| hex(&hasher.finalize()))
}

/// The handle the helper loads from, once the content matches `sha256`.
/// Linux: a sealed memfd holding the bytes that were hashed, one pass, so
/// nothing another process writes to the file afterwards can reach the
/// helper. Elsewhere: the file itself, rewound (macOS: read handle; Windows:
/// held with writers denied, see [`open_for_use`]).
fn hash_into_handle(mut file: File, size: u64, sha256: &str) -> Option<File> {
    #[cfg(target_os = "linux")]
    {
        let mut sealed = sealed_memfd()?;
        if hash_stream(&mut file, size, Some(&mut sealed))? != sha256 {
            return None;
        }
        seal(&sealed)?;
        sealed.seek(SeekFrom::Start(0)).ok()?;
        Some(sealed)
    }
    #[cfg(not(target_os = "linux"))]
    {
        if hash_stream(&mut file, size, None)? != sha256 {
            return None;
        }
        file.seek(SeekFrom::Start(0)).ok()?;
        Some(file)
    }
}

#[cfg(target_os = "linux")]
fn sealed_memfd() -> Option<File> {
    use std::os::fd::FromRawFd;
    // SAFETY: a NUL-terminated name and known flags; the descriptor, when
    // valid, is owned by the File made from it.
    let fd = unsafe {
        libc::memfd_create(
            c"mycarlos-model".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    // SAFETY: `fd` is a fresh descriptor nobody else holds.
    (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) })
}

#[cfg(target_os = "linux")]
fn seal(file: &File) -> Option<()> {
    use std::os::fd::AsRawFd;
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: the descriptor is valid for the call.
    (unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) } == 0).then_some(())
}

// --- Memory --------------------------------------------------------------

/// This computer's free-memory reading for the runner's budget. Linux:
/// `MemAvailable`. macOS: free, speculative, purgeable and file-backed
/// pages from the vm sysctls. Windows: `ullAvailPhys`. A reading that fails
/// is "unknown", and unknown refuses.
pub(crate) struct SystemMemory;

impl MemoryProbe for SystemMemory {
    fn available_bytes(&self) -> Option<u64> {
        #[cfg(target_os = "linux")]
        {
            meminfo_kib(&fs::read_to_string("/proc/meminfo").ok()?, "MemAvailable:")
        }
        #[cfg(target_os = "macos")]
        {
            macos_available_bytes()
        }
        #[cfg(windows)]
        {
            windows_memory().map(|status| status.available)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            None
        }
    }
}

/// The memory this computer has in all, for the hardware check (8 GB).
pub(crate) fn total_memory_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        meminfo_kib(&fs::read_to_string("/proc/meminfo").ok()?, "MemTotal:")
    }
    #[cfg(target_os = "macos")]
    {
        macos_sysctl_u64("hw.memsize")
    }
    #[cfg(windows)]
    {
        windows_memory().map(|status| status.total)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        None
    }
}

/// `MemAvailable:   12345 kB` → bytes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn meminfo_kib(meminfo: &str, key: &str) -> Option<u64> {
    let line = meminfo.lines().find(|line| line.starts_with(key))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kib.checked_mul(1024)
}

#[cfg(target_os = "macos")]
fn macos_sysctl_u64(name: &str) -> Option<u64> {
    let name = std::ffi::CString::new(name).ok()?;
    let mut value = [0u8; 8];
    let mut len = value.len();
    // SAFETY: `name` is NUL-terminated; `value` and `len` describe a valid buffer.
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    match (status, len) {
        (0, 8) => Some(u64::from_ne_bytes(value)),
        (0, 4) => Some(u64::from(u32::from_ne_bytes([
            value[0], value[1], value[2], value[3],
        ]))),
        _ => None,
    }
}

/// Pages a new program can have without pushing others to swap: free,
/// speculative, purgeable, and file-backed (the cache gives them up).
#[cfg(target_os = "macos")]
fn macos_available_bytes() -> Option<u64> {
    let page = macos_sysctl_u64("vm.pagesize").or_else(|| macos_sysctl_u64("hw.pagesize"))?;
    let mut pages = 0u64;
    for name in [
        "vm.page_free_count",
        "vm.page_speculative_count",
        "vm.page_purgeable_count",
        "vm.page_pageable_external_count",
    ] {
        pages = pages.checked_add(macos_sysctl_u64(name)?)?;
    }
    pages.checked_mul(page)
}

#[cfg(windows)]
struct WindowsMemory {
    total: u64,
    available: u64,
}

#[cfg(windows)]
fn windows_memory() -> Option<WindowsMemory> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a valid MEMORYSTATUSEX with its length set.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(WindowsMemory {
        total: status.ullTotalPhys,
        available: status.ullAvailPhys,
    })
}

fn copy_checked(
    input: &mut dyn Read,
    part: &Path,
    model: &Accepted,
    cancel: &AtomicBool,
    have: u64,
    progress: &mut impl FnMut(u64, u64),
) -> Result<(), ModelError> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_BYTES];
    let mut done = 0u64;
    // Retained bytes count as downloaded while they are checked again. A server that
    // restarts from zero passes have=0, so that real restart is still shown.
    progress(have, model.size_bytes);
    let mut output = if have > 0 {
        // Resuming: hash what is already there, from its start, then append.
        // The look at this path that found `have` bytes was a network round trip ago: what is
        // opened now is opened as itself and checked from the handle (#681).
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        as_itself(&mut options);
        let mut kept = options.open(part).map_err(|_| ModelError::Storage)?;
        if !is_plain(&kept) {
            return Err(ModelError::Storage);
        }
        if kept.metadata().map_err(|_| ModelError::Storage)?.len() != have {
            return Err(ModelError::Storage);
        }
        let mut prefix = Read::take(&mut kept, have);
        while done < have {
            if cancel.load(Ordering::SeqCst) {
                return Err(ModelError::Cancelled);
            }
            let n = prefix.read(&mut buffer).map_err(|_| ModelError::Storage)?;
            if n == 0 {
                return Err(ModelError::Storage);
            }
            hasher.update(&buffer[..n]);
            done += n as u64;
            progress(have, model.size_bytes);
        }
        kept.seek(SeekFrom::End(0))
            .map_err(|_| ModelError::Storage)?;
        kept
    } else {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(part).map_err(|_| ModelError::Storage)?
    };
    // One byte more than what is left is read, so a source that grew is seen.
    let mut reader = Read::take(input, model.size_bytes - have + 1);
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(ModelError::Cancelled);
        }
        let n = reader.read(&mut buffer).map_err(|_| {
            if cancel.load(Ordering::SeqCst) {
                ModelError::Cancelled
            } else {
                ModelError::Unreadable
            }
        })?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > model.size_bytes {
            return Err(ModelError::Truncated);
        }
        hasher.update(&buffer[..n]);
        output
            .write_all(&buffer[..n])
            .map_err(|_| ModelError::Storage)?;
        progress(done, model.size_bytes);
    }
    if done != model.size_bytes {
        return Err(ModelError::Truncated);
    }
    if hex(&hasher.finalize()) != model.sha256 {
        return Err(ModelError::WrongHash);
    }
    output.sync_all().map_err(|_| ModelError::Storage)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn restrict_dir(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Whether `path` is a regular file (not a link, a pipe or a device), without opening it.
fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(handle) = File::open(dir) {
        let _ = handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

#[cfg(test)]
mod refusal_tests;

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Machine, Option<u64>);
    impl Hardware for Fixed {
        fn machine(&self) -> Machine {
            self.0
        }
        fn free_disk_bytes(&self, _dir: &Path) -> Option<u64> {
            self.1
        }
    }
    fn good() -> Fixed {
        Fixed(
            Machine {
                desktop_64: true,
                ram_total_bytes: Some(16 << 30),
                avx2: true,
            },
            Some(100 << 30),
        )
    }

    /// A FAKE entry: its file is 1 MiB of pseudo-random bytes made now, and
    /// its hash is computed from them. Nothing here is a real model.
    fn fake(size: usize) -> (Vec<u8>, &'static [Accepted]) {
        let mut state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
            | 1;
        let bytes: Vec<u8> = (0..size)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect();
        let sha: &'static str = Box::leak(hex(&Sha256::digest(&bytes)).into_boxed_str());
        let list = vec![Accepted {
            name: "FAKE model",
            file_name: "fake.gguf",
            size_bytes: size as u64,
            sha256: sha,
            licence: "none",
            notices: &[],
            source_url: "https://example.invalid/fake",
            chat_format: crate::model_helper::ChatFormat::Builtin,
            capacity: Capacity::HELPER,
            listed: true,
        }];
        (bytes, Box::leak(list.into_boxed_slice()))
    }

    fn setup(size: usize) -> (tempfile::TempDir, Vec<u8>, Store) {
        let temp = tempfile::tempdir().unwrap();
        let (bytes, list) = fake(size);
        let store = Store::new(temp.path().join("models"), list);
        (temp, bytes, store)
    }

    fn source(temp: &tempfile::TempDir, bytes: &[u8]) -> PathBuf {
        let path = temp.path().join("picked.gguf");
        fs::write(&path, bytes).unwrap();
        path
    }

    fn folder_names(store: &Store) -> Vec<String> {
        fs::read_dir(&store.dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Two FAKE entries (`a.gguf` and `b.gguf`, of different sizes); `listed_b` says whether the
    /// second is listed.
    fn two(listed_b: bool) -> (tempfile::TempDir, Vec<u8>, Vec<u8>, Store) {
        let (a, first) = fake(1 << 20);
        let (b, second) = fake((1 << 20) + 4096);
        let list = vec![
            Accepted {
                file_name: "a.gguf",
                name: "FAKE model A",
                ..first[0]
            },
            Accepted {
                file_name: "b.gguf",
                name: "FAKE model B",
                listed: listed_b,
                ..second[0]
            },
        ];
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(
            temp.path().join("models"),
            Box::leak(list.into_boxed_slice()),
        );
        (temp, a, b, store)
    }

    fn row(store: &Store, index: usize) -> (RowState, bool, bool) {
        let rows = store.models();
        let row = rows.iter().find(|row| row.index == index).unwrap();
        (row.state, row.added_by_you, row.in_use)
    }

    #[test]
    fn catalog_changes_cancel_only_the_answer_owned_by_the_model_in_use() {
        use crate::local_runner::{AnswerLimit, Runner, RunnerConfig, RunnerError, SummaryRequest};
        use std::time::Duration;

        let (temp, a, b, store) = two(true);
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        let runner = Arc::new(Runner::new(RunnerConfig {
            command: temp.path().join("NEVER-EXECUTED-FAKE-HELPER"),
            args: vec![],
            needed_bytes: 1,
            start_timeout: Duration::from_secs(1),
            answer_limit: AnswerLimit::fixed(Duration::from_secs(1)),
            memory_limit_bytes: None,
            expected_model: None,
            model_file: None,
            sandboxed: false,
            generation_threads: None,
        }));
        let stopping = Arc::clone(&runner);
        store.set_before_replace(Box::new(move || {
            stopping.cancel_all();
            stopping.stop();
        }));
        let old = runner.ticket();
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        assert!(
            runner.is_current(old),
            "adding an inactive file keeps the answer"
        );
        store.remove(Some(1)).unwrap();
        assert!(
            runner.is_current(old),
            "removing an inactive file keeps the answer"
        );
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        store.use_model(0).unwrap();
        assert!(
            runner.is_current(old),
            "reselecting In use keeps the answer"
        );
        store.use_model(1).unwrap();
        assert!(
            !runner.is_current(old),
            "switching cancels the previous answer"
        );
        let request = SummaryRequest {
            lang: "en".into(),
            pages: vec![],
            max_sentences: 1,
        };
        assert!(matches!(
            runner.summarize(old, &request),
            Err(RunnerError::Cancelled)
        ));
        let next = runner.ticket();
        store.remove(Some(0)).unwrap();
        assert!(
            runner.is_current(next),
            "old-file removal cannot cancel the new answer"
        );
        assert!(!runner.is_running());
        assert_eq!(runner.last_stats(), None);
        store.remove(Some(1)).unwrap();
        assert!(
            !runner.is_current(next),
            "removing In use cancels its answer"
        );
        assert!(matches!(
            runner.summarize(next, &request),
            Err(RunnerError::Cancelled)
        ));
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
    }

    #[test]
    fn the_chosen_catalog_file_is_reverified_without_falling_back_to_another_model() {
        let (temp, a, b, store) = two(true);
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        store.use_model(1).unwrap();
        let mut changed = b;
        changed[0] ^= 1;
        fs::write(store.dir.join("b.gguf"), changed).unwrap();
        assert_eq!(store.verified_model().err(), Some(ModelError::Damaged));
        assert_eq!(store.status(&good()), ModelStatus::Damaged);
        assert_eq!(row(&store, 1), (RowState::Damaged, true, true));
        assert_eq!(row(&store, 0), (RowState::Installed, true, false));
        assert!(store.installed_size().is_some());
        store.use_model(0).unwrap();
        let mut verified = store.verified_model().unwrap();
        let mut bytes = vec![];
        verified.file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, a);
        assert_eq!(verified.info.sha256, store.catalog[0].sha256);
    }

    #[test]
    fn cancel_after_the_placement_lock_leaves_no_model_or_choice_change() {
        use std::sync::mpsc;
        use std::time::Duration;

        let (temp, a, b, store) = two(true);
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        let choice_before = fs::read(store.choice_path()).unwrap();
        let picked_b = temp.path().join("picked-b.gguf");
        fs::write(&picked_b, &b).unwrap();
        let stopped = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&stopped);
        store.set_before_replace(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        let (placed, at_placement) = mpsc::channel();
        let (release, wait_release) = mpsc::channel();
        let wait_release = Mutex::new(wait_release);
        *store.after_placement_lock.lock().unwrap() = Some(Box::new(move || {
            // Copy, hash, sync and lock acquisition are complete. Pause before
            // the cancellation check; a pre-lock-only check cannot pass this test.
            placed.send(()).unwrap();
            wait_release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
        }));
        let store = Arc::new(store);
        let (copied, at_copy_end) = mpsc::channel();
        let busy = store.busy.lock().unwrap();
        let adding = {
            let worker = Arc::clone(&store);
            std::thread::spawn(move || {
                let mut reported = false;
                worker.add(&picked_b, &good(), |done, total| {
                    if done == total && !reported {
                        reported = true;
                        copied.send(()).unwrap();
                    }
                })
            })
        };
        // A concurrent verification may own this lock during the entire copy.
        at_copy_end.recv_timeout(Duration::from_secs(10)).unwrap();
        drop(busy);
        at_placement.recv_timeout(Duration::from_secs(10)).unwrap();
        store.cancel_add();
        release.send(()).unwrap();
        assert_eq!(adding.join().unwrap().unwrap_err(), ModelError::Cancelled);
        assert_eq!(folder_names(&store), ["a.gguf"]);
        assert_eq!(fs::read(store.choice_path()).unwrap(), choice_before);
        assert_eq!(fs::read(store.dir.join("a.gguf")).unwrap(), a);
        assert_eq!(row(&store, 0), (RowState::Installed, true, true));
        assert_eq!(row(&store, 1), (RowState::NotDownloaded, false, false));
        assert_eq!(stopped.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn several_models_stay_on_disk_and_the_first_installed_is_in_use() {
        let (temp, a, b, store) = two(true);
        assert_eq!(row(&store, 0), (RowState::NotDownloaded, false, false));
        assert_eq!(row(&store, 1), (RowState::NotDownloaded, false, false));
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
        // B first: it is in use. Then A: B stays in use; both are there, added by you.
        let b_info = store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        assert_eq!(row(&store, 0), (RowState::Installed, true, false));
        assert_eq!(row(&store, 1), (RowState::Installed, true, true));
        assert_eq!(
            store.status(&good()),
            ModelStatus::Installed {
                model: b_info,
                capacity: Some(Capacity::HELPER)
            }
        );
        let mut names = folder_names(&store);
        names.sort();
        assert_eq!(names, ["a.gguf", "b.gguf"]);
        // Only the model in use is read for a run.
        let mut verified = store.verified_model().unwrap();
        let mut read = Vec::new();
        verified.file.read_to_end(&mut read).unwrap();
        assert_eq!(read, b);
    }

    #[test]
    fn choosing_another_model_ends_the_helper_and_is_kept_outside_the_folder() {
        let (temp, a, b, store) = two(true);
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        let ended = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&ended);
        store.set_before_replace(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        // The one in use already: nothing ends.
        store.use_model(0).unwrap();
        assert_eq!(ended.load(Ordering::SeqCst), 0);
        let b_info = store.use_model(1).unwrap();
        assert_eq!(ended.load(Ordering::SeqCst), 1);
        assert_eq!(
            store.status(&good()),
            ModelStatus::Installed {
                model: b_info,
                capacity: Some(Capacity::HELPER)
            }
        );
        // Remembered beside the models folder, not in it; a new store reads it.
        assert!(temp.path().join(CHOICE_FILE).is_file());
        assert!(!folder_names(&store)
            .iter()
            .any(|name| name.ends_with(".json")));
        let again = Store::new(store.dir.clone(), store.catalog);
        assert_eq!(row(&again, 1), (RowState::Installed, true, true));
        // Only installed models can be chosen.
        assert_eq!(store.use_model(7).unwrap_err(), ModelError::NotOnList);
        store.remove(Some(0)).unwrap();
        assert_eq!(store.use_model(0).unwrap_err(), ModelError::NotInstalled);
        // Busy while a run holds the model.
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        let _held = store.verified_model().unwrap();
        assert_eq!(store.use_model(0).unwrap_err(), ModelError::Busy);
    }

    #[test]
    fn adding_another_model_leaves_the_one_in_use_answering_during_the_copy() {
        let (temp, a, b, store) = two(true);
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        let ended = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&ended);
        store.set_before_replace(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        let picked_a = source(&temp, &a);
        let picked_b = temp.path().join("b-picked.gguf");
        fs::write(&picked_b, &b).unwrap();
        let mut checked = false;
        store
            .add(&picked_b, &good(), |done, total| {
                if checked || done == 0 || done >= total {
                    return;
                }
                checked = true;
                // Mid-copy: A still verifies and is read whole; a second add or a remove waits
                // for none and is refused.
                let mut verified = store.verified_model().unwrap();
                let mut read = Vec::new();
                verified.file.read_to_end(&mut read).unwrap();
                assert_eq!(read, a);
                drop(verified);
                assert_eq!(
                    store.add(&picked_a, &good(), |_, _| {}).unwrap_err(),
                    ModelError::Busy
                );
                assert_eq!(store.remove(Some(0)).unwrap_err(), ModelError::Busy);
            })
            .unwrap();
        assert!(checked);
        assert_eq!(ended.load(Ordering::SeqCst), 0);
        assert_eq!(row(&store, 0), (RowState::Installed, true, true));
        assert_eq!(row(&store, 1), (RowState::Installed, true, false));
        // Adding the model in use again replaces the file its helper holds: that ends it.
        store.add(&picked_a, &good(), |_, _| {}).unwrap();
        assert_eq!(ended.load(Ordering::SeqCst), 1);
        assert_eq!(row(&store, 0), (RowState::Installed, true, true));
    }

    #[test]
    fn removing_the_model_in_use_moves_in_use_to_another_installed_one() {
        let (temp, a, b, store) = two(true);
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        let ended = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&ended);
        store.set_before_replace(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        // Removing one not in use leaves the helper alone.
        store.remove(Some(1)).unwrap();
        assert_eq!(ended.load(Ordering::SeqCst), 0);
        assert_eq!(row(&store, 1), (RowState::NotDownloaded, false, false));
        assert_eq!(row(&store, 0), (RowState::Installed, true, true));
        // Back, then chosen, then removed: In use moves to A.
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        store.use_model(1).unwrap();
        store.remove(None).unwrap();
        assert_eq!(row(&store, 0), (RowState::Installed, true, true));
        // The last one gone: none in use.
        store.remove(None).unwrap();
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn a_model_installed_before_the_choice_existed_stays_in_use_when_another_comes() {
        let (temp, a, b, store) = two(true);
        // B's file put there before #276, with no choice saved.
        store.prepare_dir().unwrap();
        fs::write(store.dir.join("b.gguf"), &b).unwrap();
        assert_eq!(row(&store, 1), (RowState::Installed, false, true));
        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        assert_eq!(row(&store, 1), (RowState::Installed, false, true));
        assert_eq!(row(&store, 0), (RowState::Installed, true, false));
        // A choice file that can't be read is no choice: the first installed is in use.
        fs::write(temp.path().join(CHOICE_FILE), b"{not json").unwrap();
        assert!(row(&store, 0).2);
    }

    #[test]
    fn a_model_that_is_not_listed_shows_only_once_it_is_on_this_computer() {
        let (temp, _a, b, store) = two(false);
        assert!(store.models().iter().all(|row| row.index != 1));
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        assert_eq!(row(&store, 1), (RowState::Installed, true, true));
    }

    #[test]
    fn adds_a_matching_file_and_reports_it_installed_and_verifies_it() {
        let (temp, bytes, store) = setup(1 << 20);
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
        let mut last = (0, 0);
        let info = store
            .add(&source(&temp, &bytes), &good(), |d, t| last = (d, t))
            .unwrap();
        assert_eq!(last, (1 << 20, 1 << 20));
        assert_eq!(
            store.status(&good()),
            ModelStatus::Installed {
                model: info,
                capacity: Some(Capacity::HELPER)
            }
        );
        assert_eq!(folder_names(&store), ["fake.gguf"]);
        let mut verified = store.verified_model().unwrap();
        assert_eq!(verified.size_bytes, 1 << 20);
        // The handle holds the bytes that were hashed, from the start.
        let mut read = Vec::new();
        verified.file.read_to_end(&mut read).unwrap();
        assert_eq!(read, bytes);
        // The original stays where it was.
        assert!(temp.path().join("picked.gguf").exists());
    }

    #[test]
    fn wrong_hash_is_refused_and_leaves_nothing() {
        let (temp, mut bytes, store) = setup(1 << 20);
        bytes[500_000] ^= 1;
        let error = store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap_err();
        assert_eq!(error, ModelError::WrongHash);
        assert!(folder_names(&store).is_empty());
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
    }

    #[test]
    fn wrong_size_is_refused_before_anything_is_copied() {
        let (temp, bytes, store) = setup(1 << 20);
        let error = store
            .add(&source(&temp, &bytes[..(1 << 20) - 1]), &good(), |_, _| {
                panic!("read")
            })
            .unwrap_err();
        assert_eq!(error, ModelError::NotOnList);
        assert!(!store.dir.exists() || folder_names(&store).is_empty());
    }

    #[test]
    fn a_file_larger_than_every_entry_is_too_big() {
        let (temp, bytes, store) = setup(1 << 20);
        let mut more = bytes.clone();
        more.push(0);
        let error = store
            .add(&source(&temp, &more), &good(), |_, _| panic!("read"))
            .unwrap_err();
        assert_eq!(error, ModelError::TooBig);
    }

    #[test]
    fn a_shorter_copy_is_not_on_the_list() {
        let (temp, bytes, store) = setup(1 << 20);
        let error = store
            .add(
                &source(&temp, &bytes[..bytes.len() / 2]),
                &good(),
                |_, _| {},
            )
            .unwrap_err();
        assert_eq!(error, ModelError::NotOnList);
    }

    #[test]
    fn a_leftover_part_is_cleaned_before_an_add_and_at_start() {
        let (temp, bytes, store) = setup(1 << 20);
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.dir.join("fake.gguf.part"), b"old").unwrap();
        store.clean_leftovers();
        assert!(folder_names(&store).is_empty());
        fs::write(store.dir.join("fake.gguf.part"), b"old").unwrap();
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        assert_eq!(folder_names(&store), ["fake.gguf"]);
    }

    fn a_card(context_made: u32) -> crate::model_limits::ModelCard {
        crate::model_limits::ModelCard {
            architecture: "qwen35".to_owned(),
            trained_context: 262_144,
            context_made,
            parameters: 4_330_000_000,
            layers: 32,
            vocabulary: 248_320,
            recurrent: false,
            hybrid: true,
            kv_bytes_per_token: 32 * 1024,
            weights_bytes: 3_013_000_000,
        }
    }

    /// What the AI runtime is handed at a start (`RuntimeSource`): the model in use, checked again,
    /// with its card. Where this computer cannot run the helper (a Mac today), every start is
    /// refused as unsupported before the store is read, whatever is installed.
    #[test]
    fn the_runtime_is_given_the_model_in_use_checked_again_with_its_card() {
        use crate::model_runtime::{ModelSource, Unavailable};
        let here_unsupported = unsupported(&Here.machine()).is_some();
        let or_unsupported = |reason| {
            if here_unsupported {
                Unavailable::Unsupported
            } else {
                reason
            }
        };
        let (temp, a, b, store) = two(true);
        let store = Arc::new(store);
        let runtime = RuntimeSource(Arc::clone(&store));
        // Nothing installed: no size, no card, and the start is told why.
        assert_eq!(runtime.installed_size(), None);
        assert!(runtime.card().is_none());
        assert_eq!(
            runtime.verified().err(),
            Some(or_unsupported(Unavailable::NotInstalled))
        );

        store.add(&source(&temp, &a), &good(), |_, _| {}).unwrap();
        store.add(&source(&temp, &b), &good(), |_, _| {}).unwrap();
        store.use_model(1).unwrap();
        let card = a_card(8192);
        store.remember_card(store.catalog[1].sha256, &card);
        // The second model is in use: its size and its card, not the first one's.
        assert_eq!(runtime.installed_size(), Some(b.len() as u64));
        assert_eq!(runtime.card(), Some(card.clone()));
        match runtime.verified() {
            Ok(mut verified) => {
                assert!(!here_unsupported);
                assert_eq!(verified.info.sha256, store.catalog[1].sha256);
                assert_eq!(verified.size_bytes, b.len() as u64);
                assert_eq!(verified.card, Some(card));
                let mut bytes = vec![];
                verified.file.read_to_end(&mut bytes).unwrap();
                assert_eq!(bytes, b);
            }
            Err(reason) => {
                assert!(here_unsupported, "refused: {reason:?}");
                assert_eq!(reason, Unavailable::Unsupported);
            }
        }

        // Changed on disk: refused as damaged, never handed over.
        let mut changed = b.clone();
        changed[0] ^= 1;
        fs::write(store.dir.join("b.gguf"), changed).unwrap();
        assert_eq!(
            runtime.verified().err(),
            Some(or_unsupported(Unavailable::Damaged))
        );
    }

    #[test]
    fn a_saved_card_comes_back_for_this_build_and_is_replaced_by_a_newer_one() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let sha = "ab".repeat(32);
        assert!(store.stored_card(&sha).is_none());
        store.save_card(&sha, &a_card(8_192));
        assert_eq!(store.stored_card(&sha), Some(a_card(8_192)));
        store.save_card(&sha, &a_card(4_096));
        assert_eq!(store.stored_card(&sha), Some(a_card(4_096)));
        // Another model's card is not this one's.
        assert!(store.stored_card(&"cd".repeat(32)).is_none());
        // The file sits beside the models folder, never inside it (where the helper reads).
        assert!(store.cards_path().is_file());
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn a_card_from_another_helper_build_is_not_used() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let sha = "ab".repeat(32);
        let other = crate::model_limits::StoredCard {
            sha256: sha.clone(),
            helper_build: "0.0.0+old-contract".to_owned(),
            card: a_card(8_192),
        };
        fs::write(
            store.cards_path(),
            crate::model_limits::card_file_bytes(&[other]).unwrap(),
        )
        .unwrap();
        assert!(store.stored_card(&sha).is_none());
        // Saving now keeps the old build's entry and adds this one.
        store.save_card(&sha, &a_card(4_096));
        assert_eq!(store.stored_card(&sha), Some(a_card(4_096)));
        assert_eq!(store.saved_cards().len(), 2);
    }

    #[test]
    fn a_tampered_cards_file_is_no_file_and_a_save_replaces_it() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let sha = "ab".repeat(32);
        for bad in [
            b"garbage".to_vec(),
            vec![b' '; crate::model_limits::MAX_CARDS_FILE_BYTES + 10],
            br#"{"v":1,"entries":[],"extra":true}"#.to_vec(),
            br#"{"v":9,"entries":[]}"#.to_vec(),
        ] {
            fs::write(store.cards_path(), &bad).unwrap();
            assert!(store.stored_card(&sha).is_none());
            assert!(store.saved_cards().is_empty());
        }
        // A forged entry that claims more than the helper was ever asked for is dropped; so is a
        // card for a file that is not a hash.
        let mut forged = serde_json::json!({
            "v": 1,
            "entries": [{
                "sha256": sha,
                "helperBuild": crate::model_limits::helper_build(),
                "card": serde_json::to_value(a_card(8_192)).unwrap()
            }]
        });
        forged["entries"][0]["card"]["contextMade"] = serde_json::json!(4_000_000);
        fs::write(store.cards_path(), forged.to_string()).unwrap();
        assert!(store.stored_card(&sha).is_none());
        store.save_card(&sha, &a_card(8_192));
        assert_eq!(store.stored_card(&sha), Some(a_card(8_192)));
    }

    #[cfg(unix)]
    #[test]
    fn something_that_is_not_a_regular_file_is_no_cards_file_and_is_never_written_over() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let sha = "ab".repeat(32);
        // A directory in the file's place: no cards, and a save leaves it alone.
        fs::create_dir(store.cards_path()).unwrap();
        assert!(store.saved_cards().is_empty());
        store.save_card(&sha, &a_card(8_192));
        assert!(store.cards_path().is_dir());
        assert!(store.stored_card(&sha).is_none());
        // A link to a real file is not followed either (a fresh folder: nothing is removed here).
        let (_temp, _bytes, store) = setup(1 << 20);
        let target = store.cards_path().with_extension("target");
        fs::write(
            &target,
            crate::model_limits::card_file_bytes(&[crate::model_limits::StoredCard {
                sha256: sha.clone(),
                helper_build: crate::model_limits::helper_build(),
                card: a_card(8_192),
            }])
            .unwrap(),
        )
        .unwrap();
        std::os::unix::fs::symlink(&target, store.cards_path()).unwrap();
        assert!(store.stored_card(&sha).is_none());
    }

    #[test]
    fn writers_of_the_cards_file_do_not_lose_each_others_cards() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let store = Arc::new(store);
        let threads: Vec<_> = (0..8)
            .map(|n| {
                let store = Arc::clone(&store);
                std::thread::spawn(move || {
                    for round in 0..5 {
                        store.save_card(&format!("{:064x}", n * 10 + round), &a_card(8_192));
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        // 40 distinct models, all kept up to the limit of 32 (the newest), none lost to a race.
        assert_eq!(
            store.saved_cards().len(),
            crate::model_limits::MAX_STORED_CARDS
        );
    }

    #[test]
    fn a_measured_speed_is_kept_per_model_build_and_threads_and_forgotten_with_the_model() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let sha = store.catalog()[0].sha256;
        let speed = crate::speed_check::Speed {
            prompt_milli_tps: 9_000,
            answer_milli_tps: 2_500,
        };
        assert!(store.speed_for(sha, 2).is_none());
        assert!(store.save_speed(sha, 2, speed, 5));
        assert_eq!(store.speed_for(sha, 2), Some(speed));
        // Another thread count is another measurement; none is borrowed.
        assert!(store.speed_for(sha, 3).is_none());
        let faster = crate::speed_check::Speed {
            prompt_milli_tps: 20_000,
            ..speed
        };
        assert!(store.save_speed(sha, 2, faster, 6));
        assert_eq!(store.speed_for(sha, 2), Some(faster));
        assert_eq!(store.saved_speeds().len(), 1);
        // Beside the models folder, never inside it.
        assert!(store.speeds_path().is_file());
        assert!(folder_names(&store).iter().all(|name| name == "fake.gguf"));
        store.remove(None).unwrap();
        assert!(store.speed_for(sha, 2).is_none());
    }

    #[test]
    fn a_tampered_or_odd_speed_file_is_no_measurement_and_never_written_over() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let sha = "ab".repeat(32);
        for bad in [
            b"garbage".to_vec(),
            vec![b' '; crate::speed_check::MAX_SPEED_FILE_BYTES + 10],
            br#"{"v":1,"entries":[],"extra":true}"#.to_vec(),
        ] {
            fs::write(store.speeds_path(), &bad).unwrap();
            assert!(store.speed_for(&sha, 2).is_none());
        }
        // A rate out of range is dropped from an otherwise good file.
        let mut value = serde_json::json!({"v": 1, "entries": [{
            "sha256": sha,
            "helperBuild": crate::model_limits::helper_build(),
            "threads": 2,
            "speed": {"promptMilliTps": 9, "answerMilliTps": 2500},
            "atMs": 1
        }]});
        fs::write(store.speeds_path(), value.to_string()).unwrap();
        assert!(store.speed_for(&sha, 2).is_none());
        value["entries"][0]["speed"]["promptMilliTps"] = serde_json::json!(9_000);
        fs::write(store.speeds_path(), value.to_string()).unwrap();
        assert_eq!(
            store.speed_for(&sha, 2).map(|s| s.prompt_milli_tps),
            Some(9_000)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_where_the_speed_file_goes_is_left_alone() {
        let (_temp, _bytes, store) = setup(1 << 20);
        fs::create_dir(store.speeds_path()).unwrap();
        let speed = crate::speed_check::Speed {
            prompt_milli_tps: 9_000,
            answer_milli_tps: 2_500,
        };
        assert!(!store.save_speed(&"ab".repeat(32), 2, speed, 1));
        assert!(store.speeds_path().is_dir());
        assert!(store.speed_for(&"ab".repeat(32), 2).is_none());
    }

    #[test]
    fn a_save_that_cannot_be_written_is_ignored_and_remove_forgets_the_models_cards() {
        // No parent folder to write in: nothing happens, nothing panics.
        let store = Store::new(
            PathBuf::from("/nonexistent-dir-for-test/a/models"),
            fake(1 << 20).1,
        );
        store.save_card(&"ab".repeat(32), &a_card(8_192));
        assert!(store.stored_card(&"ab".repeat(32)).is_none());
        // Removing a model forgets its cards (and only its own).
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let sha = store.catalog[0].sha256;
        store.save_card(sha, &a_card(8_192));
        store.save_card(&"cd".repeat(32), &a_card(4_096));
        store.remove(None).unwrap();
        assert!(store.stored_card(sha).is_none());
        assert_eq!(store.stored_card(&"cd".repeat(32)), Some(a_card(4_096)));
    }

    #[test]
    fn remove_deletes_the_model_and_a_part_and_is_repeatable() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        fs::write(store.dir.join("fake.gguf.part"), b"x").unwrap();
        store.remove(None).unwrap();
        assert!(folder_names(&store).is_empty());
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
        store.remove(None).unwrap();
    }

    #[test]
    fn a_changed_installed_file_is_damaged_at_use_and_after_remove_is_clear() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let mut changed = bytes.clone();
        changed[10] ^= 1;
        fs::write(store.dir.join("fake.gguf"), &changed).unwrap();
        assert_eq!(store.verified_model().err(), Some(ModelError::Damaged));
        assert_eq!(store.status(&good()), ModelStatus::Damaged);
        store.remove(None).unwrap();
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
    }

    #[test]
    fn an_installed_file_of_the_wrong_size_is_damaged_in_status() {
        let (_temp, _bytes, store) = setup(1 << 20);
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.dir.join("fake.gguf"), b"short").unwrap();
        assert_eq!(store.status(&good()), ModelStatus::Damaged);
        assert_eq!(store.verified_model().err(), Some(ModelError::Damaged));
    }

    #[test]
    fn a_file_that_shrinks_while_being_read_is_truncated() {
        let (temp, bytes, store) = setup(3 << 20);
        let path = source(&temp, &bytes);
        let shrink = path.clone();
        let error = store
            .add(&path, &good(), |done, _| {
                if done == 0 {
                    return;
                }
                let f = OpenOptions::new().write(true).open(&shrink).unwrap();
                f.set_len(1 << 20).unwrap();
            })
            .unwrap_err();
        assert_eq!(error, ModelError::Truncated);
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn not_enough_disk_refuses_and_unknown_disk_refuses() {
        let (temp, bytes, store) = setup(1 << 20);
        let none = Fixed(good().0, Some(1 << 20));
        assert_eq!(
            store
                .add(&source(&temp, &bytes), &none, |_, _| {})
                .unwrap_err(),
            ModelError::NotEnoughDisk
        );
        let unknown = Fixed(good().0, None);
        assert_eq!(
            store
                .add(&source(&temp, &bytes), &unknown, |_, _| {})
                .unwrap_err(),
            ModelError::NotEnoughDisk
        );
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn unsupported_machines_say_why_and_cannot_add() {
        let (temp, bytes, store) = setup(1 << 20);
        let cases = [
            (
                Machine {
                    desktop_64: false,
                    ..good().0
                },
                Unsupported::Platform,
            ),
            (
                Machine {
                    avx2: false,
                    ..good().0
                },
                Unsupported::Cpu,
            ),
            (
                Machine {
                    ram_total_bytes: Some(4 << 30),
                    ..good().0
                },
                Unsupported::Ram,
            ),
            (
                Machine {
                    ram_total_bytes: None,
                    ..good().0
                },
                Unsupported::Ram,
            ),
        ];
        for (machine, reason) in cases {
            let hw = Fixed(machine, Some(100 << 30));
            assert_eq!(store.status(&hw), ModelStatus::Unsupported { reason });
            assert_eq!(
                store
                    .add(&source(&temp, &bytes), &hw, |_, _| {})
                    .unwrap_err(),
                ModelError::Unsupported(reason)
            );
        }
    }

    #[test]
    fn an_eight_gb_computer_reporting_7_8_gib_is_supported() {
        let (_temp, _bytes, store) = setup(1 << 20);
        let hw = Fixed(
            Machine {
                ram_total_bytes: Some((7.8 * (1u64 << 30) as f64) as u64),
                ..good().0
            },
            Some(100 << 30),
        );
        assert_eq!(store.status(&hw), ModelStatus::NotInstalled);
    }

    #[test]
    fn a_symlink_as_the_picked_file_is_refused() {
        #[cfg(unix)]
        {
            let (temp, bytes, store) = setup(1 << 20);
            let real = source(&temp, &bytes);
            let link = temp.path().join("link.gguf");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert_eq!(
                store.add(&link, &good(), |_, _| {}).unwrap_err(),
                ModelError::Unreadable
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_handle_is_sealed_and_a_later_write_to_the_file_does_not_reach_it() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let mut verified = store.verified_model().unwrap();
        // Another process changes the file after the check.
        let mut changed = bytes.clone();
        changed[0] ^= 1;
        fs::write(store.dir.join("fake.gguf"), &changed).unwrap();
        let mut read = Vec::new();
        verified.file.read_to_end(&mut read).unwrap();
        assert_eq!(read, bytes);
        // And the handle itself accepts no writes or growth.
        assert!(verified.file.write_all(b"x").is_err());
        assert!(verified.file.set_len(1).is_err());
    }

    #[test]
    fn while_a_run_holds_the_model_add_and_remove_are_busy() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let held = store.verified_model().unwrap();
        assert_eq!(store.remove(None).unwrap_err(), ModelError::Busy);
        assert_eq!(
            store
                .add(&source(&temp, &bytes), &good(), |_, _| {})
                .unwrap_err(),
            ModelError::Busy
        );
        drop(held);
        store.remove(None).unwrap();
    }

    #[test]
    fn a_cancelled_add_leaves_nothing_and_the_next_add_works() {
        let (temp, bytes, store) = setup(3 << 20);
        let path = source(&temp, &bytes);
        let store = Arc::new(store);
        let stopper = Arc::clone(&store);
        let error = store
            .add(&path, &good(), |done, _| {
                if done > 0 {
                    stopper.cancel_add();
                }
            })
            .unwrap_err();
        assert_eq!(error, ModelError::Cancelled);
        assert!(folder_names(&store).is_empty());
        store.add(&path, &good(), |_, _| {}).unwrap();
        assert_eq!(folder_names(&store), ["fake.gguf"]);
    }

    struct Free(Option<u64>);
    impl MemoryProbe for Free {
        fn available_bytes(&self) -> Option<u64> {
            self.0
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_heavy_cache_in_the_models_card_raises_the_memory_the_pre_copy_check_asks_for() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let sha = store.catalog()[0].sha256;
        // Free memory that today's rule is content with (twice the file and a GiB).
        let today = crate::model_runtime::needed_bytes(1 << 20);
        store.verified_model_with(&Free(Some(today))).unwrap();
        // The card says a token of context takes 384 KiB (3 GiB at the full context): more is
        // needed, so the same free memory now refuses, before the copy is made.
        let mut heavy = a_card(8_192);
        heavy.kv_bytes_per_token = 384 * 1024;
        heavy.hybrid = false;
        store.remember_card(sha, &heavy);
        assert_eq!(
            store.verified_model_with(&Free(Some(today))).err(),
            Some(ModelError::Memory)
        );
        let asked = crate::model_runtime::needed_for(1 << 20, Some(&heavy));
        assert!(asked > today + (2 << 30));
        store.verified_model_with(&Free(Some(asked))).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn not_enough_or_unknown_free_memory_refuses_before_the_copy() {
        let (temp, bytes, store) = setup(1 << 20);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        for free in [Some(1 << 20), None] {
            assert_eq!(
                store.verified_model_with(&Free(free)).err(),
                Some(ModelError::Memory)
            );
        }
        // Refusing for memory is not damage.
        assert_eq!(
            store.status(&good()),
            ModelStatus::Installed {
                model: ModelInfo {
                    name: "FAKE model".into(),
                    sha256: store.catalog()[0].sha256.into()
                },
                capacity: Some(Capacity::HELPER)
            }
        );
        store.verified_model_with(&Free(Some(4 << 30))).unwrap();
        // The same figure as the runtime's start: one byte less refuses.
        let needed = crate::model_runtime::needed_bytes(1 << 20);
        assert_eq!(
            store.verified_model_with(&Free(Some(needed - 1))).err(),
            Some(ModelError::Memory)
        );
        store.verified_model_with(&Free(Some(needed))).unwrap();
    }

    /// A fake network: serves `bytes` (announcing `announce`), or refuses.
    struct Fake {
        bytes: Vec<u8>,
        announce: Option<u64>,
        refuse: Option<OpenerError>,
        opened: std::cell::Cell<u32>,
        /// Whether the server resumes from the asked offset.
        ranges: bool,
        /// The offsets asked for, in order.
        asked: std::cell::RefCell<Vec<u64>>,
        /// The next body ends after this many bytes, as a lost connection does.
        cut_once: std::cell::Cell<Option<usize>>,
        body_reads: Arc<AtomicUsize>,
    }
    impl Fake {
        fn serving(bytes: &[u8]) -> Self {
            Self {
                bytes: bytes.to_vec(),
                announce: Some(bytes.len() as u64),
                refuse: None,
                opened: std::cell::Cell::new(0),
                ranges: true,
                asked: std::cell::RefCell::new(Vec::new()),
                cut_once: std::cell::Cell::new(None),
                body_reads: Arc::new(AtomicUsize::new(0)),
            }
        }
    }
    struct FakeBody {
        bytes: std::io::Cursor<Vec<u8>>,
        reads: Arc<AtomicUsize>,
    }
    impl Read for FakeBody {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.bytes.read(into)
        }
    }
    impl Opener for Fake {
        fn open<'a>(
            &self,
            _: &Accepted,
            from: u64,
            _: &'a dyn Fn() -> bool,
        ) -> Result<Opened<'a>, OpenerError> {
            self.opened.set(self.opened.get() + 1);
            self.asked.borrow_mut().push(from);
            if let Some(error) = self.refuse {
                return Err(error);
            }
            let start = if self.ranges { from } else { 0 };
            let mut body = self.bytes[start as usize..].to_vec();
            if let Some(cut) = self.cut_once.take() {
                body.truncate(cut);
            }
            Ok(Opened {
                size: self.announce,
                start,
                reader: Box::new(FakeBody {
                    bytes: std::io::Cursor::new(body),
                    reads: Arc::clone(&self.body_reads),
                }),
            })
        }
    }

    #[test]
    fn a_download_reports_its_retained_bytes_while_connecting_and_busy_calls_leave_it_alone() {
        struct Waiting {
            opened: std::sync::mpsc::Sender<()>,
            release: std::sync::mpsc::Receiver<()>,
        }
        impl Opener for Waiting {
            fn open<'a>(
                &self,
                _: &Accepted,
                _: u64,
                cancelled: &'a dyn Fn() -> bool,
            ) -> Result<Opened<'a>, OpenerError> {
                self.opened.send(()).unwrap();
                self.release
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap();
                assert!(cancelled(), "Cancel is available while waiting for headers");
                Err(OpenerError::Network)
            }
        }

        let (_temp, bytes, store) = setup(3 << 20);
        store.prepare_dir().unwrap();
        let retained = 1 << 20;
        fs::write(store.dir.join("fake.gguf.part"), &bytes[..retained]).unwrap();
        let store = Arc::new(store);
        let progress = Arc::new(Mutex::new(Vec::new()));
        let (opened, wait_opened) = std::sync::mpsc::channel();
        let (release, wait_release) = std::sync::mpsc::channel();
        let downloading = {
            let worker = Arc::clone(&store);
            let counts = Arc::clone(&progress);
            std::thread::spawn(move || {
                worker.download(
                    0,
                    &Waiting {
                        opened,
                        release: wait_release,
                    },
                    &good(),
                    |done, total| counts.lock().unwrap().push((done, total)),
                )
            })
        };
        wait_opened
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        // The command's report is already visible before the opener can return a body.
        assert_eq!(*progress.lock().unwrap(), [(retained as u64, 3 << 20)]);
        assert_eq!(
            store
                .download(0, &Fake::serving(&bytes), &good(), |_, _| {
                    panic!("a Busy call must not replace the active report")
                })
                .unwrap_err(),
            ModelError::Busy
        );
        assert_eq!(*progress.lock().unwrap(), [(retained as u64, 3 << 20)]);
        store.cancel_add();
        release.send(()).unwrap();
        assert_eq!(
            downloading.join().unwrap().unwrap_err(),
            ModelError::Cancelled
        );
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn a_download_goes_through_the_same_checks_and_installs() {
        let (_temp, bytes, store) = setup(3 << 20);
        let net = Fake::serving(&bytes);
        let mut last = (0, 0);
        let info = store
            .download(0, &net, &good(), |d, t| last = (d, t))
            .unwrap();
        assert_eq!(last, (3 << 20, 3 << 20));
        assert_eq!(
            store.status(&good()),
            ModelStatus::Installed {
                model: info,
                capacity: Some(Capacity::HELPER)
            }
        );
        assert_eq!(folder_names(&store), ["fake.gguf"]);
        store.verified_model_with(&Free(Some(100 << 30))).unwrap();
    }

    #[test]
    fn a_download_with_the_wrong_content_is_refused_and_leaves_nothing() {
        let (_temp, mut bytes, store) = setup(1 << 20);
        bytes[7] ^= 1;
        let net = Fake::serving(&bytes);
        assert_eq!(
            store.download(0, &net, &good(), |_, _| {}).unwrap_err(),
            ModelError::WrongHash
        );
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn a_download_longer_or_shorter_than_listed_is_refused() {
        let (_temp, bytes, store) = setup(1 << 20);
        // The server announces another length: refused before a byte is read.
        let mut net = Fake::serving(&bytes);
        net.announce = Some(2 << 20);
        let mut progress = Vec::new();
        assert_eq!(
            store
                .download(0, &net, &good(), |done, total| progress.push((done, total)))
                .unwrap_err(),
            ModelError::Network
        );
        assert_eq!(progress, [(0, 1 << 20)]);
        assert_eq!(net.body_reads.load(Ordering::SeqCst), 0);
        // Silent about the length. Too long: refused, cleaned. Cut short: refused,
        // and what arrived is kept to resume.
        let mut net = Fake::serving(&[bytes.as_slice(), b"x"].concat());
        net.announce = None;
        assert_eq!(
            store.download(0, &net, &good(), |_, _| {}).unwrap_err(),
            ModelError::Network
        );
        assert!(folder_names(&store).is_empty());
        let mut net = Fake::serving(&bytes[..bytes.len() - 1]);
        net.announce = None;
        assert_eq!(
            store.download(0, &net, &good(), |_, _| {}).unwrap_err(),
            ModelError::Network
        );
        assert_eq!(folder_names(&store), ["fake.gguf.part"]);
    }

    #[test]
    fn a_gated_or_missing_file_says_unavailable_and_other_failures_say_network() {
        let (_temp, bytes, store) = setup(1 << 20);
        for (refuse, expected) in [
            (OpenerError::Denied, ModelError::Unavailable),
            (OpenerError::Gone, ModelError::Unavailable),
            (OpenerError::Network, ModelError::Network),
            (OpenerError::BadRedirect, ModelError::Network),
        ] {
            let mut net = Fake::serving(&bytes);
            net.refuse = Some(refuse);
            assert_eq!(
                store.download(0, &net, &good(), |_, _| {}).unwrap_err(),
                expected
            );
            assert!(folder_names(&store).is_empty());
        }
    }

    #[test]
    fn a_download_checks_disk_and_the_machine_before_any_connection() {
        let (_temp, bytes, store) = setup(1 << 20);
        let net = Fake::serving(&bytes);
        let full = Fixed(good().0, Some(1 << 20));
        assert_eq!(
            store.download(0, &net, &full, |_, _| {}).unwrap_err(),
            ModelError::NotEnoughDisk
        );
        let weak = Fixed(
            Machine {
                avx2: false,
                ..good().0
            },
            Some(100 << 30),
        );
        assert_eq!(
            store.download(0, &net, &weak, |_, _| {}).unwrap_err(),
            ModelError::Unsupported(Unsupported::Cpu)
        );
        assert_eq!(
            store.download(5, &net, &good(), |_, _| {}).unwrap_err(),
            ModelError::NotOnList
        );
        assert_eq!(net.opened.get(), 0);
    }

    #[test]
    fn a_cancelled_download_leaves_nothing_even_when_it_was_resuming() {
        let (_temp, bytes, store) = setup(3 << 20);
        let net = Fake::serving(&bytes);
        let store = Arc::new(store);
        let cancel_once_started = |store: &Arc<Store>| {
            let stopper = Arc::clone(store);
            store
                .download(0, &net, &good(), |done, _| {
                    if done > 0 {
                        stopper.cancel_add();
                    }
                })
                .unwrap_err()
        };
        assert_eq!(cancel_once_started(&store), ModelError::Cancelled);
        assert!(folder_names(&store).is_empty());
        assert_eq!(store.status(&good()), ModelStatus::NotInstalled);
        // Cut short first, so a part is kept; then Cancel during the resume
        // removes it too.
        assert_eq!(cut_short(&store, &net, 1 << 20), ModelError::Network);
        assert_eq!(folder_names(&store), ["fake.gguf.part"]);
        assert_eq!(cancel_once_started(&store), ModelError::Cancelled);
        assert!(folder_names(&store).is_empty());
    }

    /// The connection ends `after` bytes into the next download.
    fn cut_short(store: &Store, net: &Fake, after: usize) -> ModelError {
        net.cut_once.set(Some(after));
        store.download(0, net, &good(), |_, _| {}).unwrap_err()
    }

    #[test]
    fn a_cut_download_is_resumed_from_where_it_stopped_and_installs() {
        let (_temp, bytes, store) = setup(4 << 20);
        let store = Arc::new(store);
        let net = Fake::serving(&bytes);
        assert_eq!(cut_short(&store, &net, 2 << 20), ModelError::Network);
        // What it had is kept, short of the whole.
        let kept = fs::metadata(store.dir.join("fake.gguf.part"))
            .unwrap()
            .len();
        assert!(kept > 0 && kept < 4 << 20, "{kept}");
        let mut progress = Vec::new();
        store
            .download(0, &net, &good(), |d, t| progress.push((d, t)))
            .unwrap();
        assert_eq!(*net.asked.borrow(), [0, kept]);
        assert_eq!(progress.first(), Some(&(kept, 4 << 20)));
        assert_eq!(progress.last(), Some(&(4 << 20, 4 << 20)));
        assert!(progress
            .iter()
            .all(|&(done, total)| done >= kept && total == 4 << 20));
        assert!(progress.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        assert_eq!(folder_names(&store), ["fake.gguf"]);
        let mut verified = store.verified_model_with(&Free(Some(100 << 30))).unwrap();
        let mut read = Vec::new();
        verified.file.read_to_end(&mut read).unwrap();
        assert_eq!(read, bytes);
    }

    #[test]
    fn a_lost_connection_keeps_the_part_for_the_next_try() {
        let (_temp, bytes, store) = setup(4 << 20);
        let store = Arc::new(store);
        // The server sends only the first 2 MiB, then the connection ends.
        let mut net = Fake::serving(&bytes);
        net.bytes = bytes[..2 << 20].to_vec();
        net.announce = None;
        assert_eq!(
            store.download(0, &net, &good(), |_, _| {}).unwrap_err(),
            ModelError::Network
        );
        assert_eq!(
            fs::metadata(store.dir.join("fake.gguf.part"))
                .unwrap()
                .len(),
            2 << 20
        );
        let net = Fake::serving(&bytes);
        store.download(0, &net, &good(), |_, _| {}).unwrap();
        assert_eq!(*net.asked.borrow(), [2 << 20]);
    }

    #[test]
    fn a_server_that_cannot_resume_sends_it_all_again_and_it_still_installs() {
        let (_temp, bytes, store) = setup(3 << 20);
        let store = Arc::new(store);
        let mut net = Fake::serving(&bytes);
        net.ranges = false;
        assert_eq!(cut_short(&store, &net, 1 << 20), ModelError::Network);
        let mut progress = Vec::new();
        store
            .download(0, &net, &good(), |done, _| progress.push(done))
            .unwrap();
        // Start with the retained position, then show the server's genuine restart.
        assert_eq!(progress[0], 1 << 20);
        assert_eq!(progress[1], 0);
        assert_eq!(progress.last(), Some(&(3 << 20)));
        assert_eq!(folder_names(&store), ["fake.gguf"]);
        store.verified_model_with(&Free(Some(100 << 30))).unwrap();
    }

    #[test]
    fn a_part_with_wrong_bytes_is_refused_at_the_end_and_removed() {
        let (_temp, bytes, store) = setup(3 << 20);
        let store = Arc::new(store);
        let net = Fake::serving(&bytes);
        assert_eq!(cut_short(&store, &net, 1 << 20), ModelError::Network);
        // Someone changed the kept bytes: the re-hash from the start finds it.
        let part = store.dir.join("fake.gguf.part");
        let mut kept = fs::read(&part).unwrap();
        kept[3] ^= 1;
        fs::write(&part, kept).unwrap();
        assert_eq!(
            store.download(0, &net, &good(), |_, _| {}).unwrap_err(),
            ModelError::WrongHash
        );
        assert!(folder_names(&store).is_empty());
    }

    #[test]
    fn a_part_that_cannot_be_the_rest_is_dropped_not_resumed() {
        let (_temp, bytes, store) = setup(2 << 20);
        fs::create_dir_all(&store.dir).unwrap();
        // As long as the whole file, or empty: nothing to resume.
        for len in [2usize << 20, 0] {
            fs::write(store.dir.join("fake.gguf.part"), vec![1u8; len]).unwrap();
            let net = Fake::serving(&bytes);
            store.download(0, &net, &good(), |_, _| {}).unwrap();
            assert_eq!(*net.asked.borrow(), [0]);
            store.remove(None).unwrap();
        }
    }

    #[test]
    fn an_add_from_a_file_never_resumes_and_clears_a_download_part() {
        let (temp, bytes, store) = setup(2 << 20);
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.dir.join("fake.gguf.part"), b"half").unwrap();
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        assert_eq!(folder_names(&store), ["fake.gguf"]);
    }

    #[test]
    fn the_before_replace_hook_runs_under_the_lock_so_no_run_can_start_meanwhile() {
        let (temp, bytes, store) = setup(1 << 20);
        let store = Arc::new(store);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (inner, record) = (Arc::clone(&store), Arc::clone(&seen));
        store.set_before_replace(Box::new(move || {
            // A run starting now finds the lock taken.
            let started = inner.verified_model_with(&Free(Some(100 << 30))).err();
            record.lock().unwrap().push(started);
        }));
        store.remove(None).unwrap();
        assert_eq!(*seen.lock().unwrap(), [Some(ModelError::Busy)]);
        // A download into the empty folder ends nothing (no helper holds a model); one that
        // replaces the model in use runs it, under the lock, at the placing.
        store
            .download(0, &Fake::serving(&bytes), &good(), |_, _| {})
            .unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
        store
            .download(0, &Fake::serving(&bytes), &good(), |_, _| {})
            .unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [Some(ModelError::Busy), Some(ModelError::Busy)]
        );
    }

    #[test]
    fn the_catalog_has_the_default_first_and_gemma_4_as_the_backup_with_its_own_format() {
        use crate::model_helper::ChatFormat;
        assert_eq!(CATALOG[0].chat_format, ChatFormat::Builtin);
        let gemma = CATALOG
            .iter()
            .find(|m| m.file_name.starts_with("gemma-4"))
            .unwrap();
        assert_eq!(gemma.chat_format, ChatFormat::Gemma4);
        assert_eq!(gemma.size_bytes, 2_841_481_184);
        let mut names: Vec<_> = CATALOG.iter().map(|m| m.file_name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), CATALOG.len());
        let mut hashes: Vec<_> = CATALOG.iter().map(|m| m.sha256).collect();
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), CATALOG.len());
    }

    #[test]
    fn preferences_lists_both_models_and_an_unlisted_file_is_still_accepted() {
        // The default, which "Download" fetches without an index, comes first; Gemma 4 is
        // listed too since #276.
        let shown = listed(CATALOG);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].sha256, CATALOG[0].sha256);
        assert!(shown.iter().any(|m| m.file_name.starts_with("gemma-4")));
        // An entry left out of the list is still added from a file whose
        // size and hash match it.
        let temp = tempfile::tempdir().unwrap();
        let (bytes, list) = fake(1 << 20);
        let unlisted: &'static [Accepted] = Box::leak(Box::new([Accepted {
            listed: false,
            ..list[0]
        }]));
        assert!(listed(unlisted).is_empty());
        let store = Store::new(temp.path().join("models"), unlisted);
        store
            .add(&source(&temp, &bytes), &good(), |_, _| {})
            .unwrap();
        assert_eq!(folder_names(&store), ["fake.gguf"]);
    }

    #[test]
    fn this_computers_memory_can_be_read_or_says_unknown() {
        #[cfg(target_os = "linux")]
        {
            assert!(total_memory_bytes().unwrap() > 0);
            assert!(SystemMemory.available_bytes().unwrap() > 0);
        }
        assert_eq!(
            meminfo_kib("MemTotal:  2048 kB\n", "MemTotal:"),
            Some(2048 * 1024)
        );
        assert_eq!(meminfo_kib("Other: 1 kB\n", "MemTotal:"), None);
    }

    #[test]
    fn the_shipped_catalog_is_well_formed() {
        assert!(!CATALOG.is_empty());
        for m in CATALOG {
            assert_eq!(m.sha256.len(), 64);
            assert!(m
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
            assert!(m.file_name.ends_with(".gguf") && !m.file_name.contains('/'));
            assert!(m.size_bytes > 0 && !m.licence.is_empty());
            assert!(m.source_url.starts_with("https://"));
        }
    }

    #[test]
    fn status_serialises_as_the_renderer_reads_it() {
        assert_eq!(
            serde_json::to_value(ModelStatus::NotInstalled).unwrap(),
            serde_json::json!({ "state": "notInstalled" })
        );
        assert_eq!(
            serde_json::to_value(ModelStatus::Unsupported {
                reason: Unsupported::Ram
            })
            .unwrap(),
            serde_json::json!({ "state": "unsupported", "reason": "ram" })
        );
        assert_eq!(
            serde_json::to_value(ModelStatus::Damaged).unwrap(),
            serde_json::json!({ "state": "damaged" })
        );
        // #301: the model in use says how much of a document it reads, or null when unknown.
        let model = ModelInfo {
            name: "FAKE model".into(),
            sha256: "ab".repeat(32),
        };
        assert_eq!(
            serde_json::to_value(ModelStatus::Installed {
                model: model.clone(),
                capacity: Some(Capacity::HELPER),
            })
            .unwrap(),
            serde_json::json!({
                "state": "installed",
                "model": { "name": "FAKE model", "sha256": "ab".repeat(32) },
                "capacity": { "contextTokens": 8192, "documentTokens": 6510 }
            })
        );
        assert_eq!(
            serde_json::to_value(ModelStatus::Installed {
                model,
                capacity: None
            })
            .unwrap()["capacity"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn a_model_reads_the_helpers_context_less_the_prompt_the_answer_and_the_margin() {
        use crate::model_helper::{document_budget, CONTEXT_TOKENS, SUMMARY_TOKENS};
        // #301: 8,192 less the summary prompt's reserve (750), the longest summary (900) and
        // the margin (32), as the helper fits the pages (document_budget).
        assert_eq!(
            Capacity::HELPER,
            Capacity {
                context_tokens: 8_192,
                document_tokens: 6_510,
            }
        );
        assert_eq!(Capacity::HELPER.context_tokens, CONTEXT_TOKENS);
        assert_eq!(
            Capacity::HELPER.document_tokens as usize,
            document_budget(
                crate::local_runner::SUMMARY_PROMPT_TOKENS as usize,
                SUMMARY_TOKENS
            )
        );
        // The reserve covers the prompt the helper writes around the pages, at the summary's
        // own cap, in every language the reader asks in: its words at a cautious 4 bytes a
        // token, plus the chat template's own tokens. Measured on the M2 prompt (17-18 Nov
        // 2026, every graded run): 555 tokens before the document (`prefixLen`, every
        // language) and about 45 after it, about 600 in all for about 2,700 bytes, so 4.5
        // bytes a token; 3 bytes a token (the old bound) put it at 880 to 920, above the
        // reserve, although the real prompt fits it with about 150 to spare.
        const TEMPLATE_TOKENS: usize = 30;
        for (_, language) in crate::model_helper::LANGUAGES {
            let words = crate::model_helper::summary_system_prompt().len()
                + crate::model_helper::summary_prompt(language, crate::model_helper::MAX_SENTENCES)
                    .len();
            assert!(
                words.div_ceil(4) + TEMPLATE_TOKENS
                    < crate::local_runner::SUMMARY_PROMPT_TOKENS as usize,
                "{language}: {words}"
            );
        }
        // Every catalogue model says it, in the rows and the catalogue the renderer reads.
        for model in CATALOG {
            assert_eq!(model.capacity, Capacity::HELPER, "{}", model.name);
            assert_eq!(
                serde_json::to_value(model).unwrap()["capacity"],
                serde_json::json!({ "contextTokens": 8192, "documentTokens": 6510 })
            );
        }
    }

    /// A source that gives its first bytes, then fails; with `raise`, the add is cancelled just
    /// before the failure, as a cancel that closes the source would.
    struct FailingSource<'a> {
        first: Option<Vec<u8>>,
        raise: Option<&'a AtomicBool>,
    }
    impl Read for FailingSource<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            if let Some(first) = self.first.take() {
                into[..first.len()].copy_from_slice(&first);
                return Ok(first.len());
            }
            if let Some(cancel) = self.raise {
                cancel.store(true, Ordering::SeqCst);
            }
            Err(std::io::Error::other("FAKE read failure"))
        }
    }

    #[test]
    fn a_source_that_fails_mid_copy_is_unreadable_unless_the_add_was_cancelled() {
        let (bytes, list) = fake(1 << 16);
        let temp = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let mut failing = FailingSource {
            first: Some(bytes[..4096].to_vec()),
            raise: None,
        };
        assert_eq!(
            copy_checked(
                &mut failing,
                &temp.path().join("failed.part"),
                &list[0],
                &cancel,
                0,
                &mut |_, _| {}
            ),
            Err(ModelError::Unreadable)
        );
        let mut cancelled = FailingSource {
            first: Some(bytes[..4096].to_vec()),
            raise: Some(&cancel),
        };
        assert_eq!(
            copy_checked(
                &mut cancelled,
                &temp.path().join("cancelled.part"),
                &list[0],
                &cancel,
                0,
                &mut |_, _| {}
            ),
            Err(ModelError::Cancelled)
        );
    }

    #[test]
    fn a_kept_part_of_another_length_or_a_cancel_while_it_is_checked_again_stops_a_resume() {
        let (bytes, list) = fake(1 << 16);
        let temp = tempfile::tempdir().unwrap();
        let part = temp.path().join("kept.part");
        // 2000 bytes kept where the resume counts 1000: appending at its end would make a file
        // with the right hash of what was read but 1000 bytes too many.
        fs::write(&part, &bytes[..2000]).unwrap();
        let cancel = AtomicBool::new(false);
        let mut rest = std::io::Cursor::new(bytes[1000..].to_vec());
        assert_eq!(
            copy_checked(&mut rest, &part, &list[0], &cancel, 1000, &mut |_, _| {}),
            Err(ModelError::Storage)
        );
        assert_eq!(fs::read(&part).unwrap(), bytes[..2000]);

        // The kept bytes are hashed again before anything is appended: a cancel stops that.
        fs::write(&part, &bytes[..1000]).unwrap();
        cancel.store(true, Ordering::SeqCst);
        let mut reported = Vec::new();
        assert_eq!(
            copy_checked(
                &mut rest,
                &part,
                &list[0],
                &cancel,
                1000,
                &mut |done, of| reported.push((done, of))
            ),
            Err(ModelError::Cancelled)
        );
        // Only the opening report of the kept bytes: none of them was hashed again.
        assert_eq!(reported, [(1000, 1 << 16)]);
        assert_eq!(fs::read(&part).unwrap(), bytes[..1000]);
        assert_eq!(rest.position(), 0, "the source is not read");
    }

    /// Makes `link` a link to the file `target`. `false` where this user may not make one
    /// (Windows without the privilege for it): the caller then has nothing to check.
    fn file_link(link: &Path, target: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).unwrap();
            true
        }
        #[cfg(windows)]
        {
            match std::os::windows::fs::symlink_file(target, link) {
                Ok(()) => true,
                // ERROR_PRIVILEGE_NOT_HELD
                Err(error) if error.raw_os_error() == Some(1314) => {
                    // A passing test prints nothing, so in CI a skip must not look like a pass.
                    assert!(
                        std::env::var_os("CI").is_none(),
                        "CI must be able to make a link to a file"
                    );
                    eprintln!("NOT CHECKED: this user may not make a link to a file");
                    false
                }
                Err(error) => panic!("{error}"),
            }
        }
    }

    /// A link where a `.part` file is about to be written (#681): refused, and the file it names
    /// keeps its bytes. Opened the ordinary way, that file was emptied and written through the link.
    #[test]
    fn a_link_where_a_part_file_would_be_written_is_refused_and_what_it_names_is_untouched() {
        let temp = tempfile::tempdir().unwrap();
        // The controls: a new file is made, and one already there is written from its start.
        let part = temp.path().join("choice.json.part");
        create_plain(&part)
            .unwrap()
            .write_all(b"FAKE first")
            .unwrap();
        create_plain(&part).unwrap().write_all(b"FAKE").unwrap();
        assert_eq!(fs::read(&part).unwrap(), b"FAKE");

        let outside = temp.path().join("FAKE-outside.txt");
        fs::write(&outside, b"FAKE bytes of another file").unwrap();
        remove_model_file(&part).unwrap();
        if !file_link(&part, &outside) {
            return;
        }
        assert!(create_plain(&part).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"FAKE bytes of another file");
        assert!(fs::symlink_metadata(&part)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    /// The same for a download taken up again: the `.part` is opened as itself, so a link put
    /// there since it was looked at is not appended through.
    #[test]
    fn a_link_where_a_cut_short_download_was_is_not_appended_through() {
        let temp = tempfile::tempdir().unwrap();
        let (bytes, list) = fake(64);
        let model = &list[0];
        let cancel = AtomicBool::new(false);
        // The control: a real `.part` holding the first 16 bytes is finished from the rest.
        let part = temp.path().join("fake.gguf.part");
        fs::write(&part, &bytes[..16]).unwrap();
        let mut rest = &bytes[16..];
        assert!(copy_checked(&mut rest, &part, model, &cancel, 16, &mut |_, _| {}).is_ok());
        assert_eq!(fs::read(&part).unwrap(), bytes);

        let outside = temp.path().join("FAKE-outside.bin");
        fs::write(&outside, &bytes[..16]).unwrap();
        remove_model_file(&part).unwrap();
        if !file_link(&part, &outside) {
            return;
        }
        let mut rest = &bytes[16..];
        assert!(matches!(
            copy_checked(&mut rest, &part, model, &cancel, 16, &mut |_, _| {}),
            Err(ModelError::Storage)
        ));
        assert_eq!(fs::read(&outside).unwrap(), &bytes[..16]);
    }
}
