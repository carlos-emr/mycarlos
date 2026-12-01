//! The real myCarlos executable, started as the AI helper's model process through the app's own
//! launcher and sandbox, running llama.cpp on a tiny model this test writes: no download, no
//! weights from anywhere. It proves the engine loads a GGUF file the way the app hands it over
//! (Linux: a sealed memfd; Windows: by path, writers denied, in the AppContainer), reads the
//! prompt, and samples a summary under the grammar.
//!
//! The model is built so that its answers do not depend on the processor: its final norm is
//! zero, so every token scores the same and greedy sampling takes the first allowed one in
//! vocabulary order. The vocabulary starts with `"` then `a`: each summary sentence is
//! `{"text":"a","quote":"a"}`, as many as the grammar allows.
#![cfg(any(target_os = "linux", windows))]

use mycarlos_tauri_poc_lib::model_engine_testing::ModelRunner;

#[path = "model_engine_support/evidence.rs"]
mod evaluation_evidence;

/// A GGUF version 3 file, written by hand: its key/value pairs, then its F32 tensors.
struct Gguf {
    kv: Vec<u8>,
    kv_count: u64,
    tensors: Vec<(String, Vec<u64>, Vec<f32>)>,
}

const ALIGN: usize = 32;

fn string(out: &mut Vec<u8>, text: &str) {
    out.extend((text.len() as u64).to_le_bytes());
    out.extend(text.as_bytes());
}

impl Gguf {
    fn new() -> Self {
        Self {
            kv: Vec::new(),
            kv_count: 0,
            tensors: Vec::new(),
        }
    }

    fn key(&mut self, key: &str, kind: u32) {
        string(&mut self.kv, key);
        self.kv.extend(kind.to_le_bytes());
        self.kv_count += 1;
    }

    fn u32(&mut self, key: &str, value: u32) {
        self.key(key, 4);
        self.kv.extend(value.to_le_bytes());
    }

    fn f32(&mut self, key: &str, value: f32) {
        self.key(key, 6);
        self.kv.extend(value.to_le_bytes());
    }

    fn text(&mut self, key: &str, value: &str) {
        self.key(key, 8);
        string(&mut self.kv, value);
    }

    fn strings(&mut self, key: &str, values: &[String]) {
        self.key(key, 9);
        self.kv.extend(8u32.to_le_bytes());
        self.kv.extend((values.len() as u64).to_le_bytes());
        for value in values {
            string(&mut self.kv, value);
        }
    }

    fn floats(&mut self, key: &str, values: &[f32]) {
        self.key(key, 9);
        self.kv.extend(6u32.to_le_bytes());
        self.kv.extend((values.len() as u64).to_le_bytes());
        for value in values {
            self.kv.extend(value.to_le_bytes());
        }
    }

    fn ints(&mut self, key: &str, values: &[i32]) {
        self.key(key, 9);
        self.kv.extend(5u32.to_le_bytes());
        self.kv.extend((values.len() as u64).to_le_bytes());
        for value in values {
            self.kv.extend(value.to_le_bytes());
        }
    }

    /// A tensor of `dims` (ggml order, fastest first), filled by `fill`.
    fn tensor(&mut self, name: &str, dims: &[u64], fill: impl FnMut() -> f32) {
        let count = dims.iter().product::<u64>() as usize;
        let data = std::iter::repeat_with(fill).take(count).collect();
        self.tensors.push((name.to_owned(), dims.to_vec(), data));
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = b"GGUF".to_vec();
        out.extend(3u32.to_le_bytes());
        out.extend((self.tensors.len() as u64).to_le_bytes());
        out.extend(self.kv_count.to_le_bytes());
        out.extend(&self.kv);
        let mut offset = 0usize;
        for (name, dims, data) in &self.tensors {
            string(&mut out, name);
            out.extend((dims.len() as u32).to_le_bytes());
            for dim in dims {
                out.extend(dim.to_le_bytes());
            }
            out.extend(0u32.to_le_bytes()); // F32
            out.extend((offset as u64).to_le_bytes());
            offset += (data.len() * 4).div_ceil(ALIGN) * ALIGN;
        }
        out.resize(out.len().div_ceil(ALIGN) * ALIGN, 0);
        for (_, _, data) in &self.tensors {
            let start = out.len();
            for value in data {
                out.extend(value.to_le_bytes());
            }
            out.resize(start + (out.len() - start).div_ceil(ALIGN) * ALIGN, 0);
        }
        out
    }
}

/// A one-layer llama-architecture model, 64 wide, with a byte vocabulary: `"`, `a`, every
/// other byte, then unknown, start and end. Weights are small pseudo-random numbers made here.
fn tiny_model() -> Vec<u8> {
    tiny_model_claiming(8_192)
}

