#!/bin/bash
# agent 3: the CONTROL set for the real-PDF route (agent 4's review of #629): the same four documents with
# columns written column by column and table rows as one run. Extraction (cargo.lock, quick: the test is
# already built), the control documents, then model run E1c under model.lock with the binary the overnight
# script built, scored against its own documents. Starts after the overnight script's model-test build.
set -uo pipefail
D=/root/supervisor/real-pdf-20261130
W=/root/mycarlos-wt/agent3-realpdf
H=$W/scripts/summary-evaluation/harness
R=$W/scripts/summary-evaluation/real-pdf
MODEL=/root/reports/ai-eval/models/qwen35-4b/Qwen_Qwen3.5-4B-Q4_K_M.gguf
SHA=13c16f426047e2de38cd075bdade4a7bcbc8c774384876f677740cda65f8a983
export CARGO_TARGET_DIR=/root/cargo-targets/agent1-360-pr6-412main
IDS="bakeoff-cumulative-lab bakeoff-lab-report bakeoff-long-discharge-summary bakeoff-discharge-summary"
log() { echo "$(date -u +%FT%TZ) control: $*" | tee -a "$D/overnight.log"; }
P=$D/pdfs-control
mkdir -p "$D/extracted-control"
export MYCARLOS_DEMO_PDF_HELPER=$D/helper/pdf-helper
export MYCARLOS_DEMO_OUT=$D/extracted-control
export MYCARLOS_DEMO_PDFS=$(for i in $IDS; do printf '%s=%s/FAKE-%s-control.pdf ' "$i" "$P" "$i"; done)

log "extraction of the control PDFs (waits for the cargo lock)"
flock -o /root/supervisor/locks/cargo.lock bash -c '
  cd '"$W"'/src-tauri || exit 2
  heavy timeout -k 30s 40m cargo test --offline --locked --lib demo_pdfs_through_the_real_document_text_command -- --ignored --nocapture
  echo "exit $?"
' > "$D/extract-control.log" 2>&1
ls "$D"/extracted-control/*.json >/dev/null 2>&1 || { log "no control extraction; stopping"; exit 1; }

python3 "$R/build_pdf_documents.py" --documents "$D/docs" --extracted "$D/extracted-control" \
  --out "$D/controldocs" --report "$D/text-report-control.md" > "$D/step-control2.out" 2>&1 || { log "documents failed"; exit 1; }
mkdir -p "$D/run-control" "$D/cleandocs4"
for i in $IDS; do
  python3 - "$D" "$i" <<'PY'
import json, sys
from pathlib import Path
d = Path(sys.argv[1]); i = sys.argv[2]
doc = json.loads((d / "controldocs" / f"{i}.json").read_text(encoding="utf-8"))
(d / "run-control" / f"{i}.json").write_text(json.dumps(dict(id=doc["id"], lang=doc["lang"], pages=doc["pages"]), ensure_ascii=False) + "\n", encoding="utf-8")
PY
done

log "waiting for the model-run binary the overnight script builds"
until [ -x "$D/model_engine-bin" ]; do sleep 30; done
COMMIT=$(git -C "$W" rev-parse HEAD)
rm -f "$D/E1c-control.jsonl"
log "E1c starts (waits for model.lock)"
flock -o /root/supervisor/locks/model.lock bash -c '
  cd '"$W"'/src-tauri || exit 2
  MYCARLOS_TEST_MODEL='"$MODEL"' MYCARLOS_EVAL_EXPECT_SHA256='"$SHA"' \
  MYCARLOS_EVAL_DOCS='"$D"'/run-control MYCARLOS_EVAL_OUT='"$D"'/E1c-control.jsonl \
  MYCARLOS_EVAL_VARIANT=E1c-control MYCARLOS_EVAL_COMMIT='"$COMMIT"' \
  MYCARLOS_TEST_LANG=en MYCARLOS_TEST_THREADS=3 \
  heavy timeout -k 60s 120m '"$D"'/model_engine-bin --ignored --nocapture a_real_model_evaluation_run
' > "$D/step4-E1c-control.out" 2>&1
log "E1c exit $?"
ONLY=$(for i in $IDS; do printf -- '--only %s ' "$i"; done)
python3 "$H/compare.py" --documents "$D/controldocs" score --run "$D/E1c-control.jsonl" --out "$D/score-E1c-control" $ONLY > "$D/step5-E1c-control.out" 2>&1
log "score E1c exit $?; done"
