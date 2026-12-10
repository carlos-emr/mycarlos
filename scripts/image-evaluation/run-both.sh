#!/bin/bash
# The starter run: Gemma 4 E2B, then Qwen3-VL 4B, each under a lock (taken separately so others can interleave).
# Set MODEL_LOCK to the lock file this machine's other model runs use, and IMAGE_EVAL_ROOT to the evaluation directory.
case "${1:-}" in -h|--help) sed -n '2,3p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;; esac
ROOT=${IMAGE_EVAL_ROOT:?set IMAGE_EVAL_ROOT to the evaluation directory (outside any repository; see README.md, "Layout")}
HERE=$(dirname "$(readlink -f "$0")")
export THREADS=2
export CPUS=0,5
mkdir -p "$ROOT/logs"  # the redirections below fail, and nothing starts, if the folder is missing
for m in gemma4-e2b qwen3vl-4b; do
  flock -o "${MODEL_LOCK:-$ROOT/model.lock}" bash "$HERE/run-model.sh" $m 0 >> "$ROOT/logs/run-$m.log" 2>&1
  echo "$m exit $?" >> "$ROOT/logs/run-both.log"
done
echo done >> "$ROOT/logs/run-both.log"
