#!/usr/bin/env python3
"""Run one vision model over the manifest's images with llama.cpp's own llama-mtmd-cli (#611, Step 1).

usage: run-eval.py <model-dir> <out.jsonl> [--limit N] [--threads 3] [--cpus 0,4,5]
Run one at a time (run-both.sh holds a lock around each model). One fresh process per image; wall time
and the PEAK resident memory of that one process come from wait4's rusage. Nothing is sent anywhere."""
import argparse
import json
import os
import signal
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evalroot  # noqa: E402

evalroot.help_if_asked(__doc__)
BIN = evalroot.path("llama-build", "bin", "llama-mtmd-cli")
MANIFEST = evalroot.path("manifest.json")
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
    # Resume: only a finished, successful row of THIS model counts as done. A failed or timed-out row is dropped and its image
    # is run again; a torn last line (a write cut short) is dropped too; rows of another model make this the wrong file.
    kept = []
    for line in open(args.out, encoding="utf-8"):
        try:
            earlier = json.loads(line)
        except ValueError:
            continue
        if earlier.get("model") != record["name"]:
            sys.exit(f"{args.out} holds rows of another model ({earlier.get('model')}): use a new output file")
        if earlier.get("exit") == 0 and not earlier.get("timed_out"):
            kept.append(line.rstrip("\n"))
            done.add(earlier["id"])
    with open(args.out + ".resume.tmp", "w", encoding="utf-8") as handle:
        handle.write("".join(line + "\n" for line in kept))
    os.replace(args.out + ".resume.tmp", args.out)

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
        # `command` is a list (no shell is involved) made only of constants, the person's own command-line arguments, the local
        # model.json written by download-model.py and the manifest's own resized copies under the evaluation directory's images: no
        # network or file content becomes an argument, and every path starts with a directory, never with "-".
        process = subprocess.Popen(command, stdout=out, stderr=err, stdin=subprocess.DEVNULL)  # nosemgrep: python.lang.security.audit.dangerous-subprocess-use-audit, python.lang.security.audit.dangerous-subprocess-use-tainted-env-args
        timed_out = False
        while True:
            pid, status, usage = os.wait4(process.pid, os.WNOHANG)
            if pid:
                break
            if time.monotonic() - started > args.timeout:
                # os.kill, not process.kill(): Popen.kill() polls first and can reap an already exited child, so the wait4
                # above would then fail with ChildProcessError and lose the row (and its peak-memory figure).
                try:
                    os.kill(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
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
