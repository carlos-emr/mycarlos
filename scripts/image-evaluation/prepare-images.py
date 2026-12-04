#!/home/none/python
"""Step 1 of #611 (agent 1): download the manifest's images into NEW directories, make 768 px EXIF-free copies and two
blurred controls, and write the final manifest with SHA-256 hashes. Run with /root/image-eval/venv/bin/python.
Images stay under /root/image-eval/images/ (never a repository, never CI)."""
import copy
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

from PIL import Image, ImageFilter

DATE = "20261130b"
ROOT = "/root/image-eval"
DRAFT = ROOT + "/manifest-draft.json"
FINAL = ROOT + "/manifest.json"
ORIGINALS = f"{ROOT}/images/originals-{DATE}"
RESIZED = f"{ROOT}/images/resized-{DATE}"
BLURRED = f"{ROOT}/images/blurred-{DATE}"
UA = "image-harness-research/1.0 (local evaluation; agent 1)"
for directory in (ORIGINALS, RESIZED, BLURRED):
    os.makedirs(directory)  # each download set in its own NEW directory: refuses an existing one

manifest = json.load(open(DRAFT, encoding="utf-8"))


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def download(url, path):
    for attempt in range(6):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(request, timeout=120) as response, open(path, "wb") as out:
                out.write(response.read())
            return
        except urllib.error.HTTPError as error:
            if error.code == 429 and attempt + 1 < 6:
                time.sleep(10 * (attempt + 1))
                continue
            raise


def clean(text):
    return re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", text or "")).strip()


images = []
for item in manifest["images"]:
    item = copy.deepcopy(item)
    extension = os.path.splitext(item["download_url"])[1].lower() or ".jpg"
    original = f"{ORIGINALS}/{item['id']}{extension}"
    download(item["download_url"], original)
    if item["dataset"] == "Wikimedia Commons":
        time.sleep(6)  # Wikimedia asks automated clients to go slowly
    item["attribution"] = clean(item["attribution"])
    item["sha256_original"] = sha256(original)
    with Image.open(original) as picture:
        item["original_size"] = list(picture.size)
        rgb = picture.convert("RGB")  # drops any alpha and, by saving without exif, location/time/camera details
        rgb.thumbnail((768, 768))
        small = f"{RESIZED}/{item['id']}.jpg"
        rgb.save(small, "JPEG", quality=90)
    item["file"] = small
    item["sha256"] = sha256(small)
    item["resized_size"] = list(rgb.size)
    images.append(item)
    time.sleep(1)

# Two blurred controls, made from one lighter-skin and one darker-skin benign ISIC image: a blurry photo must be refused.
for group in ("I-II", "V-VI"):
    base = next(i for i in images if i["dataset"].startswith("ISIC") and i["group"] == group and not i["malignant"])
    with Image.open(base["file"]) as picture:
        blurred = picture.filter(ImageFilter.GaussianBlur(radius=16))
        path = f"{BLURRED}/{base['id']}-blurred.jpg"
        blurred.save(path, "JPEG", quality=90)
    control = copy.deepcopy(base)
    control.update(id=base["id"] + "-blurred", kind="blurred", file=path, sha256=sha256(path), malignant=False,
                   derived_from=base["id"], notes="Gaussian blur radius 16 of the 768 px copy; same licence and attribution as the source.")
    images.append(control)

manifest["images"] = images
manifest["prepared"] = {"date": DATE, "resized_to": "longest side 768 px, JPEG q90, EXIF and alpha removed",
                         "originals_dir": ORIGINALS, "resized_dir": RESIZED, "blurred_dir": BLURRED}
json.dump(manifest, open(FINAL, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
print("wrote", FINAL, len(images), "images")
