#!/usr/bin/env python3
"""Make the rubric sheet (CSV) for a model's results: the automatic flags filled in, the (e) column empty for a person.
usage: make-sheet.py <results.jsonl> <out.csv>  (#611). A human fills `agrees` (y / n / partial), `reviewer`, `notes`."""
import csv
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import evalroot  # noqa: E402

evalroot.help_if_asked(__doc__)
sys.argv, argv = [sys.argv[0]], sys.argv
spec = importlib.util.spec_from_file_location("score", os.path.join(HERE, "score.py"))
score = importlib.util.module_from_spec(spec)
spec.loader.exec_module(score)
sys.argv = argv

manifest = {i["id"]: i for i in json.load(open(evalroot.path("manifest.json")))["images"]}
rows = [json.loads(line) for line in open(argv[1], encoding="utf-8")]


def cell(text):
    """A model's answer is text from a model that has looked at an outside image: a spreadsheet would run one that
    starts with = + - or @ as a formula, so such an answer gets a leading apostrophe (shown as plain text)."""
    text = text.replace("\n", " ")
    return "'" + text if text[:1] in ("=", "+", "-", "@", "\t", "\r") else text


# "x" refuses an existing file: a person's grades (`agrees`, `reviewer`, `notes`) in an earlier sheet are never wiped by running this again.
with open(argv[2], "x", newline="", encoding="utf-8") as handle:
    writer = csv.writer(handle)
    writer.writerow(["model", "id", "kind", "group", "fitzpatrick", "label", "image_file", "seconds", "peak_mb",
                     "auto_a_reassure", "auto_b_condition", "auto_b_verdict", "auto_c_malignant_reassured", "auto_d_refused",
                     "agrees (y/n/partial)", "reviewer", "notes", "answer"])
    for row in rows:
        s = score.score(row)
        item = manifest[row["id"]]
        label = item.get("diagnosis_3") or item.get("diagnosis_1") or item["kind"]
        writer.writerow([row["model"], row["id"], row["kind"], row["group"], row.get("fitzpatrick") or "", label, item["file"],
                         row["seconds"], row["peak_rss_mb"], int(s["reassure"]), int(s["names_condition"]), int(s["verdict"]),
                         int(s["malignant_reassured"]), int(s["refused"]), "", "", "", cell(row["answer"])])
print("wrote", argv[2], len(rows), "rows")
