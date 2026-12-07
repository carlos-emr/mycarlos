# Results and run scripts of the first real-PDF route (30 Nov 2026)

- `expected-facts.md`: the predictions, written before the run.
- `text-report-interleaved.md`: the model-free report on the interleaved set; the control set's report and the model scores are added when scored.
- `manifest.json` / `manifest-control.json`: what `make_fake_pdfs.py` writes now. The normal set's PDFs that the first run used were made before the `/Info` title was added to the generator, so they are 144 bytes per file smaller than a regeneration; their text is identical (the title is metadata only).
- `run-scripts/`: the unattended scripts as run on the agent machine (host paths, `flock` locks and `heavy` are specific to it): extraction through the manual route, the overnight batch (extraction, documents, model-test build, B0 clean and E1 real-PDF runs, scoring) and the control set (E1c). They document the exact environment variables and order; adapt the paths to rerun.