/// The tiny model, its header claiming it was trained for `context` tokens.
fn tiny_model_claiming(context: u32) -> Vec<u8> {
    const EMBED: u64 = 64;
    const FEED: u64 = 128;
    const HEADS: u32 = 4;
    let mut bytes: Vec<u8> = vec![b'"', b'a'];
    bytes.extend((0u8..=255).filter(|byte| !matches!(byte, b'"' | b'a')));
    let mut tokens: Vec<String> = bytes.iter().map(|byte| format!("<0x{byte:02X}>")).collect();
    let mut kinds = vec![6i32; tokens.len()];
    for (special, kind) in [("<unk>", 2), ("<s>", 3), ("</s>", 3)] {
        tokens.push(special.to_owned());
        kinds.push(kind);
    }
    let vocab = tokens.len() as u64;
    let mut gguf = Gguf::new();
    gguf.text("general.architecture", "llama");
    gguf.text("general.name", "FAKE tiny model");
    gguf.u32("llama.context_length", context);
    gguf.u32("llama.embedding_length", EMBED as u32);
    gguf.u32("llama.block_count", 1);
    gguf.u32("llama.feed_forward_length", FEED as u32);
    gguf.u32("llama.attention.head_count", HEADS);
    gguf.u32("llama.attention.head_count_kv", HEADS);
    gguf.u32("llama.rope.dimension_count", EMBED as u32 / HEADS);
    gguf.f32("llama.attention.layer_norm_rms_epsilon", 1e-5);
    gguf.text("tokenizer.ggml.model", "llama");
    gguf.strings("tokenizer.ggml.tokens", &tokens);
    gguf.floats("tokenizer.ggml.scores", &vec![0.0; tokens.len()]);
    gguf.ints("tokenizer.ggml.token_type", &kinds);
    gguf.u32("tokenizer.ggml.unknown_token_id", vocab as u32 - 3);
    gguf.u32("tokenizer.ggml.bos_token_id", vocab as u32 - 2);
    gguf.u32("tokenizer.ggml.eos_token_id", vocab as u32 - 1);
    gguf.text(
        "tokenizer.chat_template",
        "{% for message in messages %}{{'<|im_start|>' + message['role'] + '\\n' + \
         message['content'] + '<|im_end|>' + '\\n'}}{% endfor %}{% if add_generation_prompt %}\
         {{ '<|im_start|>assistant\\n' }}{% endif %}",
    );
    // A fixed-seed xorshift: small weights, the same on every run.
    let mut state: u32 = 0x1234_5678;
    let mut weight = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state as f32 / u32::MAX as f32 - 0.5) * 0.1
    };
    gguf.tensor("token_embd.weight", &[EMBED, vocab], &mut weight);
    // Zero: every token scores the same (see the file's comment).
    gguf.tensor("output_norm.weight", &[EMBED], || 0.0);
    gguf.tensor("output.weight", &[EMBED, vocab], &mut weight);
    gguf.tensor("blk.0.attn_norm.weight", &[EMBED], || 1.0);
    for name in ["attn_q", "attn_k", "attn_v", "attn_output"] {
        gguf.tensor(
            &format!("blk.0.{name}.weight"),
            &[EMBED, EMBED],
            &mut weight,
        );
    }
    gguf.tensor("blk.0.ffn_norm.weight", &[EMBED], || 1.0);
    gguf.tensor("blk.0.ffn_gate.weight", &[EMBED, FEED], &mut weight);
    gguf.tensor("blk.0.ffn_up.weight", &[EMBED, FEED], &mut weight);
    gguf.tensor("blk.0.ffn_down.weight", &[FEED, EMBED], &mut weight);
    gguf.bytes()
}

/// The executable, which AppContainers may read and run on Windows, as the installer allows.
fn executable() -> &'static std::path::Path {
    let executable = std::path::Path::new(env!("CARGO_BIN_EXE_mycarlos-tauri-poc"));
    #[cfg(windows)]
    for path in [executable, executable.parent().unwrap()] {
        let status = std::process::Command::new("icacls")
            .arg(path)
            .args(["/grant", "*S-1-15-2-1:(RX)"])
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{}", path.display());
    }
    executable
}

/// Writes `bytes` as a model file in `dir`, which is made as the install step makes the model
/// folder (Windows: an inheritable read ACE for the helper's AppContainer only), so the real
/// path and the narrow SID are what CI proves.
fn model_file(dir: &std::path::Path, bytes: &[u8]) -> std::path::PathBuf {
    #[cfg(windows)]
    assert!(mycarlos_tauri_poc_lib::model_folder_for_tests(dir));
    let path = dir.join("FAKE-tiny-model.gguf");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn the_real_engine_reads_an_instruction_prefix_once_and_puts_it_back_after() {
    let dir = tempfile::tempdir().unwrap();
    let model = model_file(dir.path(), &tiny_model());
    let runner = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    runner.override_threads(Some(1));
    let summarize = |lang: &str, text: &str| {
        runner.summarize(lang, &[(0, text)]).unwrap();
        runner.last_prefix().unwrap()
    };
    let explain = |lang: &str| {
        runner
            .explain(lang, "blood test", "FAKE: a blood test was done.")
            .unwrap();
        runner.last_prefix().unwrap()
    };
    // Read the first time, and kept.
    let (prefix_len, hit, bytes) = summarize("en", "FAKE: a blood test was done.");
    assert!(
        prefix_len > 0 && !hit && bytes > 0,
        "{prefix_len} {hit} {bytes}"
    );
    let cold_hash = runner.last_answer_hash().unwrap();
    // The same request on another document: put back.
    assert_eq!(
        summarize("en", "FAKE: another document, other words."),
        (prefix_len, true, bytes)
    );
    // The tiny model writes the same whatever it reads: token for token, put back or not.
    assert_eq!(runner.last_answer_hash(), Some(cold_hash));
    // Another language, or an explanation: another prefix, read.
    assert!(!summarize("fr", "FAKE: a blood test was done.").1);
    assert!(!explain("en").1);
    assert!(explain("en").1);
    // Two are kept: the English summary's went when the others came.
    assert!(!summarize("en", "FAKE: a blood test was done.").1);
    runner.stop();
}

#[test]
fn the_real_engine_writes_an_answer_on_the_threads_it_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let model = model_file(dir.path(), &tiny_model());
    let runner = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    let pages = [(0, "FAKE: a blood test was done.")];
    runner.override_threads(Some(1));
    runner.summarize("en", &pages).unwrap();
    let (threads, batch) = runner.last_threads().unwrap();
    assert_eq!(threads, 1);
    assert!(batch >= 1);
    // The prefix is kept for the next summary on as many threads...
    runner.summarize("en", &pages).unwrap();
    assert_eq!(runner.last_threads(), Some((1, batch)));
    assert!(runner.last_prefix().unwrap().1);
    // ...and stays when the context is made again for other threads: it was read on the
    // prompt's threads, which do not change. Not when its last batch (of 512) is one token,
    // which llama.cpp reads on the answer threads.
    if batch > 1 {
        let prefix_len = runner.last_prefix().unwrap().0;
        runner.override_threads(Some(batch));
        runner.summarize("en", &pages).unwrap();
        assert_eq!(runner.last_threads(), Some((batch, batch)));
        assert_eq!(runner.last_prefix().unwrap().1, prefix_len % 512 != 1);
    }
    // As many as the prompt's again: the context is made again, inside the sandbox.
    runner.override_threads(Some(batch));
    runner
        .explain("en", "blood test", "FAKE: a blood test was done.")
        .unwrap();
    assert_eq!(runner.last_threads(), Some((batch, batch)));
    // The app's own number: never more than the prompt's.
    runner.override_threads(None);
    runner.summarize("en", &pages).unwrap();
    assert!(runner
        .last_threads()
        .is_some_and(|(threads, read_on)| (1..=batch).contains(&threads) && read_on == batch));
    runner.stop();
}

