//! The app's side of the saved summary prefix (design v2 §5 and §7, addendum v3 B, C7, S-A; step
//! 5): which start gets a saved prefix ("in"), which hands its warm one back ("out"), and what
//! happens to the files afterwards. `model_runtime` asks it; the vault seals and opens
//! (`vault::prefix_cache`); the folder is `prefix_cache_files`.
//!
//! - A saved prefix is used only if the vault opens it for exactly this start's fields (model,
//!   chat format, language, sentence cap, the running executable's hash, threads, context).
//!   Anything that does not open is deleted.
//! - At most one save per key and two per model per run of the app; a saved file that a later
//!   start rejects disables the cache for its key for the rest of the run (`cacheDisabled`).
//! - A start that was given a file and failed before `ready` deletes it, and the caller starts
//!   once more without a cache (N2). A failure after `ready` is an ordinary answer failure.
//! - A save is sealed and written on its own thread, only after both the helper's message and
//!   `ready` (S-A), holding the model store's lock with `try_lock`: a busy store (a model being
//!   added or removed) abandons the save, so no orphan file is left. Lock order: model store,
//!   then the vault's session (inside the seal call), never the other way.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use crate::local_runner::{PrefixOutcome, PrefixPlan};
use crate::model_helper::{PrefixSource, BATCH_TOKENS, CONTEXT_TOKENS};
use crate::prefix_cache_files::CacheDir;
use crate::vault::prefix_cache::PrefixCacheFields;
use crate::vault::VaultStore;

/// The memory a cache start needs on top of the model (C14): the app's copy, the memfd or pipe,
/// the helper's copy and its re-capture of a ~71 MB state.
pub(crate) const EXTRA_BYTES: u64 = 4 * 96 * 1024 * 1024;
/// Free disk kept on top of a file written.
const DISK_MARGIN: u64 = 512 * 1024 * 1024;

/// What `model_runtime` needs from the host (a fake in its tests).
pub(crate) trait PrefixHost: Send + Sync {
    /// The plan for a summary start of the model `sha256` (`chat_format`) in `lang`, reading
    /// prompts on `threads`; `None` when no cache can be used now (locked vault, no folder).
    fn plan(&self, start: &PrefixStart) -> Option<PrefixPlan>;
    /// After that start: keeps a handed-back prefix, deletes a rejected or crashing one.
    /// `true` when the caller should start once more without a cache.
    fn after(&self, start: &PrefixStart, outcome: Option<PrefixOutcome>) -> bool;
}

/// One summary start's facts, as the host keys them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrefixStart {
    pub(crate) sha256: String,
    pub(crate) chat_format: &'static str,
    pub(crate) lang: String,
    pub(crate) max_sentences: u32,
    pub(crate) threads: u32,
    pub(crate) warm_limit: std::time::Duration,
}

/// The app's host: the vault, the models folder and this run's budgets.
pub(crate) struct AppPrefixHost {
    vault: Arc<VaultStore>,
    models: Arc<crate::local_model::Store>,
    models_dir: PathBuf,
    executable: OnceLock<Option<[u8; 32]>>,
    budget: Arc<Mutex<Budget>>,
}

/// This run's saves and refusals (C7, S8): in memory only.
#[derive(Default)]
struct Budget {
    saved_keys: HashSet<String>,
    saves_per_model: HashMap<String, usize>,
    disabled: HashSet<String>,
    /// The file name the last plan gave a start, and whether it was saved this run.
    given: Option<(String, bool)>,
}

/// Saves per model per run.
const SAVES_PER_MODEL: usize = 2;

impl AppPrefixHost {
    pub(crate) fn new(
        vault: Arc<VaultStore>,
        models: Arc<crate::local_model::Store>,
        models_dir: PathBuf,
    ) -> Self {
        Self {
            vault,
            models,
            models_dir,
            executable: OnceLock::new(),
            budget: Arc::default(),
        }
    }

    /// The SHA-256 of the running executable, once per run (addendum N3): on Linux the very file
    /// the helper is started from (`/proc/self/exe`), whatever has replaced it on disk since.
    fn executable(&self) -> Option<[u8; 32]> {
        *self.executable.get_or_init(|| {
            use sha2::Digest;
            use std::io::Read;
            let path = if cfg!(target_os = "linux") {
                PathBuf::from("/proc/self/exe")
            } else {
                std::env::current_exe().ok()?
            };
            let mut file = std::fs::File::open(path).ok()?;
            let mut hash = sha2::Sha256::new();
            let mut buffer = vec![0u8; 1024 * 1024];
            loop {
                let read = file.read(&mut buffer).ok()?;
                if read == 0 {
                    break;
                }
                hash.update(&buffer[..read]);
            }
            Some(hash.finalize().into())
        })
    }

