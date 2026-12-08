#!/bin/bash
# agent 3: run the manual real-PDF route (extraction half) once, behind the cargo lock and heavy.
set -o pipefail
D=/root/supervisor/real-pdf-20261130
export MYCARLOS_DEMO_PDF_HELPER=$D/helper/pdf-helper
export MYCARLOS_DEMO_OUT=$D/extracted
P=$D/pdfs
export MYCARLOS_DEMO_PDFS="bakeoff-cumulative-lab=$P/FAKE-bakeoff-cumulative-lab.pdf bakeoff-lab-report=$P/FAKE-bakeoff-lab-report.pdf bakeoff-long-discharge-summary=$P/FAKE-bakeoff-long-discharge-summary.pdf bakeoff-discharge-summary=$P/FAKE-bakeoff-discharge-summary.pdf bakeoff-referral-letter=$P/FAKE-bakeoff-referral-letter.pdf bakeoff-hospital-header=$P/FAKE-bakeoff-hospital-header.pdf bakeoff-imaging-report=$P/FAKE-bakeoff-imaging-report.pdf"
export CARGO_TARGET_DIR=/root/cargo-targets/agent1-360-pr6-412main
echo "$(date -u +%FT%TZ) waiting for the cargo lock"
flock -o /root/supervisor/locks/cargo.lock bash -c '
  echo "$(date -u +%FT%TZ) cargo lock taken"
  cd /root/mycarlos-wt/agent3-realpdf/src-tauri || exit 2
  heavy timeout -k 30s 40m cargo test --offline --locked --lib demo_pdfs_through_the_real_document_text_command -- --ignored --nocapture
  echo "exit $?"
  echo "$(date -u +%FT%TZ) cargo lock released"
' > $D/extract.log 2>&1
tail -20 $D/extract.log