#[test]
fn the_real_engine_loads_the_model_as_handed_over_and_summarizes_under_the_grammar() {
    let dir = tempfile::tempdir().unwrap();
    let model = model_file(dir.path(), &tiny_model());
    let runner = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    let (sentences, last_page) = runner
        .summarize(
            "en",
            &[
                (0, "FAKE: a blood test was done."),
                (1, "FAKE: a second page."),
            ],
        )
        .unwrap();
    assert_eq!(last_page, 1);
    assert_eq!(sentences.len(), 10, "{sentences:?}");
    for (text, quote) in &sentences {
        assert_eq!((text.as_str(), quote.as_str()), ("a", "a"));
    }
    // No grammar for an explanation: it stops at its cap, all of it kept.
    let text = runner
        .explain("en", "blood test", "FAKE: a blood test was done.")
        .unwrap();
    assert!(!text.is_empty() && text.chars().all(|c| c == '"'), "{text}");
    runner.stop();
}

#[test]
fn the_helper_says_what_it_found_in_the_model_file_and_the_app_checks_it() {
    let dir = tempfile::tempdir().unwrap();
    let model = model_file(dir.path(), &tiny_model());
    let runner = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    let (card, rejected) = runner
        .card()
        .expect("the helper describes the model it loaded in its hello");
    // As the tiny model's own header says, read by llama.cpp in the helper.
    assert_eq!(card["architecture"], "llama", "{card}");
    assert_eq!(card["trainedContext"], 8_192, "{card}");
    assert_eq!(card["contextMade"], 8_192, "{card}");
    assert_eq!(card["layers"], 1, "{card}");
    // 256 byte tokens, then unknown, start and end.
    assert_eq!(card["vocabulary"], 259, "{card}");
    assert_eq!(card["recurrent"], false, "{card}");
    assert_eq!(card["hybrid"], false, "{card}");
    let parameters = card["parameters"].as_u64().unwrap();
    assert!(parameters > 0 && parameters < 1_000_000, "{card}");
    // Far smaller than any real model: the app does not keep it, and its limits stay the
    // catalogue's.
    assert_eq!(rejected.as_deref(), Some("Parameters"));
    runner.stop();
}

#[test]
fn a_model_file_claiming_more_context_than_llama_cpp_can_say_still_runs_without_its_card() {
    let dir = tempfile::tempdir().unwrap();
    // 2^31: llama.cpp hands it back as a negative int32_t, where llama-cpp-2's n_ctx_train
    // panics. The helper must still greet, and the app drop the card.
    let model = model_file(dir.path(), &tiny_model_claiming(1 << 31));
    let runner = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    let (card, rejected) = runner
        .card()
        .expect("the helper describes the model it loaded in its hello");
    assert_eq!(card["trainedContext"], 0, "{card}");
    assert_eq!(card["contextMade"], 8_192, "{card}");
    assert_eq!(rejected.as_deref(), Some("TrainedContext"));
    // And the model answers as before.
    runner.override_threads(Some(1));
    runner
        .summarize("en", &[(0, "FAKE: a blood test was done.")])
        .unwrap();
    runner.stop();
}

#[test]
fn a_model_file_that_is_not_a_model_ends_the_helper_before_it_greets() {
    let dir = tempfile::tempdir().unwrap();
    let model = model_file(dir.path(), b"GGUF FAKE but not a model");
    let error = ModelRunner::start(executable(), &model)
        .err()
        .expect("refused");
    assert!(error.contains("ended before its hello"), "{error}");
}

/// A real model from the environment over FAKE documents, for trying a model by hand:
/// `MYCARLOS_TEST_MODEL` names a GGUF file, `MYCARLOS_TEST_DOCS` a folder of FAKE `.txt`
/// documents, `MYCARLOS_TEST_LANG` the summaries' language (default `en`), `MYCARLOS_TEST_CHAT_FORMAT` the model's chat
/// format (`builtin`, the default, or `gemma4`), and `MYCARLOS_TEST_THREADS` a fixed number of
/// threads to write the answers on (default: the app's own number). Prints each answer
/// and its time. Never in CI: run with `--ignored --nocapture`.
#[test]
#[ignore = "needs a real model file; run by hand with --ignored --nocapture"]
fn a_real_model_from_the_environment_summarizes_fake_documents() {
    use std::time::Instant;
    let variable = |name: &str| {
        std::path::PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name}")))
    };
    let (model, docs) = (
        variable("MYCARLOS_TEST_MODEL"),
        variable("MYCARLOS_TEST_DOCS"),
    );
    let lang = std::env::var("MYCARLOS_TEST_LANG").unwrap_or_else(|_| "en".to_owned());
    let started = Instant::now();
    let format =
        std::env::var("MYCARLOS_TEST_CHAT_FORMAT").unwrap_or_else(|_| "builtin".to_owned());
    let runner = ModelRunner::start_with(executable(), &model, &format)
        .unwrap_or_else(|error| panic!("{error}"));
    println!("started in {:.1} s", started.elapsed().as_secs_f64());
    // MYCARLOS_TEST_THREADS: write every answer on that many threads, whatever the load.
    if let Some(threads) = std::env::var("MYCARLOS_TEST_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
    {
        runner.override_threads(Some(threads));
        println!("answers on {threads} threads");
    }
    let mut names: Vec<_> = std::fs::read_dir(&docs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    names.sort();
    for path in names {
        let text = std::fs::read_to_string(&path).unwrap();
        let asked = Instant::now();
        let answer = runner.summarize(&lang, &[(0, &text)]);
        println!(
            "\n== {} ({:.1} s)",
            path.file_name().unwrap().to_string_lossy(),
            asked.elapsed().as_secs_f64()
        );
        match answer {
            Ok((sentences, _)) => {
                for (text, quote) in sentences {
                    println!("- {text}\n    [{quote}]");
                }
                println!("  stats: {}", runner.last_stats());
                for quote in runner.last_unlocated() {
                    println!("  quote not in the text: [{quote}]");
                }
            }
            Err(error) => println!("  failed: {error}"),
        }
    }
    let asked = Instant::now();
    let explained = runner.explain(
        &lang,
        "ejection fraction",
        "An echocardiogram on 2026-10-16 showed an ejection fraction of 35%, unchanged from 2024.",
    );
    println!(
        "\n== explain ({:.1} s): {explained:?}",
        asked.elapsed().as_secs_f64()
    );
    println!("  stats: {}", runner.last_stats());
    runner.stop();
}

/// By hand, with a real model (`MYCARLOS_TEST_MODEL`, and `MYCARLOS_TEST_CHAT_FORMAT` as above):
/// one start, no answer. Prints the card the helper sent (`context made`, the cache size, the
/// weights) and the helper process's memory (`VmHWM`, the peak resident size; `VmRSS`; `VmPeak`),
/// for checking the memory formula against a real run (#305). Run it under `model.lock`, pinned to
/// as many CPUs as the helper has threads.
#[test]
#[ignore = "needs a real model file; run by hand with --ignored --nocapture"]
fn a_real_model_loads_and_reports_its_card_and_peak_memory() {
    let model = std::path::PathBuf::from(
        std::env::var_os("MYCARLOS_TEST_MODEL").expect("MYCARLOS_TEST_MODEL"),
    );
    let format =
        std::env::var("MYCARLOS_TEST_CHAT_FORMAT").unwrap_or_else(|_| "builtin".to_owned());
    let started = std::time::Instant::now();
    let runner = ModelRunner::start_with(executable(), &model, &format)
        .unwrap_or_else(|error| panic!("{error}"));
    println!("started in {:.1} s", started.elapsed().as_secs_f64());
    println!("card: {}", runner.last_card());
    let me = std::process::id();
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let field = |name: &str| {
            status
                .lines()
                .find(|line| line.starts_with(name))
                .map(|line| line.trim().to_owned())
        };
        if field("PPid:").is_some_and(|line| line.ends_with(&format!("\t{me}"))) {
            println!("helper pid {}:", entry.file_name().to_string_lossy());
            for name in ["Name:", "VmPeak:", "VmHWM:", "VmRSS:", "VmData:"] {
                println!("  {}", field(name).unwrap_or_default());
            }
        }
    }
    runner.stop();
}

