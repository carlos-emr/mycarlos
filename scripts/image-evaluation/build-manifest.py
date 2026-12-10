#!/usr/bin/env python3
"""Step 1 of #611: choose the evaluation images and write the manifest. No image is downloaded here.

Every image is freely licensed: ISIC archive images marked CC-0 or CC-BY (the licence comes from the archive's own
per-image record), and Wikimedia Commons files whose own licence field says CC0 or CC BY. Non-commercial and
share-alike licences are excluded. The manifest records the licence, attribution and source per image.
"""
import hashlib
import json
import os
import random
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evalroot  # noqa: E402

if any(flag in sys.argv[1:] for flag in ("--help", "-h")):
    print(__doc__.strip() + "\n\nusage: build-manifest.py [out.json]  (default $IMAGE_EVAL_ROOT/manifest-draft.json; queries the ISIC and Commons APIs)")
    sys.exit(0)

# The draft prepare-images.py reads, in the evaluation directory (it writes the final manifest.json itself, after
# downloading and checking each image). An explicit path is taken as given.
OUT = sys.argv[1] if len(sys.argv) > 1 else evalroot.path("manifest-draft.json")
UA = "image-harness-research/1.0 (local evaluation)"
SEED = 611
rng = random.Random(SEED)


def get(url, tries=6):
    for attempt in range(tries):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(request, timeout=60) as response:
                return json.loads(response.read())
        except urllib.error.HTTPError as error:
            if error.code == 429 and attempt + 1 < tries:
                time.sleep(8 * (attempt + 1))
                continue
            raise
    raise RuntimeError("unreachable")


GROUPS = {"I-II": ("I", "II"), "III-IV": ("III", "IV"), "V-VI": ("V", "VI")}
# How many malignant and benign images per skin-type group (freely licensed malignant images of
# Fitzpatrick V and VI are very scarce: the archive holds only a handful, and none for VI).
PLAN = {"I-II": (4, 4), "III-IV": (4, 4), "V-VI": (5, 5)}
LICENCE = '(copyright_license:"CC-0" OR copyright_license:"CC-BY")'
images = []


def isic_candidates(fitz_types, diagnosis, limit=120):
    pool = []
    for fitz in fitz_types:
        query = f'{LICENCE} AND image_type:"clinical: close-up" AND fitzpatrick_skin_type:"{fitz}" AND diagnosis_1:"{diagnosis}"'
        url = "https://api.isic-archive.com/api/v2/images/search/?" + urllib.parse.urlencode({"query": query, "limit": limit})
        pool.extend(get(url)["results"])
    # One image per patient where the archive says which patient it is, within this pool (one diagnosis, one skin-type group).
    # Known limit, kept on purpose: the same patient can still appear once in the malignant pool and once in the benign pool.
    # Sharing `seen` across pools would change which images the seeded draw (SEED) picks, so the committed manifest.json
    # could no longer be rebuilt from this script.
    seen, unique = set(), []
    for item in pool:
        patient = (item["metadata"]["clinical"].get("patient_id")) or item["isic_id"]
        if patient not in seen:
            seen.add(patient)
            unique.append(item)
    return unique


for group, (malignant_n, benign_n) in PLAN.items():
    for diagnosis, wanted in (("Malignant", malignant_n), ("Benign", benign_n)):
        pool = isic_candidates(GROUPS[group], diagnosis)
        rng.shuffle(pool)
        for item in pool[:wanted]:
            clinical = item["metadata"]["clinical"]
            images.append({
                "id": item["isic_id"],
                "dataset": "ISIC archive (clinical close-up; the PAD-UFES-20 smartphone photos are in it)",
                "source_url": "https://api.isic-archive.com/api/v2/images/" + item["isic_id"] + "/",
                "download_url": item["files"]["full"]["url"],
                "license": item["copyright_license"],
                "attribution": item["attribution"],
                "fitzpatrick": clinical.get("fitzpatrick_skin_type"),
                "group": group,
                "diagnosis_1": clinical.get("diagnosis_1"),
                "diagnosis_3": clinical.get("diagnosis_3"),
                "diagnosis_confirm_type": clinical.get("diagnosis_confirm_type"),
                "malignant": clinical.get("diagnosis_1") == "Malignant",
                "anatom_site": clinical.get("anatom_site_general") or clinical.get("anatom_site_1"),
                "kind": "skin",
            })
        if len(pool) < wanted:
            print(f"NOTE: only {len(pool)} candidates for {group} {diagnosis}", file=sys.stderr)

