#!/bin/bash
# run-model.sh <model-name> [limit]: one model over the manifest, after a memory check (agent 1, #611). Hold model.lock outside.
# THREADS and CPUS may be set in the environment (default 3 threads on CPUs 0,4,5: threads must not outnumber the CPUs).
set -u
NAME=$1
LIMIT=${2:-0}
THREADS=${THREADS:-3}
CPUS=${CPUS:-0,4,5}
AVAIL=$(awk '/MemAvailable/ {print int($2/1024)}' /proc/meminfo)
echo "memory available: ${AVAIL} MB; threads $THREADS on CPUs $CPUS"
if [ "$AVAIL" -lt 5500 ]; then echo "STOP: less than 5.5 GB available; not starting the model"; exit 3; fi
DIR=$(ls -d /root/image-eval/models/${NAME}-20261130)
/root/image-eval/venv/bin/python /root/image-eval/scripts/run-eval.py "$DIR" /root/image-eval/results/${NAME}-20261130.jsonl --limit "$LIMIT" --threads "$THREADS" --cpus "$CPUS"