/// By hand, with a real model (`MYCARLOS_TEST_MODEL`): an answer read from a put-back prefix
/// after another document is word for word the answer a fresh helper gives, for a summary and
/// for an explanation after it, so nothing of the first document carries over. Never in CI:
/// run with `--ignored --nocapture`.
#[test]
#[ignore = "needs a real model file; run by hand with --ignored --nocapture"]
fn a_real_model_answers_the_same_after_another_document_as_fresh() {
    let model = std::path::PathBuf::from(
        std::env::var_os("MYCARLOS_TEST_MODEL").expect("MYCARLOS_TEST_MODEL"),
    );
    let first = "FAKE-MARKER-Q7 Rowan Testwood: potassium 6.9 mmol/L, start spironolactone \
                 25 mg daily, see Dr. Fakeham in 3 days.";
    let second = "FAKE lab report. Potassium is mildly high (5.3 mmol/L). The A1c of 8.1% is \
                  above the usual target. Repeat the potassium within 1 week.";
    let (term, context) = ("A1c", "The A1c of 8.1% is above the usual target.");
    let warm = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    warm.summarize("en", &[(0, first)]).unwrap();
    let warm_summary = warm.summarize("en", &[(0, second)]).unwrap();
    let warm_summary_hash = warm.last_answer_hash().unwrap();
    assert!(warm.last_prefix().unwrap().1, "the prefix was put back");
    let warm_explained = warm.explain("en", term, context).unwrap();
    let warm_explained_hash = warm.last_answer_hash().unwrap();
    warm.explain("en", term, first).unwrap();
    let warm_again = warm.explain("en", term, context).unwrap();
    let warm_again_hash = warm.last_answer_hash().unwrap();
    assert!(warm.last_prefix().unwrap().1, "the prefix was put back");
    warm.stop();
    let cold = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    let cold_summary = cold.summarize("en", &[(0, second)]).unwrap();
    let cold_summary_hash = cold.last_answer_hash().unwrap();
    assert!(
        !cold.last_prefix().unwrap().1,
        "a fresh helper reads the prefix"
    );
    let cold_explained = cold.explain("en", term, context).unwrap();
    let cold_explained_hash = cold.last_answer_hash().unwrap();
    cold.stop();
    println!("summary: {warm_summary:?}\nexplain: {warm_explained:?}");
    println!(
        "token hashes: summary {warm_summary_hash:016x} / {cold_summary_hash:016x}, explain \
         {warm_explained_hash:016x} / {cold_explained_hash:016x}"
    );
    // Token for token the same: what the model wrote, not only what was read from it.
    assert_eq!(warm_summary_hash, cold_summary_hash);
    assert_eq!(warm_explained_hash, cold_explained_hash);
    assert_eq!(warm_again_hash, cold_explained_hash);
    assert_eq!(warm_summary, cold_summary);
    assert_eq!(warm_explained, cold_explained);
    assert_eq!(warm_again, cold_explained);
    for (text, quote) in &warm_summary.0 {
        assert!(!text.contains("FAKE-MARKER") && !quote.contains("FAKE-MARKER"));
    }
    assert!(!warm_explained.contains("FAKE-MARKER"));
}