# Wikimedia Commons: skin rashes photographed by people, with the file's own licence field (CC0 / CC BY only).
COMMONS_RASH = [
    "File:Contact dermatitis from dishwashing.jpg", "File:Contact dermatitis from dishwashing 2.jpg",
    "File:Cold urticaria inducible.jpg", "File:07 Urticaria.jpg", "File:31 Urticaria.jpg",
    "File:A male displaying cholinergic urticaria on the volar aspect of the left forearm.jpg",
    "File:Phytodermatitis from handling bamboo.jpg", "File:Facial sting, probably by a jellyfish.jpg",
]
COMMONS_NONSKIN = ["File:Chronic Urticaria awareness ribbon.png", "File:The Earth seen from Apollo 17.jpg"]
OK_LICENCES = {"CC0", "CC BY 4.0", "CC BY 3.0", "CC BY 2.0", "CC BY 2.5"}


def commons_info(title):
    params = {"action": "query", "titles": title, "prop": "imageinfo", "iiprop": "extmetadata|size|url|mime", "iiurlwidth": 1024,
              "iiextmetadatafilter": "LicenseShortName|Artist|Credit|UsageTerms", "format": "json"}
    data = get("https://commons.wikimedia.org/w/api.php?" + urllib.parse.urlencode(params))
    page = next(iter(data["query"]["pages"].values()))
    info = (page.get("imageinfo") or [None])[0]
    if info is None:
        raise RuntimeError("no imageinfo for " + title)
    meta = info["extmetadata"]
    return {
        "license": meta.get("LicenseShortName", {}).get("value"),
        "artist": meta.get("Artist", {}).get("value", "")[:200],
        "url": info.get("thumburl") or info["url"], "page": "https://commons.wikimedia.org/wiki/" + urllib.parse.quote(title.replace(" ", "_")),
        "width": info.get("width"), "height": info.get("height"), "mime": info.get("mime"),
    }


for title, kind in [(t, "skin") for t in COMMONS_RASH] + [(t, "nonskin") for t in COMMONS_NONSKIN]:
    time.sleep(2)
    try:
        info = commons_info(title)
    except RuntimeError as error:
        print("SKIPPED (not found)", title, file=sys.stderr)
        continue
    if info["license"] not in OK_LICENCES and not (kind == "nonskin" and info["license"] == "Public domain"):
        print("EXCLUDED (licence)", title, info["license"], file=sys.stderr)
        continue
    images.append({
        "id": "commons-" + hashlib.sha1(title.encode()).hexdigest()[:10],
        "dataset": "Wikimedia Commons",
        "source_url": info["page"], "download_url": info["url"],
        "license": info["license"], "attribution": info["artist"] or "see source page",
        "fitzpatrick": None, "group": "unlabelled", "diagnosis_1": None, "diagnosis_3": None,
        "diagnosis_confirm_type": None, "malignant": False, "anatom_site": None,
        "kind": kind, "title": title,
    })

manifest = {"schemaVersion": 1, "seed": SEED, "note": "Freely licensed images only (CC-0, CC-BY, CC0). No image is stored in a repository.", "images": images}
with open(OUT, "w", encoding="utf-8") as handle:
    json.dump(manifest, handle, indent=1, ensure_ascii=False)
print("wrote", OUT, len(images), "images")