    fn fields(&self, start: &PrefixStart) -> Option<PrefixCacheFields> {
        Some(PrefixCacheFields {
            model_sha256: start.sha256.to_ascii_lowercase(),
            chat_format: start.chat_format.to_owned(),
            tool: "summary".to_owned(),
            lang: start.lang.clone(),
            max_sentences: start.max_sentences,
            executable_sha256: self.executable()?,
            threads: start.threads,
            context: [CONTEXT_TOKENS, BATCH_TOKENS, BATCH_TOKENS],
        })
    }
}

impl PrefixHost for AppPrefixHost {
    fn plan(&self, start: &PrefixStart) -> Option<PrefixPlan> {
        let fields = self.fields(start)?;
        let name = self.vault.prefix_cache_name(&fields).ok()?;
        let model16 = fields.model_prefix()?.to_owned();
        let dir = CacheDir::open(&self.models_dir).ok()?;
        // Tidied only while the vault is open (its storage lock held by this instance).
        let _ = dir.clean();
        let mut budget = self.budget.lock().unwrap_or_else(|e| e.into_inner());
        let mut plan = PrefixPlan {
            lang: start.lang.clone(),
            max_sentences: start.max_sentences,
            saved: None,
            save: false,
            warm_limit: start.warm_limit,
        };
        if budget.disabled.contains(&name) {
            budget.given = None;
            return Some(plan);
        }
        let saved_this_run = budget.saved_keys.contains(&name);
        match dir.read(&name) {
            Ok(Some(file)) => match self.vault.prefix_cache_open(&fields, &file) {
                Ok(message) => {
                    let _ = dir.touch(&name);
                    plan.saved = Some(Arc::new(message.to_vec()));
                    budget.given = Some((name, saved_this_run));
                    return Some(plan);
                }
                Err(_) => {
                    let _ = dir.remove(&name);
                }
            },
            Ok(None) => {}
            Err(_) => {
                let _ = dir.remove(&name);
            }
        }
        budget.given = None;
        plan.save = !saved_this_run
            && budget.saves_per_model.get(&model16).copied().unwrap_or(0) < SAVES_PER_MODEL;
        Some(plan)
    }

    fn after(&self, start: &PrefixStart, outcome: Option<PrefixOutcome>) -> bool {
        let Some(fields) = self.fields(start) else {
            return false;
        };
        let given = self
            .budget
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .given
            .take();
        let forget = |name: &str| {
            if let Ok(dir) = CacheDir::open(&self.models_dir) {
                let _ = dir.remove(name);
            }
        };
        match outcome {
            Some(PrefixOutcome::FailedBeforeReady { had_saved: true }) => {
                if let Some((name, _)) = given {
                    forget(&name);
                    self.budget
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .disabled
                        .insert(name);
                }
                true
            }
            Some(PrefixOutcome::Ready {
                source,
                reject,
                saved,
            }) => {
                if let (Some((name, saved_this_run)), Some(_)) = (&given, &reject) {
                    // Given a file and refused it: useless from now on. One saved this run
                    // and refused means the keys disagree: no more saves for it (cacheDisabled).
                    forget(name);
                    if *saved_this_run {
                        self.budget
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .disabled
                            .insert(name.clone());
                    }
                }
                if let (PrefixSource::Warm, Some(message)) = (source, saved) {
                    self.save_in_background(fields, message);
                }
                false
            }
            _ => false,
        }
    }
}

impl AppPrefixHost {
    /// Seals and writes `message` on its own thread (S-A), holding the model store's lock with
    /// `try_lock`; a busy store, a locked vault or too little disk abandons the save.
    fn save_in_background(&self, fields: PrefixCacheFields, message: Vec<u8>) {
        let (vault, models, dir, budget) = (
            Arc::clone(&self.vault),
            Arc::clone(&self.models),
            self.models_dir.clone(),
            Arc::clone(&self.budget),
        );
        let _ = std::thread::Builder::new()
            .name("ai-prefix-save".into())
            .spawn(move || {
                let _ = models.with_store_lock(|| -> Option<()> {
                    let name = vault.prefix_cache_name(&fields).ok()?;
                    let model16 = fields.model_prefix()?.to_owned();
                    {
                        let mut budget = budget.lock().unwrap_or_else(|e| e.into_inner());
                        if budget.disabled.contains(&name)
                            || budget.saved_keys.contains(&name)
                            || budget.saves_per_model.get(&model16).copied().unwrap_or(0)
                                >= SAVES_PER_MODEL
                        {
                            return None;
                        }
                        budget.saved_keys.insert(name.clone());
                        *budget.saves_per_model.entry(model16.clone()).or_default() += 1;
                    }
                    let sealed = vault.prefix_cache_seal(&fields, &message).ok()?;
                    let cache = CacheDir::open(&dir).ok()?;
                    let _ = cache.make_room(&model16);
                    let free = crate::local_model::free_disk_bytes(cache.path());
                    cache.write(&name, &sealed, free, DISK_MARGIN).ok()
                });
            });
    }
}