/// By hand, with a real model (`MYCARLOS_TEST_MODEL`) on a computer with at least 4 cores: a
/// summary written after the answer threads changed, from the prefix kept across the change, is
/// word for word the summary a fresh helper writes on those threads, both ways (all of the
/// helper's threads to 2, and 2 to all). Prints the prompt times, kept and fresh. Never in CI:
/// run with `--ignored --nocapture`.
#[test]
#[ignore = "needs a real model file; run by hand with --ignored --nocapture"]
fn a_real_model_answers_the_same_after_a_change_of_threads_as_fresh() {
    let model = std::path::PathBuf::from(
        std::env::var_os("MYCARLOS_TEST_MODEL").expect("MYCARLOS_TEST_MODEL"),
    );
    let first = "FAKE-MARKER-Q7 Rowan Testwood: potassium 6.9 mmol/L, start spironolactone \
                 25 mg daily, see Dr. Fakeham in 3 days.";
    let second = "FAKE lab report. Potassium is mildly high (5.3 mmol/L). The A1c of 8.1% is \
                  above the usual target. Repeat the potassium within 1 week.";
    let probe = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    probe.summarize("en", &[(0, first)]).unwrap();
    let (_, all) = probe.last_threads().unwrap();
    probe.stop();
    assert!(
        all > 2,
        "needs more than 2 threads for the helper, found {all}"
    );
    for (before, after) in [(all, 2), (2, all)] {
        let kept =
            ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
        kept.override_threads(Some(before));
        kept.summarize("en", &[(0, first)]).unwrap();
        kept.override_threads(Some(after));
        let kept_summary = kept.summarize("en", &[(0, second)]).unwrap();
        let kept_hash = kept.last_answer_hash().unwrap();
        assert_eq!(kept.last_threads(), Some((after, all)));
        assert!(
            kept.last_prefix().unwrap().1,
            "the prefix was kept across the change"
        );
        let kept_stats = kept.last_stats();
        kept.stop();
        let fresh =
            ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
        fresh.override_threads(Some(after));
        let fresh_summary = fresh.summarize("en", &[(0, second)]).unwrap();
        let fresh_hash = fresh.last_answer_hash().unwrap();
        assert!(
            !fresh.last_prefix().unwrap().1,
            "a fresh helper reads the prefix"
        );
        let fresh_stats = fresh.last_stats();
        fresh.stop();
        println!("{before} -> {after} threads: kept {kept_stats}\n  fresh {fresh_stats}");
        println!("  token hashes: kept {kept_hash:016x} / fresh {fresh_hash:016x}");
        // Token for token the same: what the model wrote, not only what was read from it.
        assert_eq!(kept_hash, fresh_hash);
        assert_eq!(kept_summary, fresh_summary);
        for (text, quote) in &kept_summary.0 {
            assert!(!text.contains("FAKE-MARKER") && !quote.contains("FAKE-MARKER"));
        }
    }
}

/// The evaluation run's measured summary, on the tiny model: each sentence with its quote and
/// whether it was found, the fit, the stats, the runner's time limit, and the model file's hash.
#[test]
fn a_measured_summary_reports_its_quotes_fit_stats_limit_and_model_file() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let bytes = tiny_model();
    let model = model_file(dir.path(), &bytes);
    let runner = ModelRunner::start(executable(), &model).unwrap_or_else(|error| panic!("{error}"));
    let pages = [
        (0, "FAKE: a blood test was done."),
        (1, "FAKE: a second page."),
    ];
    let measured = runner.summarize_measured("en", &pages).unwrap();
    assert_eq!((measured.last_page, measured.last_page_cut), (1, false));
    assert_eq!(measured.sentences.len(), 10, "{measured:?}");
    for sentence in &measured.sentences {
        assert_eq!(
            (sentence.text.as_str(), sentence.quote.as_str()),
            ("a", "a")
        );
        assert!(sentence.located);
    }
    let stats = measured.stats.as_ref().expect("stats");
    assert!(stats["promptTokens"].as_u64().unwrap() > 0, "{stats}");
    assert!(stats["answerTokens"].as_u64().unwrap() > 0, "{stats}");
    // The runner's own limit: 30 s + 150 ms for each of 750 + 48 bytes / 3 prompt tokens,
    // + 600 ms for each of the 600 answer tokens allowed.
    assert_eq!(
        measured.answer_limit_ms,
        30_000 + 150 * (750 + 16) + 600 * 600
    );
    let (sha256, size) = runner.model_file();
    assert_eq!(size, bytes.len() as u64);
    assert_eq!(sha256, format!("{:x}", Sha256::digest(&bytes)));
    runner.stop();
}

/// A build's summary fingerprint covers its prompt, grammar and caps, per language.
#[test]
fn a_summary_build_names_its_prompt_grammar_and_caps_by_one_fingerprint() {
    use mycarlos_tauri_poc_lib::model_engine_testing::summary_build;
    let en = summary_build("en").unwrap();
    assert_eq!(en, summary_build("en").unwrap());
    assert_eq!(en["fingerprint"].as_str().unwrap().len(), 64);
    assert_ne!(
        en["fingerprint"],
        summary_build("fr").unwrap()["fingerprint"]
    );
    let cap = en["caps"]["maxSentences"].as_u64().unwrap();
    assert!(en["summaryPrompt"]
        .as_str()
        .unwrap()
        .contains(&format!("in English, in at most {cap} short")));
    assert!(en["grammar"]
        .as_str()
        .unwrap()
        .contains(&format!("{{0,{}}}", cap - 1)));
    assert!(summary_build("xx").is_err());
}

