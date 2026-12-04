#!/bin/bash
# Second build attempt: the same vendored source in /root/image-eval/llama-src with tools/CMakeLists.txt cut to mtmd only.
set -u
ROOT=/root/image-eval
LOG=$ROOT/logs/build-mtmd2.log
exec > $LOG 2>&1
date -u +"start %FT%TZ"
rm -f $ROOT/llama-build/CMakeCache.txt
cmake -S $ROOT/llama-src -B $ROOT/llama-build -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DLLAMA_BUILD_TOOLS=ON -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF \
  -DLLAMA_BUILD_APP=OFF -DLLAMA_CURL=OFF -DGGML_CUDA=OFF -DGGML_METAL=OFF -DGGML_VULKAN=OFF -DBUILD_SHARED_LIBS=OFF
echo "configure exit $?"
nice -n 10 cmake --build $ROOT/llama-build --target llama-mtmd-cli -j3
echo "build exit $?"
ls -l $ROOT/llama-build/bin/llama-mtmd-cli
$ROOT/llama-build/bin/llama-mtmd-cli --version 2>&1 | head -5
date -u +"end %FT%TZ"
