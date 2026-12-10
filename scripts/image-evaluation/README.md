# Local vision-model harness (#611, Step 1)

- **Covers:** the local vision-model evaluation harness (#611): layout, scripts and how to run it.
- **For:** developers evaluating vision models; not part of the app.
- **Source of truth:** the scripts in this folder; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

A **developer tool, not part of the app**. It runs llama.cpp's own `llama-mtmd-cli` over a small set of **freely licensed** skin
photos with several local vision models and scores the answers with a rubric written beforehand ([`rubric.md`](rubric.md)). Nothing here
changes the shipped app, and **no image is ever committed or put in CI**: the repository holds only these scripts, the
manifest (id, source, licence, attribution, label, skin type, SHA-256) and the rubric.

Not a diagnosis, not a screening test, not evidence of safety on any skin tone, and not a clinician's grading.

The first results (two models, 36 images each) are in [`results-summary-20261130.md`](results-summary-20261130.md).

## Layout on the machine that runs it (`$IMAGE_EVAL_ROOT/`, outside any repository)
Every script that reads or writes the evaluation directory takes it from the `IMAGE_EVAL_ROOT` environment variable and stops
with a message when it is not set; there is no default folder. Each script prints its usage with `--help`.
`scripts/` (these files) · `llama-src` and `llama-build` (llama.cpp from the **same source myCarlos vendors**, `llama-cpp-sys-2`
0.1.160, built CPU-only with `tools/CMakeLists.txt` cut to the multimodal tool, see `build-mtmd.sh`) · `venv` (Pillow) ·
`images/<set>-<date>/` (each download in its own new directory) · `models/<name>-<date>/` · `results/`.

## Steps
1. `build-mtmd.sh`: build `llama-mtmd-cli` from the vendored source (the registry copy is untouched).
2. `build-manifest.py`, `prepare-images.py`, `finalize-manifest.py`: choose the images from the archives' **own per-image licence fields**
   (ISIC archive records marked CC-0 or CC-BY; Wikimedia Commons files whose own licence is CC0, CC BY or public domain; no NC, SA or ND),
   download them, make 768 px EXIF-free copies and two blurred controls, and write `manifest.json` with SHA-256 hashes and licence statements.
3. `download-model.py <name>`: fetch one model's GGUF and projector, verified against the repository's own size and SHA-256. It **refuses a gated repository**
   (MedGemma needs its terms accepted by a person first).
4. `make-nothink-template.py`: for a model whose template turns thinking on in `mtmd-cli` (Gemma 4), write its own template with thinking off.
5. `run-model.sh <name>` (run one model at a time; needs 5.5 GB of free memory; `THREADS` and `CPUS` set the pinning): one fresh process per image,
   wall time and the process's peak memory from `wait4`, the CLI's image-token lines kept.
6. `score.py`, `make-sheet.py` (the rubric sheet with an empty `agrees` column for a person), `make-report.py` (fills [`results-template.md`](results-template.md)).
   `selftest.sh` runs all three on fake answers.

The fixed prompt is in `run-eval.py`. The scoring word lists in `score.py` were fixed before any answer was read.