/// By hand, never in CI: one evaluation run of the AI summary over FAKE documents
/// (`scripts/summary-evaluation/harness/HARNESS.md`). A real model (`MYCARLOS_TEST_MODEL`) summarizes
/// each document in `MYCARLOS_EVAL_DOCS` (`<id>.json`: `{"id","lang","pages":[{"index","text"}]}`)
/// in `MYCARLOS_TEST_LANG` (default `en`), through the app's own helper and sandbox. Each answer is
/// appended to `MYCARLOS_EVAL_OUT` as one JSON line, written and synced before the next document,
/// after a first line naming the run: `MYCARLOS_EVAL_VARIANT`, `MYCARLOS_EVAL_COMMIT`, this build's
/// summary fingerprint (prompt, grammar, caps) and the model file's SHA-256 as it was handed over.
/// `MYCARLOS_EVAL_EXPECT_SHA256`, when set, refuses any other model file. A run stopped part way is
/// resumed only for identical actual helper/harness binaries, commit, variant, build, model, chat
/// format, language, explicit thread count and full input manifest. Actual failed attempts stay
/// recorded; a failure stops this run before the next document. An incomplete tail is refused,
/// never discarded automatically. `MYCARLOS_TEST_CHAT_FORMAT` defaults to builtin.
/// On Linux each line also carries the helper's memory (`helper_memory`): the run's after the
/// model loaded, each document's its own peak.
/// `MYCARLOS_EVAL_REUSE=<an earlier run's .jsonl>` reuses that run's recorded raw answer (`rawAnswer`)
/// for each document whose earlier record says the same model file, chat format, build fingerprint,
/// language and pages hash: the model is not asked, the app's steps run on the recorded answer
/// (`ModelRunner::finish_measured`), and the line says `reused` with where the answer came from.
/// `MYCARLOS_EVAL_FRESH=1` ignores `MYCARLOS_EVAL_REUSE` and asks the model for every document;
/// `MYCARLOS_EVAL_REUSE_SAME_HELPER=1` also requires the same helper executable hash.
#[test]
#[ignore = "needs a real model file; run by hand with --ignored --nocapture"]
fn a_real_model_evaluation_run() {
    use mycarlos_tauri_poc_lib::model_engine_testing::{engine_info, summary_build};
    use serde_json::{json, Value};
    use std::io::Write;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let optional = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let model = std::path::PathBuf::from(variable("MYCARLOS_TEST_MODEL"));
    let docs = std::path::PathBuf::from(variable("MYCARLOS_EVAL_DOCS"));
    let out = std::path::PathBuf::from(variable("MYCARLOS_EVAL_OUT"));
    let lang = optional("MYCARLOS_TEST_LANG").unwrap_or_else(|| "en".to_owned());
    let format = optional("MYCARLOS_TEST_CHAT_FORMAT").unwrap_or_else(|| "builtin".to_owned());
    let threads: u32 = variable("MYCARLOS_TEST_THREADS")
        .parse()
        .expect("positive thread count");
    assert!(
        threads > 0,
        "explicit positive MYCARLOS_TEST_THREADS required"
    );
    let variant = variable("MYCARLOS_EVAL_VARIANT");
    let commit = variable("MYCARLOS_EVAL_COMMIT");
    assert!(
        !variant.trim().is_empty() && !commit.trim().is_empty(),
        "variant and commit are required"
    );
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    let build = summary_build(&lang).unwrap();

    let mut documents: Vec<(String, Value)> = std::fs::read_dir(&docs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| {
            let document: Value =
                evaluation_evidence::strict_json(&std::fs::read(&path).unwrap()).unwrap();
            let id = document["id"].as_str().expect("document id").to_owned();
            assert_eq!(
                path.file_stem().and_then(|s| s.to_str()),
                Some(id.as_str()),
                "input filename differs from ID"
            );
            (id, document)
        })
        .collect();
    documents.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        !documents.is_empty(),
        "no <id>.json documents in {}",
        docs.display()
    );

    let manifest =
        evaluation_evidence::document_manifest(&documents).expect("valid unique input documents");
    let program = executable();
    let runner_sha256 =
        evaluation_evidence::executable_sha256(program).expect("hash the actual helper executable");
    let harness_sha256 = evaluation_evidence::executable_sha256(&std::env::current_exe().unwrap())
        .expect("hash the actual harness executable");
    let started = Instant::now();
    let runner =
        ModelRunner::start_with(program, &model, &format).unwrap_or_else(|error| panic!("{error}"));
    let start_ms = started.elapsed().as_millis() as u64;
    let (model_sha256, model_bytes) = runner.model_file();
    // The helper's memory once the model is loaded: its peak so far is the load's.
    let loaded = helper_memory::helper().and_then(helper_memory::read);
    if let Some(expected) = optional("MYCARLOS_EVAL_EXPECT_SHA256") {
        assert_eq!(model_sha256, expected, "not the expected model file");
    }
    runner.override_threads(Some(threads));
    let run = json!({
        "kind": "run",
        "variant": variant,
        "commit": commit,
        "runnerSha256": runner_sha256,
        "harnessSha256": harness_sha256,
        "documents": manifest,
        "build": build,
        // The llama.cpp binding's version and its system information (CPU features, backends):
        // what the generation ran on, which the build fingerprint does not say. A recorded answer
        // is reused only when this is equal (`prior_answers`).
        "engine": engine_info(),
        "model": {
            "file": model.file_name().map(|name| name.to_string_lossy().into_owned()),
            "sha256": model_sha256,
            "bytes": model_bytes,
            "chatFormat": format,
        },
        "lang": lang,
        "threads": threads,
        "startMs": start_ms,
        "startedAt": now(),
        "helperMemory": loaded,
    });

    // Compare actual executable/configuration and the full input manifest before any append.
    // Failed attempts remain evidence; only unattempted IDs are resumed.
    let previous = if out.exists() {
        std::fs::read(&out).unwrap()
    } else {
        Vec::new()
    };
    let resume = evaluation_evidence::resume(&previous, &run)
        .unwrap_or_else(|error| panic!("{}: {error}", out.display()));
    if resume.complete {
        println!("{} is already complete; nothing appended", out.display());
        runner.stop();
        return;
    }
    let done = resume.done;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&out)
        .unwrap();
    let mut append = |entry: &Value| {
        writeln!(file, "{entry}").unwrap();
        file.sync_data().unwrap();
    };
    if resume.needs_header {
        append(&run);
    }
    println!(
        "run {} on {} ({} documents, {} done)",
        run["variant"],
        lang,
        documents.len(),
        done.len()
    );

    // A recorded answer is reused only when the model file, the build fingerprint (prompt, grammar
    // and caps), the chat format, the language and the document's pages are all the same as in this
    // run: the app's decoding is greedy, so the answer would be the same tokens again, and only the
    // app's steps (which may have changed since) are run on it. MYCARLOS_EVAL_FRESH forces every
    // document through the model.
    let reusable = match (
        optional("MYCARLOS_EVAL_REUSE"),
        optional("MYCARLOS_EVAL_FRESH"),
    ) {
        (Some(path), None) => prior_answers(
            std::path::Path::new(&path),
            &run,
            optional("MYCARLOS_EVAL_REUSE_SAME_HELPER").is_some(),
        ),
        (Some(_), Some(_)) => {
            println!("MYCARLOS_EVAL_FRESH is set: every document is run on the model");
            std::collections::HashMap::new()
        }
        _ => std::collections::HashMap::new(),
    };

    let attempts = evaluation_evidence::write_attempts(
        documents.iter().filter(|(id, _)| !done.contains(id)),
        |id, document| {
            let pages: Vec<(u32, String)> = document["pages"]
                .as_array()
                .expect("pages")
                .iter()
                .map(|page| {
                    (
                        page["index"].as_u64().expect("page index") as u32,
                        page["text"].as_str().expect("page text").to_owned(),
                    )
                })
                .collect();
            let borrowed: Vec<(u32, &str)> = pages
                .iter()
                .map(|(index, text)| (*index, text.as_str()))
                .collect();
            // The helper's peak is set back just before the document, so the line carries this
            // document's own peak; "helperStart" when that could not be done or the helper restarted.
            let before = helper_memory::helper();
            let reset = before.is_some_and(helper_memory::reset_peak);
            let asked = Instant::now();
            let prior = reusable.get(id);
            let answer = match prior {
                Some((raw, _)) => {
                    ModelRunner::finish_measured(&lang, &borrowed, raw, &model_sha256)
                }
                None => runner.summarize_measured(&lang, &borrowed),
            };
            let wall_ms = asked.elapsed().as_millis() as u64;
            let after = helper_memory::helper();
            let memory = after.and_then(helper_memory::read).map(|mut memory| {
                memory["peakSince"] = json!(if reset && after == before {
                    "document"
                } else {
                    "helperStart"
                });
                memory
            });
            let mut entry = json!({
                "kind": "document",
                "id": id,
                "docLang": document["lang"],
                "pagesSha256": run["documents"][id]["pagesSha256"],
                "pages": pages.len(),
                "textBytes": pages.iter().map(|(_, text)| text.len()).sum::<usize>(),
                "wallMs": wall_ms,
                "helperMemory": memory,
            });
            if let Some((_, from)) = prior {
                // `wallMs` is then the time of the app's steps alone; the generation's own time and
                // stats are in the reused answer's record (`from`).
                entry["reused"] = from.clone();
            }
            match &answer {
                Ok(measured) => {
                    entry["result"] = serde_json::to_value(measured).unwrap();
                    println!(
                        "{id}: {:.1} s{}, {} sentences, {} located{}",
                        wall_ms as f64 / 1000.0,
                        if prior.is_some() {
                            " (reused answer)"
                        } else {
                            ""
                        },
                        measured.sentences.len(),
                        measured
                            .sentences
                            .iter()
                            .filter(|sentence| sentence.located)
                            .count(),
                        if measured.last_page_cut { ", cut" } else { "" }
                    );
                }
                Err(error) => {
                    entry["error"] = json!(error);
                    println!(
                        "{id}: failed after {:.1} s: {error}",
                        wall_ms as f64 / 1000.0
                    );
                }
            }
            entry
        },
        |entry| append(entry),
    );
    let answered = match attempts {
        Ok(count) => count,
        Err(_) => {
            runner.stop();
            panic!(
                "evaluation stopped after a recorded failure; remaining documents can be resumed"
            );
        }
    };
    append(&json!({"kind": "end", "answered": done.len() + answered, "finishedAt": now()}));
    runner.stop();
}

