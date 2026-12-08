# Results of the first real-PDF route (30 Nov 2026)

- **Covers:** the files of the first real-PDF evaluation run, and how such a run is made.
- **For:** developers repeating it.
- **Source of truth:** the scripts in `scripts/summary-evaluation/` and the tests named in the steps; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

## The files here

- [`expected-facts.md`](expected-facts.md): the predictions, written before the run.
- [`text-report-interleaved.md`](text-report-interleaved.md): the model-free report on the interleaved set; the control set's report and the model scores are added when scored.
- [`text-report-control.md`](text-report-control.md): the model-free report on the control set.
- `model-runs/`: the score tables `compare.py` wrote for each model run:
  [B0](model-runs/compare-B0-clean.md) (clean text),
  [E1](model-runs/compare-E1-realpdf.md) (the extracted PDF text),
  [E1 on the four control documents](model-runs/compare-E1-realpdf-4docs.md) and
  [E1c](model-runs/compare-E1c-control.md) (the control set).
- [`carlos-pdfbox-numbers-report.md`](carlos-pdfbox-numbers-report.md): the same PDFs through CARLOS's PDFBox
  extraction and its numbers check, written by the manual CARLOS test kept here as
  `DocumentSummaryRealPdfRouteManualTest.java.txt` (model-free).
- `manifest.json` / `manifest-control.json`: what `make_fake_pdfs.py` writes now. The normal set's PDFs that the first run used were made before the `/Info` title was added to the generator, so they are 144 bytes per file smaller than a regeneration; their text is identical (the title is metadata only).

## How a run is made

The 30 November run followed these steps. `<run>` is any empty folder outside the repository, `<docs>` the
harness's documents folder ([`../../harness/HARNESS.md`](../../harness/HARNESS.md)), and `<model>` a GGUF file
with its SHA-256 `<sha>`. Commands run from the repository root unless a step says otherwise.

1. Make the FAKE PDFs; add `--control` for the control set (E1c), whose files are named `FAKE-<id>-control.pdf`:
   ```bash
   python3 scripts/summary-evaluation/real-pdf/make_fake_pdfs.py --documents <docs> --out <run>/pdfs
   ```
2. Extract their text through the app's own document-text command. `<app>` is a built myCarlos executable,
   used as the PDF helper. List one `id=path` pair per PDF:
   ```bash
   cd src-tauri
   MYCARLOS_DEMO_PDF_HELPER=<app> MYCARLOS_DEMO_OUT=<run>/extracted \
   MYCARLOS_DEMO_PDFS="bakeoff-lab-report=<run>/pdfs/FAKE-bakeoff-lab-report.pdf" \
     cargo test --locked --lib demo_pdfs_through_the_real_document_text_command -- --ignored --nocapture
   ```
3. Build the documents from the extracted text, with the model-free report:
   ```bash
   python3 scripts/summary-evaluation/real-pdf/build_pdf_documents.py --documents <docs> \
     --extracted <run>/extracted --out <run>/pdfdocs --report <run>/text-report.md
   ```
4. Give the model run only each document's `id`, `lang` and `pages` (one `<id>.json` per document in
   `<run>/run-pdf`). For B0, do the same from the clean documents in `<docs>`, into `<run>/run-clean`.
5. Run the model over each folder. The variables are described above `a_real_model_evaluation_run` in
   `src-tauri/tests/model_engine.rs`:
   ```bash
   cd src-tauri
   MYCARLOS_TEST_MODEL=<model> MYCARLOS_EVAL_EXPECT_SHA256=<sha> \
   MYCARLOS_EVAL_DOCS=<run>/run-pdf MYCARLOS_EVAL_OUT=<run>/E1-realpdf.jsonl \
   MYCARLOS_EVAL_VARIANT=E1-realpdf MYCARLOS_EVAL_COMMIT="$(git rev-parse HEAD)" \
   MYCARLOS_TEST_LANG=en MYCARLOS_TEST_THREADS=3 \
     cargo test --locked --features ai-helper-stub --test model_engine -- --ignored --nocapture a_real_model_evaluation_run
   ```
6. Score each run against the documents it was given, so that page hashes match (`--only <id>` once per
   document):
   ```bash
   python3 scripts/summary-evaluation/harness/compare.py --documents <run>/pdfdocs score \
     --run <run>/E1-realpdf.jsonl --out <run>/score-E1-realpdf --only bakeoff-lab-report
   ```

The scripts that ran these steps unattended on one machine are not kept: they named that machine's folders and
job locks. The steps, variables and order above are what they did.
