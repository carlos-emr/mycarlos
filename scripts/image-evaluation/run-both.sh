#!/bin/bash
# The starter run: Gemma 4 E2B, then Qwen3-VL 4B, each under a lock (taken separately so others can interleave).
# Set MODEL_LOCK to the lock file this machine's other model runs use.
export THREADS=2
export CPUS=0,5
mkdir -p /root/image-eval/logs  # the redirections below fail, and nothing starts, if the folder is missing
for m in gemma4-e2b qwen3vl-4b; do
  flock -o "${MODEL_LOCK:-/root/image-eval/model.lock}" bash /root/image-eval/scripts/run-model.sh $m 0 >> /root/image-eval/logs/run-$m.log 2>&1
  echo "$m exit $?" >> /root/image-eval/logs/run-both.log
done
echo done >> /root/image-eval/logs/run-both.log
