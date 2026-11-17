//! A summary's instruction prefix as the helper hands it to the app to keep, and takes it back
//! at a later start (THREAT_MODEL AI-04, AI-06, AI-07): the state llama.cpp holds after reading
//! the prefix and nothing else, with the facts it is only valid for.
//!
//! The helper makes it in its load stage, before it has read any request, so it never holds a
//! document's words (see `engine::Engine::warm_summary_prefix`). The app seals it under a key
//! derived from the vault and checks its own half of the key (the file's name) before it hands
//! the bytes back; the helper then checks every field below against its own values before
//! llama.cpp reads a byte of the state, and anything it does not recognise is dropped for a
//! normal read of the prefix. A state that is not proven to belong to exactly this build, maths
//! library, context, thread count, CPU code, model and prefix is never used.
//!
//! The bytes are this module's own fixed layout, all integers little-endian:
//! `MAGIC | key (KEY_BYTES) | u32 token count | i32 tokens | u64 state length | state`,
//! with nothing after the state. Every length is bounded before anything is allocated.

use sha2::{Digest, Sha256};

/// The layout's first bytes and version.
pub(crate) const MAGIC: &[u8; 8] = b"MCPFX\x00\x00\x01";
/// The key's fixed size: six 32-byte hashes and two thread counts.
const KEY_BYTES: usize = 6 * 32 + 2 * 4;
/// The most tokens a saved prefix may have (a whole context; the real one is ~560).
pub(crate) const MAX_TOKENS: usize = super::CONTEXT_TOKENS as usize;
/// The largest state kept (the engine keeps nothing larger either).
pub(crate) const MAX_STATE_BYTES: usize = 128 * 1024 * 1024;
/// The largest message the helper writes or reads.
pub(crate) const MAX_MESSAGE_BYTES: usize =
    MAGIC.len() + KEY_BYTES + 4 + 4 * MAX_TOKENS + 8 + MAX_STATE_BYTES;

/// What a saved prefix is valid for (design v2 §3 B, as amended by addendum v3): checked by the
/// helper, field by field, against its own values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    /// The build's inputs (commit, profile, target, toolchain, `GGML_*`/`LLAMA_*` options,
    /// `Cargo.lock`): a skew check between app and helper. The app's own key is the SHA-256 of
    /// the running executable (addendum N3), which names the file and never reaches here.
    pub(crate) build: [u8; 32],
    /// The C maths library's answers on a fixed table (see [`libm_id`]).
    pub(crate) libm: [u8; 32],
    /// The context's shape and settings (see [`context_id`]).
    pub(crate) context: [u8; 32],
    /// The threads the prefix was read on: answers' and the prompt's.
    pub(crate) threads: u32,
    pub(crate) batch_threads: u32,
    /// The CPU code that did the sums: "static" for today's builds (the build hash covers it).
    pub(crate) cpu_backend: [u8; 32],
    /// The model file's SHA-256, as the helper was told it.
    pub(crate) model: [u8; 32],
    /// The prefix's token ids (see [`tokens_id`]).
    pub(crate) tokens: [u8; 32],
}

/// Why a saved prefix was not used: short, fixed words, never content. The app records the
/// first one it is told (in `ready`), and the eval sees it in the answer's stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reject {
    Format,
    Build,
    Libm,
    Context,
    Threads,
    CpuBackend,
    Model,
    PrefixTokens,
    Length,
    SetFailed,
}

impl Reject {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Format => "format",
            Self::Build => "fingerprint",
            Self::Libm => "libm",
            Self::Context => "ctx",
            Self::Threads => "threads",
            Self::CpuBackend => "cpu_backend",
            Self::Model => "model",
            Self::PrefixTokens => "prefix_tokens",
            Self::Length => "len",
            Self::SetFailed => "set_failed",
        }
    }
}

/// A saved prefix: its key, its token ids and llama.cpp's state after reading them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Saved {
    pub(crate) key: Key,
    pub(crate) tokens: Vec<i32>,
    pub(crate) state: Vec<u8>,
}

impl Key {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.build);
        out.extend_from_slice(&self.libm);
        out.extend_from_slice(&self.context);
        out.extend_from_slice(&self.threads.to_le_bytes());
        out.extend_from_slice(&self.batch_threads.to_le_bytes());
        out.extend_from_slice(&self.cpu_backend);
        out.extend_from_slice(&self.model);
        out.extend_from_slice(&self.tokens);
    }

    fn read(bytes: &[u8; KEY_BYTES]) -> Self {
        let hash = |at: usize| -> [u8; 32] { bytes[at..at + 32].try_into().expect("32 bytes") };
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
        Self {
            build: hash(0),
            libm: hash(32),
            context: hash(64),
            threads: word(96),
            batch_threads: word(100),
            cpu_backend: hash(104),
            model: hash(136),
            tokens: hash(168),
        }
    }

    /// The first field of `self` (a saved key) that differs from `own`, the helper's.
    pub(crate) fn mismatch(&self, own: &Self) -> Option<Reject> {
        if self.build != own.build {
            Some(Reject::Build)
        } else if self.libm != own.libm {
            Some(Reject::Libm)
        } else if self.context != own.context {
            Some(Reject::Context)
        } else if self.threads != own.threads || self.batch_threads != own.batch_threads {
            Some(Reject::Threads)
        } else if self.cpu_backend != own.cpu_backend {
            Some(Reject::CpuBackend)
        } else if self.model != own.model {
            Some(Reject::Model)
        } else if self.tokens != own.tokens {
            Some(Reject::PrefixTokens)
        } else {
            None
        }
    }
}

