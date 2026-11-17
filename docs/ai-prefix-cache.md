# Saved summary prefix (AI helper)

The first summary after the helper starts reads the summary's instruction prefix (about 560 tokens: the
chat template's opening, the system text and the summary request's fixed words) before the document. On a
typical computer that is 35 to 40 seconds. The helper can instead put back llama.cpp's state after that
prefix, saved by an earlier start. Nothing of a document is ever in it. THREAT_MODEL AI-04, AI-06 and
AI-07 describe the bounds; this page is the map of the code and how each platform is checked.

## How a start goes

1. The app (`model_runtime::start`, `prefix_cache_host`) builds the start's fields: model hash, chat format,
   language, sentence cap, the SHA-256 of the running executable, threads, context. The vault names the file
   (`vault::prefix_cache`, an HMAC under a key derived from the master key) and opens it if it is there
   (XChaCha20-Poly1305; nothing inside is read before the tag checks out). A file that does not open is
   deleted. With a file: mode "in". Without one, and within this run's budget: mode "out". Otherwise "warm".
2. `local_runner::prefix_start`: the control line is the helper's first stdin line (`model_helper::Control`).
   - Linux: "in" passes a fully sealed memfd as descriptor 4; "out" passes a pipe's write end as descriptor 5.
     `bound()` copies every source above 10 with `F_DUPFD_CLOEXEC`, then `dup2`s it into place, and closes 4
     and 5 when they are not passed. The helper is started from `/proc/self/exe`.
   - Windows: the pipe end is duplicated into the **suspended** child (`DUPLICATE_SAME_ACCESS |
     DUPLICATE_CLOSE_SOURCE`, never inherited), and the control line, which carries the handle's value, is
     written before `ResumeThread`. For "in", the payload (a u64 length, then the bytes) is written from its
     own thread **after** the resume.
3. The helper (`model_helper::serve_model`, `confine`): reads the control line before the sandbox; checks
   descriptor 4 is a sealed memfd / 5 a write-only pipe (Windows: `GetFileType` is a pipe); loads the model;
   closes the model's descriptor; says hello (with its build-inputs hash); then, still under the load filter,
   either checks every field of the saved key (`saved_prefix::Key::mismatch`) and restores it, or reads the
   prefix and, for "out", writes one message back and closes the pipe; then the unchanged answer filter;
   then the `ready` line (`prefixSource`, `cacheReject`). Only then does it read requests.
4. The app waits for `ready` (and for "out", the one message and the end of the pipe), within the warm
   limit, stopping the helper on lock or cancel. A failure before `ready` with a file deletes the file and
   starts once more without one. After `ready`, a handed-back message is sealed and written on its own
   thread, holding the model store's locks with `try_lock` (a busy store abandons the save).

Budgets per run of the app: one save per key, two per model; a key whose fresh file is refused is not
cached again in that run. At most two files per model on disk, least recently used first out. Removing a
model deletes its files.

## Review items (for the security review)

- **Open after the first review (17 Nov):** S4, the unbounded state getter: a reviewed one-function patch of llama-cpp-2 (`[patch.crates-io]`) giving a sized getter and setter. S5, the stub, ordering and failure-loop tests (T6–T10, host budgets). C3, fewer large copies and AEAD outside the session lock. C4, the CPU in the key. C5, the effective context settings. C9, reject reasons in the answer stats. Build inputs: no commit or dirty flag yet (the executable's hash is the primary key).

- llama-cpp-2 0.1.160 has no raw context pointer: the save uses its `state_seq_get_data_ext`, which passes
  `usize::MAX` as the buffer size, bounded by the size `state_seq_get_size_ext` computed just before on the
  same context with nothing in between. The alternative is a reviewed one-function patch of the crate.
- The restore uses the crate's `state_seq_set_data_ext`, which reports only "some bytes read"; the safe
  re-capture's length stands in for `n == len`.
- llama-cpp-2 does not show the context settings llama.cpp resolves itself ("auto"): the context identity is
  the requested settings and the model's shape; the executable's hash (app side) covers the rest.
- `libm_id` calls the C library's `cosf`, `sinf`, `expf`, `logf`, `powf`, `tanhf`, `log1pf` and `erff`
  directly (the Universal CRT on Windows).
- The control line is read before the sandbox (it is bounded to 1 KiB, strict JSON, and holds no document).
- Cleaning the cache folder happens when a summary start plans, while the vault is open; it is not tied to
  the vault's storage lock any more tightly than that.

## Checks

| What | Where | Linux CI | Windows CI | By hand, real model |
|---|---|---|---|---|
| Payload layout, bounds, each key field | `saved_prefix` unit tests | yes | yes | |
| Seal, open, name, other vault, locked vault, password change | `vault::prefix_cache` tests | yes | yes | |
| Folder: links, FIFOs, folders refused; atomic write; cleaning; per-model removal | `prefix_cache_files` tests | yes | yes (reparse points, final paths) | |
| Protected DACL: no AppContainer entry inherited after `grant_read` | `model_acl` test | | yes | |
| One bounded message from the pipe; control line shape; sealed memfd at offset 0 | `local_runner::prefix_start` tests | yes | partly | |
| Stub start with a control line and `ready`; lock during the warm stage; fd 4/5 hygiene (T6–T9) | `tests/model_helper.rs` (stub): **TO WRITE** (the stub must first accept "in"/"out") | | | |
| Byte-identical answers: cold, kept in memory, restored from disk, 2-thread case (R1) | | | | **Linux: here. Windows: a real PC** |
| Rejects: each key field, an edited byte (R2); a rebuilt executable misses (R5) | | | | Linux here; Windows PC |
| Time saved on the first summary (R3) | | | | Linux here (22:00Z window); Windows PC |

## Windows by-hand checklist (a real Windows PC, after Windows CI is green)

FAKE documents only (the two-document T2 set). An installed evaluation build with the model added.

1. Unlock, open the long FAKE letter, ask for a summary. Note the time to the answer. Lock.
   In `%LOCALAPPDATA%\mycarlos…\models\prefix-cache` one `.mpc` file now exists.
2. `icacls` on that folder and file: only the user (and no `S-1-15-2-1` / AppContainer entry); not inherited
   from `models\`.
3. Unlock, ask for the same summary again. It must be **word for word** the first one, and noticeably faster
   to start (the first answer after unlock). Repeat with the French letter (a second file appears).
4. Change the vault password; unlock; summary again: still uses the file (fast), same words.
5. Edit one byte of the `.mpc` file (hex editor). Unlock, summary: same words, normal (slow) start, and the
   file is gone or replaced.
6. Copy the `.mpc` file to another vault's machine/profile (or reset the vault): it is not used and is deleted.
7. Remove the model in Preferences: the `prefix-cache` files for it are gone. Add it again: first summary is
   slow again (no file), then fast.
8. With Defender real-time protection on: steps 1 and 3 still work; no quarantine of `.mpc` files.
9. A standard (non-admin) Windows user: steps 1 and 3 work.
10. Uninstall with "delete app data": `models\prefix-cache` is gone.
Record for each: time to answer, whether words matched, and any file left behind.
