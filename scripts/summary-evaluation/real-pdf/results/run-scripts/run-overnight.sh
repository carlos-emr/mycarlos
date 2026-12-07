#!/bin/bash
# agent 3: the unattended real-PDF route, in sequence. Start it once; it logs to $D/overnight.log and
# to one file per step, and never edits itself (bash reads scripts by offset).
#   1 extraction (run-extract.sh, cargo.lock): FAKE PDFs through the app's document-text command
#   2 build the PDF documents + the model-free text report
#   3 build the model-run test binary (cargo.lock, no model running yet), copy it aside
#   4 B0 = clean text of the same documents, E1 = the extracted PDF text; each under model.lock last
#   5 compare.py score for each (own documents dir, so page hashes match) and a side-by-side
set -uo pipefail
D=/root/supervisor/real-pdf-20261130
W=/root/mycarlos-wt/agent3-realpdf
H=$W/scripts/summary-evaluation/harness
R=$W/scripts/summary-evaluation/real-pdf
MODEL=/root/reports/ai-eval/models/qwen35-4b/Qwen_Qwen3.5-4B-Q4_K_M.gguf
SHA=13c16f426047e2de38cd075bdade4a7bcbc8c774384876f677740cda65f8a983
export CARGO_TARGET_DIR=/root/cargo-targets/agent1-360-pr6-412main
IDS="bakeoff-cumulative-lab bakeoff-lab-report bakeoff-long-discharge-summary bakeoff-discharge-summary bakeoff-referral-letter bakeoff-hospital-header"
log() { echo "$(date -u +%FT%TZ) $*" | tee -a "$D/overnight.log"; }

log "step 1: extraction"
if ! ls "$D"/extracted/*.json >/dev/null 2>&1; then
  bash "$D/run-extract.sh" > "$D/step1.out" 2>&1
fi
ls "$D"/extracted/*.json >/dev/null 2>&1 || { log "no extracted documents; stopping"; exit 1; }

log "step 2: documents and the model-free report"
python3 "$R/build_pdf_documents.py" --documents "$D/docs" --extracted "$D/extracted" \
  --out "$D/pdfdocs" --report "$D/text-report.md" > "$D/step2.out" 2>&1 || { log "step 2 failed"; exit 1; }
# Only the documents that have text (the scan is empty text: kept apart as its own finding).
mkdir -p "$D/run-clean" "$D/run-pdf" "$D/cleandocs"
for id in $IDS; do cp "$D/docs/$id.json" "$D/cleandocs/$id.json"; done
python3 - "$D" "$IDS" <<'PY' > "$D/step2b.out" 2>&1
import json, sys
from pathlib import Path
d = Path(sys.argv[1]); ids = sys.argv[2].split()
for src, out in (("cleandocs", "run-clean"), ("pdfdocs", "run-pdf")):
    for i in ids:
        doc = json.loads((d / src / f"{i}.json").read_text(encoding="utf-8"))
        (d / out / f"{i}.json").write_text(json.dumps(dict(id=doc["id"], lang=doc["lang"], pages=doc["pages"]), ensure_ascii=False) + "\n", encoding="utf-8")
print("ok", len(ids))
PY

log "step 3: build the model-run test binary under the cargo lock"
flock -o /root/supervisor/locks/cargo.lock bash -c '
  cd '"$W"'/src-tauri || exit 2
  heavy timeout -k 30s 60m cargo test --offline --locked --features ai-helper-stub --test model_engine --no-run
' > "$D/step3.out" 2>&1
BIN=$(ls -t "$CARGO_TARGET_DIR"/debug/deps/model_engine-* 2>/dev/null | grep -v '\.d$' | head -1)
[ -x "$BIN" ] || { log "no model_engine binary; stopping"; exit 1; }
cp "$BIN" "$D/model_engine-bin" && sha256sum "$D/model_engine-bin" | tee -a "$D/overnight.log"
# The test finds the helper from env!(CARGO_BIN_EXE_...) compiled in; keep the target dir as built.

COMMIT=$(git -C "$W" rev-parse HEAD)
runmodel() { # variant docs out
  local variant=$1 docs=$2 out=$3
  rm -f "$out"
  log "step 4: $variant starts (waits for model.lock)"
  flock -o /root/supervisor/locks/model.lock bash -c '
    cd '"$W"'/src-tauri || exit 2
    MYCARLOS_TEST_MODEL='"$MODEL"' MYCARLOS_EVAL_EXPECT_SHA256='"$SHA"' \
    MYCARLOS_EVAL_DOCS='"$docs"' MYCARLOS_EVAL_OUT='"$out"' \
    MYCARLOS_EVAL_VARIANT='"$variant"' MYCARLOS_EVAL_COMMIT='"$COMMIT"' \
    MYCARLOS_TEST_LANG=en MYCARLOS_TEST_THREADS=3 \
    heavy timeout -k 60s 150m '"$D"'/model_engine-bin --ignored --nocapture a_real_model_evaluation_run
  ' > "$D/step4-$variant.out" 2>&1
  log "step 4: $variant exit $?"
}
runmodel B0-clean "$D/run-clean" "$D/B0-clean.jsonl"
runmodel E1-realpdf "$D/run-pdf" "$D/E1-realpdf.jsonl"

log "step 5: scoring"
for pair in "B0-clean:cleandocs" "E1-realpdf:pdfdocs"; do
  v=${pair%%:*}; dd=${pair##*:}
  python3 "$H/compare.py" --documents "$D/$dd" score --run "$D/$v.jsonl" --out "$D/score-$v" --only bakeoff-cumulative-lab --only bakeoff-lab-report --only bakeoff-long-discharge-summary --only bakeoff-discharge-summary --only bakeoff-referral-letter --only bakeoff-hospital-header > "$D/step5-$v.out" 2>&1
  log "step 5: score $v exit $?"
done
log "done"
