#!/usr/bin/env python3
"""Download one model's GGUF + mmproj from Hugging Face into a NEW directory and verify size and SHA-256 against the
repository's own listing (#611). Never touches a gated repository: it refuses one. usage: download-model.py <name>"""
import hashlib
import json
import os
import shutil
import sys
import urllib.request

MODELS = {
    "gemma4-e2b": ("ggml-org/gemma-4-E2B-it-GGUF", "gemma-4-E2B-it-Q4_0.gguf", "mmproj-gemma-4-E2B-it-Q8_0.gguf"),
    "qwen3vl-4b": ("Qwen/Qwen3-VL-4B-Instruct-GGUF", "Qwen3VL-4B-Instruct-Q4_K_M.gguf", "mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf"),
    "gemma3-4b": ("ggml-org/gemma-3-4b-it-GGUF", "gemma-3-4b-it-Q4_K_M.gguf", "mmproj-model-f16.gguf"),
    "gemma4-e4b": ("ggml-org/gemma-4-E4B-it-GGUF", "gemma-4-E4B-it-Q4_0.gguf", "mmproj-gemma-4-E4B-it-Q8_0.gguf"),
    "smolvlm2-2b": ("ggml-org/SmolVLM2-2.2B-Instruct-GGUF", "SmolVLM2-2.2B-Instruct-Q4_K_M.gguf", "mmproj-SmolVLM2-2.2B-Instruct-Q8_0.gguf"),
}
UA = "image-harness-research/1.0 (local evaluation)"
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evalroot  # noqa: E402

evalroot.help_if_asked(__doc__)
name = sys.argv[1]
repo, gguf, mmproj = MODELS[name]


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.loads(response.read())


info = get("https://huggingface.co/api/models/" + repo)
if info.get("gated") not in (False, None) or info.get("private"):
    raise SystemExit(f"REFUSED: {repo} is gated or private (gated={info.get('gated')}); not downloading.")
card = info.get("cardData") or {}
licence = card.get("license")
tree = {item["path"]: item for item in get(f"https://huggingface.co/api/models/{repo}/tree/main")}
directory = evalroot.path("models", f"{name}-20261130")
os.makedirs(directory)  # a NEW directory per download
need = sum((tree[f].get("lfs") or {}).get("size") or tree[f]["size"] for f in (gguf, mmproj))
free = shutil.disk_usage(evalroot.root()).free
print(f"{name}: licence={licence} repo={repo} need={need / 1e9:.2f} GB free={free / 1e9:.0f} GB")
if free < need * 2:
    raise SystemExit("not enough free disk")
record = {"name": name, "repo": repo, "license": licence, "files": {}}
for filename in (gguf, mmproj):
    item = tree[filename]
    lfs = item.get("lfs") or {}
    expected_sha, expected_size = lfs.get("oid"), lfs.get("size") or item["size"]
    path = f"{directory}/{filename}"
    digest = hashlib.sha256()
    request = urllib.request.Request(f"https://huggingface.co/{repo}/resolve/main/{filename}", headers={"User-Agent": UA})
    with urllib.request.urlopen(request, timeout=120) as response, open(path, "wb") as out:
        while True:
            block = response.read(1 << 20)
            if not block:
                break
            out.write(block)
            digest.update(block)
    size = os.path.getsize(path)
    ok = size == expected_size and (expected_sha is None or digest.hexdigest() == expected_sha)
    print(f"  {filename}: {size} bytes, sha256 {digest.hexdigest()[:16]}…, matches listing: {ok}")
    if not ok:
        raise SystemExit("verification failed for " + filename)
    record["files"][filename] = {"size": size, "sha256": digest.hexdigest(), "path": path}
json.dump(record, open(f"{directory}/model.json", "w"), indent=1)
print("done", directory)