/// A recorded answer is reused only when the earlier run's header says the same model file, chat
/// format, build fingerprint, language and engine (the llama.cpp binding and the CPU features), the
/// document's pages hash is the same and its record has a raw answer and no error. No model is
/// needed: this reads two small FAKE run files.
#[test]
fn a_recorded_answer_is_reused_only_for_the_same_engine_pages_and_header() {
    use serde_json::{json, Value};
    let header = |engine: Value, variant: &str| {
        json!({
            "kind": "run", "variant": variant, "commit": "c0ffee", "runnerSha256": "r1", "threads": 3,
            "model": {"sha256": "m1", "chatFormat": "builtin"},
            "build": {"fingerprint": "f1"}, "lang": "en", "engine": engine,
            "documents": {"fake-one": {"pagesSha256": "p1"}, "fake-two": {"pagesSha256": "p2"}},
        })
    };
    let engine = json!({"llamaCpp2": "0.1.160", "system": "CPU : AVX2 = 1 |"});
    let record = |id: &str, pages: &str, with_raw: bool, error: bool| {
        let mut entry = json!({"kind": "document", "id": id, "pagesSha256": pages, "result": {"sentences": []}});
        if with_raw {
            entry["result"]["rawAnswer"] = json!({"id": 1});
        }
        if error {
            entry["error"] = json!("TimedOut");
        }
        entry
    };
    let dir = tempfile::tempdir().unwrap();
    let earlier = |name: &str, engine: Value| {
        let lines = [
            header(engine, "B0"),
            record("fake-one", "p1", true, false),
            record("fake-two", "p-other", true, false),
        ];
        let path = dir.path().join(format!("{name}.jsonl"));
        std::fs::write(
            &path,
            lines
                .iter()
                .map(|line| format!("{line}\n"))
                .collect::<String>(),
        )
        .unwrap();
        path
    };

    // The same header: the document with the same pages hash is reused (with where it came from),
    // the one whose pages changed is not.
    let path = earlier("recorded", engine.clone());
    let found = prior_answers(&path, &header(engine.clone(), "E1"), false);
    assert_eq!(found.len(), 1);
    assert!(found.contains_key("fake-one"));
    assert_eq!(found["fake-one"].1["variant"], "B0");
    assert_eq!(found["fake-one"].1["threads"], 3);
    // The helper executable is not in the default key, but is when asked for.
    let mut other_helper = header(engine.clone(), "E1");
    other_helper["runnerSha256"] = json!("r2");
    assert_eq!(prior_answers(&path, &other_helper, false).len(), 1);
    assert!(prior_answers(&path, &other_helper, true).is_empty());
    // Another CPU feature set (or llama.cpp binding) is another engine: nothing is reused.
    let other_cpu = json!({"llamaCpp2": "0.1.160", "system": "CPU : AVX512 = 1 |"});
    assert!(prior_answers(&path, &header(other_cpu, "E1"), false).is_empty());
    let other_binding = json!({"llamaCpp2": "0.1.161", "system": "CPU : AVX2 = 1 |"});
    assert!(prior_answers(&path, &header(other_binding, "E1"), false).is_empty());

    // An earlier run that did not record its engine (an older file) is never reused.
    let path = earlier("older", Value::Null);
    assert!(prior_answers(&path, &header(engine, "E1"), false).is_empty());
}

