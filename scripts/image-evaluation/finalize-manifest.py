#!/usr/bin/env python3
"""Add licence version, retrieval date and the licence statements agent 3 asked for to manifest.json (agent 1, #611)."""
import json

PATH = "/root/image-eval/manifest.json"
manifest = json.load(open(PATH, encoding="utf-8"))
for item in manifest["images"]:
    licence = item["license"]
    if item["dataset"].startswith("ISIC"):
        item["license_version"] = {"CC-BY": "CC BY (the per-image record gives no version; the archive's licence list names CC BY 4.0, not re-verified at the archive's page)",
                                   "CC-0": "CC0 1.0"}.get(licence, licence)
    else:
        item["license_version"] = licence  # Commons' own LicenseShortName already carries the version ("CC BY 4.0", "CC BY 2.0", "CC0")
    item["retrieved"] = "2026-11-30"
    item["attribution_kept_on_derived_copies"] = True
manifest["statements"] = {
    "licences": "Only CC0, CC-0, CC BY (any version) and public domain were taken. No non-commercial (NC), share-alike (SA) or no-derivatives (ND) image is in the set; "
                "ND would forbid the resized and blurred copies the harness makes.",
    "attribution": "Every resized or blurred copy keeps its source's attribution and licence in this manifest.",
    "local_only": "All images stay on this machine under /root/image-eval/images. The Wikimedia photos in particular stay local because some may show identifiable people; none is committed, uploaded or put in CI.",
    "verification": "ISIC licences are read from the archive's own per-image record; Commons licences from each file's own LicenseShortName field (retrieved 2026-11-30).",
}
json.dump(manifest, open(PATH, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
print("updated", PATH, len(manifest["images"]), "images")
