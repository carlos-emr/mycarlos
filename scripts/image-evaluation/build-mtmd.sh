#!/bin/bash
# Second build attempt: the same vendored source in /root/image-eval/llama-src with tools/CMakeLists.txt cut to mtmd only.
# Stops at the first failing step: a failed configure or build must not be followed by a "success" from a later command.
set -euo pipefail
ROOT=/root/image-eval
LOG=$ROOT/logs/build-mtmd2.log
mkdir -p "$ROOT/logs"  # the log redirection below fails, and nothing starts, if the folder is missing
exec > "$LOG" 2>&1
date -u +"start %FT%TZ"
rm -f "$ROOT/llama-build/CMakeCache.txt"
cmake -S "$ROOT/llama-src" -B "$ROOT/llama-build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DLLAMA_BUILD_TOOLS=ON -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF \
  -DLLAMA_BUILD_APP=OFF -DLLAMA_CURL=OFF -DGGML_CUDA=OFF -DGGML_METAL=OFF -DGGML_VULKAN=OFF -DBUILD_SHARED_LIBS=OFF
echo "configure done"
nice -n 10 cmake --build "$ROOT/llama-build" --target llama-mtmd-cli -j3
echo "build done"
ls -l "$ROOT/llama-build/bin/llama-mtmd-cli"
# `head` closes the pipe early, so the CLI may exit with SIGPIPE: only the file check above decides success.
"$ROOT/llama-build/bin/llama-mtmd-cli" --version 2>&1 | head -5 || true
date -u +"end %FT%TZ"
