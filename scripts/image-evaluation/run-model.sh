#!/bin/bash
# run-model.sh <model-name> [limit]: one model over the manifest, after a memory check (#611). Run one model at a time.
# THREADS and CPUS may be set in the environment (default 3 threads on CPUs 0,4,5: threads must not outnumber the CPUs).
# IMAGE_EVAL_ROOT names the evaluation directory (models/, results/, venv/ and manifest.json are read or written there).
set -u
case "${1:-}" in -h|--help|"") sed -n '2,4p' "$0" | sed 's/^# \{0,1\}//'; [ -n "${1:-}" ]; exit $? ;; esac
ROOT=${IMAGE_EVAL_ROOT:?set IMAGE_EVAL_ROOT to the evaluation directory (outside any repository; see README.md, "Layout")}
HERE=$(dirname "$(readlink -f "$0")")
NAME=$1
LIMIT=${2:-0}
THREADS=${THREADS:-3}
CPUS=${CPUS:-0,4,5}
AVAIL=$(awk '/MemAvailable/ {print int($2/1024)}' /proc/meminfo)
echo "memory available: ${AVAIL} MB; threads $THREADS on CPUs $CPUS"
if [ "$AVAIL" -lt 5500 ]; then echo "STOP: less than 5.5 GB available; not starting the model"; exit 3; fi
DIR=$(ls -d "$ROOT/models/${NAME}-20261130")
"$ROOT/venv/bin/python" "$HERE/run-eval.py" "$DIR" "$ROOT/results/${NAME}-20261130.jsonl" --limit "$LIMIT" --threads "$THREADS" --cpus "$CPUS"