impl Saved {
    /// The bytes, as the app keeps them (sealed) and hands them back.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            MAGIC.len() + KEY_BYTES + 4 + 4 * self.tokens.len() + 8 + self.state.len(),
        );
        out.extend_from_slice(MAGIC);
        self.key.write(&mut out);
        out.extend_from_slice(&(self.tokens.len() as u32).to_le_bytes());
        for token in &self.tokens {
            out.extend_from_slice(&token.to_le_bytes());
        }
        out.extend_from_slice(&(self.state.len() as u64).to_le_bytes());
        out.extend_from_slice(&self.state);
        out
    }

    /// Reads `bytes`, strictly: the magic, every bound, the token hash in the key against the
    /// tokens themselves, and nothing left over. `None` is [`Reject::Format`].
    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_MESSAGE_BYTES {
            return None;
        }
        let rest = bytes.strip_prefix(MAGIC.as_slice())?;
        let (key, rest) = rest.split_first_chunk::<KEY_BYTES>()?;
        let key = Key::read(key);
        let (count, mut rest) = rest.split_first_chunk::<4>()?;
        let count = u32::from_le_bytes(*count) as usize;
        if count == 0 || count > MAX_TOKENS {
            return None;
        }
        let mut tokens = Vec::with_capacity(count);
        for _ in 0..count {
            let (token, after) = rest.split_first_chunk::<4>()?;
            tokens.push(i32::from_le_bytes(*token));
            rest = after;
        }
        let (length, rest) = rest.split_first_chunk::<8>()?;
        let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
        if length == 0 || length > MAX_STATE_BYTES || rest.len() != length {
            return None;
        }
        if tokens_id(&tokens) != key.tokens {
            return None;
        }
        Some(Self {
            key,
            tokens,
            state: rest.to_vec(),
        })
    }
}

/// The SHA-256 of the token ids, in order, as little-endian i32s after their count.
pub(crate) fn tokens_id(tokens: &[i32]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"mycarlos/prefix-tokens/v1");
    hash.update((tokens.len() as u64).to_le_bytes());
    for token in tokens {
        hash.update(token.to_le_bytes());
    }
    hash.finalize().into()
}

/// The context's identity: the settings the engine asks for (window, batch, micro-batch) and
/// the model's shape, which llama.cpp's state layout follows. llama-cpp-2 0.1.160 does not show
/// the settings llama.cpp resolves itself (flash attention, cache types on "auto"); those follow
/// from the executable and the processor, which the app's file key (the executable's hash) and
/// [`libm_id`] cover, and llama.cpp's own reader refuses a state of another shape.
pub(crate) fn context_id(n_ctx: u32, n_batch: u32, n_ubatch: u32, shape: &[u64]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"mycarlos/prefix-context/v1");
    for value in [u64::from(n_ctx), u64::from(n_batch), u64::from(n_ubatch)] {
        hash.update(value.to_le_bytes());
    }
    hash.update((shape.len() as u64).to_le_bytes());
    for value in shape {
        hash.update(value.to_le_bytes());
    }
    hash.finalize().into()
}

/// The SHA-256 of a CPU backend name or library: "static" for builds with ggml linked in.
pub(crate) fn cpu_backend_id(what: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"mycarlos/prefix-cpu-backend/v1");
    hash.update(what);
    hash.finalize().into()
}