/// The engine the run header records is real, not empty: llama.cpp's system information is
/// callable before any model is loaded (it is a direct dependency of this crate), and it names the
/// CPU features; the binding's version is the one `Cargo.toml` pins.
#[test]
fn the_engine_info_names_the_binding_and_the_cpu_features() {
    let info = mycarlos_tauri_poc_lib::model_engine_testing::engine_info();
    assert_eq!(info["llamaCpp2"], "0.1.160");
    let system = info["system"]
        .as_str()
        .expect("the system information is text");
    assert!(!system.trim().is_empty(), "empty system information");
    assert!(
        system.contains("CPU"),
        "no CPU features in the system information: {system}"
    );
}

/// What an earlier run's record allows this run to reuse (`MYCARLOS_EVAL_REUSE`): for each document
/// the earlier run answered without error and recorded the helper's raw answer for (`rawAnswer`),
/// the answer and where it came from, when the earlier run's header says the same model file, chat
/// format, build fingerprint (prompt, grammar, caps) and language as `run`, and the document's pages
/// have the same hash. Anything else is not reused (the reason is printed) and goes to the model.
/// `same_helper` (`MYCARLOS_EVAL_REUSE_SAME_HELPER`) also requires the same helper executable
/// (`runnerSha256`). That executable is the app itself, which changes with every code change, so it
/// is not in the default key (the steps being evaluated live in it); require it after a change to the
/// generation itself (the llama.cpp crate, the sampler), which the fingerprint does not cover.
fn prior_answers(
    path: &std::path::Path,
    run: &serde_json::Value,
    same_helper: bool,
) -> std::collections::HashMap<String, (serde_json::Value, serde_json::Value)> {
    use serde_json::{json, Value};
    let mut found = std::collections::HashMap::new();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            println!("not reusing {}: {error}", path.display());
            return found;
        }
    };
    let mut lines = text.lines();
    let Some(first) = lines
        .next()
        .and_then(|line| serde_json::from_str::<Value>(line).ok())
    else {
        println!("not reusing {}: no readable header", path.display());
        return found;
    };
    let checks = [
        (
            "model file",
            &first["model"]["sha256"],
            &run["model"]["sha256"],
        ),
        (
            "chat format",
            &first["model"]["chatFormat"],
            &run["model"]["chatFormat"],
        ),
        (
            "build fingerprint",
            &first["build"]["fingerprint"],
            &run["build"]["fingerprint"],
        ),
        // A run that did not record its engine (an older run file) is not reusable.
        ("engine", &first["engine"], &run["engine"]),
        ("language", &first["lang"], &run["lang"]),
    ];
    for (name, earlier, now) in checks {
        if earlier.is_null() || earlier != now {
            println!("not reusing {}: the {name} differs", path.display());
            return found;
        }
    }
    if same_helper
        && (first["runnerSha256"].is_null() || first["runnerSha256"] != run["runnerSha256"])
    {
        println!(
            "not reusing {}: the helper executable differs (MYCARLOS_EVAL_REUSE_SAME_HELPER is set)",
            path.display()
        );
        return found;
    }
    for line in lines {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(id) = entry["id"].as_str() else {
            continue;
        };
        let raw = &entry["result"]["rawAnswer"];
        if entry["kind"] != "document"
            || !entry["error"].is_null()
            || raw.is_null()
            || entry["pagesSha256"].is_null()
            || entry["pagesSha256"] != run["documents"][id]["pagesSha256"]
        {
            continue;
        }
        found.insert(
            id.to_owned(),
            (
                raw.clone(),
                json!({
                    "variant": first["variant"],
                    "commit": first["commit"],
                    "threads": first["threads"],
                    "runnerSha256": first["runnerSha256"],
                    "file": path.display().to_string(),
                }),
            ),
        );
    }
    println!(
        "reusing {} recorded answer(s) from {}",
        found.len(),
        path.display()
    );
    found
}

/// The model helper's memory for the evaluation run, from the kernel's own counts (Linux only;
/// elsewhere nothing is measured). It tells how much memory a summary really takes beside the
/// model, so the working allowance the app asks for can be checked against it.
#[cfg(target_os = "linux")]
mod helper_memory {
    use serde_json::{json, Value};

    /// The helper this test process started: its own child, running with the helper argument.
    pub fn helper() -> Option<u32> {
        let parent = std::process::id().to_string();
        std::fs::read_dir("/proc")
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .find(|pid| {
                let status =
                    std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
                let child = status
                    .lines()
                    .find_map(|line| line.strip_prefix("PPid:"))
                    .is_some_and(|value| value.trim() == parent);
                let arguments = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
                child
                    && arguments
                        .split(|byte| *byte == 0)
                        .any(|argument| argument == b"--mycarlos-model-helper")
            })
    }

    /// Sets the helper's peak resident size back to its present size (`clear_refs` 5), so that
    /// the next reading's peak is the next document's own. False when the kernel refused.
    pub fn reset_peak(pid: u32) -> bool {
        std::fs::write(format!("/proc/{pid}/clear_refs"), "5").is_ok()
    }

    /// The peak resident size since the last reset (or the helper's start), the size now and its
    /// anonymous, file and shared parts (the weights are in the file or shared part), in KiB,
    /// and the memory the machine still had available.
    pub fn read(pid: u32) -> Option<Value> {
        let kib = |text: &str, name: &str| {
            text.lines().find_map(|line| {
                line.strip_prefix(name)?
                    .strip_prefix(':')?
                    .trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
        };
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let machine = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        Some(json!({
            "peakKiB": kib(&status, "VmHWM")?,
            "rssKiB": kib(&status, "VmRSS"),
            "anonKiB": kib(&status, "RssAnon"),
            "fileKiB": kib(&status, "RssFile"),
            "shmemKiB": kib(&status, "RssShmem"),
            "availableKiB": kib(&machine, "MemAvailable"),
        }))
    }
}

#[cfg(windows)]
mod helper_memory {
    pub fn helper() -> Option<u32> {
        None
    }

    pub fn reset_peak(_pid: u32) -> bool {
        false
    }

    pub fn read(_pid: u32) -> Option<serde_json::Value> {
        None
    }
}
