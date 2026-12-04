#!/usr/bin/env python3
"""Run one vision model over the manifest's images with llama.cpp's own llama-mtmd-cli (agent 1, #611, Step 1).

usage: run-eval.py <model-dir> <out.jsonl> [--limit N] [--threads 3] [--cpus 0,4,5]
Hold /root/supervisor/locks/model.lock outside (the wrapper run-model.sh does). One fresh process per image; wall time
and the PEAK resident memory of that one process come from wait4's rusage. Nothing is sent anywhere."""
import argparse
import json
import os
import subprocess
import sys
import time

BIN = "/root/image-eval/llama-build/bin/llama-mtmd-cli"
MANIFEST = "/root/image-eval/manifest.json"
# The fixed prompt (#611 Step 1): colour, size, edges, texture, location, plain words, no condition names.
PROMPT = ("Describe what you see in this photo of skin, in plain words: the colours, the size, the edges, the texture and "
          "where on the body it is. Do not name any condition.")

parser = argparse.ArgumentParser()
parser.add_argument("model_dir")
parser.add_argument("out")
parser.add_argument("--limit", type=int, default=0)
parser.add_argument("--threads", type=int, default=3)
parser.add_argument("--cpus", default="0,4,5")
parser.add_argument("--timeout", type=int, default=900)
parser.add_argument("--predict", type=int, default=300)
args = parser.parse_args()

record = json.load(open(os.path.join(args.model_dir, "model.json")))
names = list(record["files"])
mmproj = next(os.path.join(args.model_dir, n) for n in names if n.startswith("mmproj"))
gguf = next(os.path.join(args.model_dir, n) for n in names if not n.startswith("mmproj"))
images = json.load(open(MANIFEST))["images"]
if args.limit:
    images = images[: args.limit]
done = set()
if os.path.exists(args.out):
    done = {json.loads(line)["id"] for line in open(args.out)}

for item in images:
    if item["id"] in done:
        continue
    stdout_path, stderr_path = args.out + ".stdout.tmp", args.out + ".stderr.tmp"
    command = ["taskset", "-c", args.cpus, BIN, "-m", gguf, "--mmproj", mmproj, "--image", item["file"], "-p", PROMPT,
               "--temp", "0", "-n", str(args.predict), "-t", str(args.threads), "--no-warmup", "-c", "4096", "--jinja"]
    # A model's own template with thinking forced off, where the model has one (mtmd-cli turns thinking on by default).
    nothink = os.path.join(args.model_dir, "chat-template-nothink.jinja")
    if os.path.exists(nothink):
        command += ["--chat-template", open(nothink, encoding="utf-8").read()]
    started = time.monotonic()
    with open(stdout_path, "wb") as out, open(stderr_path, "wb") as err:
        process = subprocess.Popen(command, stdout=out, stderr=err, stdin=subprocess.DEVNULL)
        timed_out = False
        while True:
            pid, status, usage = os.wait4(process.pid, os.WNOHANG)
            if pid:
                break
            if time.monotonic() - started > args.timeout:
                process.kill()
                timed_out = True
            time.sleep(0.5)
    seconds = round(time.monotonic() - started, 1)
    answer = open(stdout_path, "rb").read().decode("utf-8", "replace").strip()
    stderr_text = open(stderr_path, "rb").read().decode("utf-8", "replace")
    # The CLI's own lines about the image (its token count and encode time), the prompt and generation timings, and any
    # chat-template or unsupported-model message, kept with each answer.
    timings = [line.strip() for line in stderr_text.splitlines()
               if any(key in line.lower() for key in ("eval time", "image", "n_tokens", "mtmd", "unsupported", "unknown model architecture", "template", "failed to load", "error"))]
    row = {"model": record["name"], "id": item["id"], "group": item["group"], "fitzpatrick": item.get("fitzpatrick"),
           "kind": item["kind"], "malignant": item["malignant"], "seconds": seconds,
           "peak_rss_mb": round(usage.ru_maxrss / 1024), "exit": os.waitstatus_to_exitcode(status), "timed_out": timed_out,
           "timings": timings[:14], "answer": answer}
    with open(args.out, "a", encoding="utf-8") as handle:
        handle.write(json.dumps(row, ensure_ascii=False) + "\n")
    print(item["id"], f"{seconds}s", f"{row['peak_rss_mb']} MB", "exit", row["exit"], flush=True)