/// The C maths library's answers, bit for bit, on a fixed table (addendum C6): ggml computes
/// RoPE angles, softmax, SiLU/GELU and norms through it, so another `libm` (another system,
/// another C runtime) can give a state that differs in its last bits. The table holds the
/// prefix's own rotary angles (positions `0..prefix_len` over the model's `rope_dims` with
/// `freq_base`, as `ggml_rope_cache_init` computes them with `powf`, `cosf` and `sinf`) and broad
/// samples for `expf`, `tanhf`, `logf`, `log1pf` and `erff`.
pub(crate) fn libm_id(prefix_len: usize, rope_dims: u32, freq_base: f32) -> [u8; 32] {
    extern "C" {
        fn cosf(x: f32) -> f32;
        fn sinf(x: f32) -> f32;
        fn expf(x: f32) -> f32;
        fn logf(x: f32) -> f32;
        fn powf(x: f32, y: f32) -> f32;
        fn tanhf(x: f32) -> f32;
        fn log1pf(x: f32) -> f32;
        fn erff(x: f32) -> f32;
    }
    let mut hash = Sha256::new();
    hash.update(b"mycarlos/prefix-libm/v1");
    let mut put = |value: f32| hash.update(value.to_bits().to_le_bytes());
    let dims = rope_dims.clamp(2, 1024) as usize;
    // SAFETY: the C library's pure maths functions, called on plain finite floats.
    unsafe {
        let theta_scale = powf(freq_base, -2.0 / dims as f32);
        put(theta_scale);
        for position in 0..prefix_len.min(MAX_TOKENS) {
            let mut theta = position as f32;
            for _ in 0..dims / 2 {
                put(cosf(theta));
                put(sinf(theta));
                theta *= theta_scale;
            }
        }
        for step in -400i32..=400 {
            let x = step as f32 / 16.0;
            put(expf(x));
            put(tanhf(x));
            put(erff(x));
            put(log1pf(x.abs()));
            put(logf(x.abs() + 1.0e-3));
            put(powf(x.abs() + 0.5, 0.75));
        }
    }
    hash.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(tokens: &[i32]) -> Key {
        Key {
            build: [1; 32],
            libm: [2; 32],
            context: [3; 32],
            threads: 3,
            batch_threads: 3,
            cpu_backend: cpu_backend_id(b"static"),
            model: [5; 32],
            tokens: tokens_id(tokens),
        }
    }

    fn saved() -> Saved {
        let tokens = vec![151644, 8948, 198, 2610];
        Saved {
            key: key(&tokens),
            tokens,
            state: vec![7; 4096],
        }
    }

    #[test]
    fn a_saved_prefix_reads_back_as_it_was_written() {
        let saved = saved();
        assert_eq!(Saved::from_bytes(&saved.to_bytes()), Some(saved));
    }

    #[test]
    fn a_truncated_padded_or_altered_message_is_refused_before_use() {
        let bytes = saved().to_bytes();
        // Every shorter message, and one byte more.
        for len in 0..bytes.len() {
            assert!(Saved::from_bytes(&bytes[..len]).is_none(), "{len}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(Saved::from_bytes(&longer).is_none());
        // Another magic or version.
        let mut other = bytes.clone();
        other[7] ^= 1;
        assert!(Saved::from_bytes(&other).is_none());
        // A token changed: its hash in the key no longer matches.
        let token_at = MAGIC.len() + KEY_BYTES + 4;
        let mut changed = bytes.clone();
        changed[token_at] ^= 1;
        assert!(Saved::from_bytes(&changed).is_none());
    }

    #[test]
    fn counts_and_lengths_out_of_bounds_are_refused_without_allocating() {
        let saved = saved();
        let count_at = MAGIC.len() + KEY_BYTES;
        for count in [0u32, MAX_TOKENS as u32 + 1, u32::MAX] {
            let mut bytes = saved.to_bytes();
            bytes[count_at..count_at + 4].copy_from_slice(&count.to_le_bytes());
            assert!(Saved::from_bytes(&bytes).is_none(), "{count}");
        }
        let length_at = count_at + 4 + 4 * saved.tokens.len();
        for length in [0u64, MAX_STATE_BYTES as u64 + 1, u64::MAX, 4095, 4097] {
            let mut bytes = saved.to_bytes();
            bytes[length_at..length_at + 8].copy_from_slice(&length.to_le_bytes());
            assert!(Saved::from_bytes(&bytes).is_none(), "{length}");
        }
    }

    #[test]
    fn each_key_field_that_differs_is_named() {
        let tokens = [1, 2, 3];
        let own = key(&tokens);
        assert_eq!(own.mismatch(&own), None);
        let cases: [(fn(&mut Key), Reject); 8] = [
            (|k| k.build[0] ^= 1, Reject::Build),
            (|k| k.libm[0] ^= 1, Reject::Libm),
            (|k| k.context[0] ^= 1, Reject::Context),
            (|k| k.threads += 1, Reject::Threads),
            (|k| k.batch_threads += 1, Reject::Threads),
            (|k| k.cpu_backend[0] ^= 1, Reject::CpuBackend),
            (|k| k.model[0] ^= 1, Reject::Model),
            (|k| k.tokens[0] ^= 1, Reject::PrefixTokens),
        ];
        for (change, reject) in cases {
            let mut saved = own.clone();
            change(&mut saved);
            assert_eq!(saved.mismatch(&own), Some(reject));
        }
    }

    #[test]
    fn the_maths_and_context_identities_are_stable_and_tell_inputs_apart() {
        assert_eq!(libm_id(40, 128, 1.0e7), libm_id(40, 128, 1.0e7));
        assert_ne!(libm_id(40, 128, 1.0e7), libm_id(41, 128, 1.0e7));
        assert_ne!(libm_id(40, 128, 1.0e7), libm_id(40, 128, 1.0e4));
        let shape = [36u64, 16, 8, 2560];
        assert_eq!(
            context_id(8192, 512, 512, &shape),
            context_id(8192, 512, 512, &shape)
        );
        assert_ne!(
            context_id(8192, 512, 512, &shape),
            context_id(4096, 512, 512, &shape)
        );
        assert_ne!(
            context_id(8192, 512, 512, &shape),
            context_id(8192, 512, 512, &shape[..3])
        );
        assert_ne!(cpu_backend_id(b"static"), cpu_backend_id(b"alderlake"));
        assert_ne!(tokens_id(&[1, 2]), tokens_id(&[2, 1]));
    }
}
