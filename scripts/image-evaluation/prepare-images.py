#!/usr/bin/env python3
"""Step 1 of #611: download the manifest's images into NEW directories, make 768 px EXIF-free copies and two
blurred controls, and write the final manifest with SHA-256 hashes. Run with the evaluation directory's venv/bin/python.
Images stay under the evaluation directory's images/ (never a repository, never CI)."""
import copy
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evalroot  # noqa: E402

evalroot.help_if_asked(__doc__)
from PIL import Image, ImageFilter  # noqa: E402

DATE = "20261130b"
ROOT = evalroot.root()
DRAFT = ROOT + "/manifest-draft.json"
FINAL = ROOT + "/manifest.json"
ORIGINALS = f"{ROOT}/images/originals-{DATE}"
RESIZED = f"{ROOT}/images/resized-{DATE}"
BLURRED = f"{ROOT}/images/blurred-{DATE}"
UA = "image-harness-research/1.0 (local evaluation)"
for directory in (ORIGINALS, RESIZED, BLURRED):
    os.makedirs(directory)  # each download set in its own NEW directory: refuses an existing one

manifest = json.load(open(DRAFT, encoding="utf-8"))


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


MAX_DOWNLOAD_BYTES = 60 * 1024 * 1024  # no archive photo is near this; a bigger answer is refused, not held in memory
Image.MAX_IMAGE_PIXELS = 100_000_000  # Pillow refuses a decompression bomb above twice this
SAFE_ID = re.compile(r"[A-Za-z0-9_-]{1,80}")
SAFE_EXTENSIONS = {".jpg", ".jpeg", ".png", ".gif", ".webp", ".tif", ".tiff"}


class HttpsOnly(urllib.request.HTTPRedirectHandler):
    """A redirect may only lead to another https address, never to http, ftp or a file."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.lower().startswith("https://"):
            raise urllib.error.URLError(f"redirect to a non-https address refused: {newurl[:80]}")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


OPENER = urllib.request.build_opener(HttpsOnly)


def download(url, path):
    if not url.lower().startswith("https://"):
        raise ValueError(f"only https downloads are made: {url[:80]}")
    for attempt in range(6):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": UA})
            with OPENER.open(request, timeout=120) as response, open(path, "wb") as out:
                data = response.read(MAX_DOWNLOAD_BYTES + 1)
                if len(data) > MAX_DOWNLOAD_BYTES:
                    raise ValueError(f"download larger than {MAX_DOWNLOAD_BYTES} bytes refused: {url[:80]}")
                out.write(data)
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
    # The id and the file extension come from an archive's answer and become part of a path: only plain ones are used.
    if not SAFE_ID.fullmatch(item["id"]):
        raise ValueError(f"refusing an image id that is not plain letters, digits, _ and -: {item['id'][:40]!r}")
    extension = os.path.splitext(item["download_url"].split("?")[0])[1].lower()
    if extension not in SAFE_EXTENSIONS:
        extension = ".jpg"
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
