#!/usr/bin/env python3
"""Make the rubric sheet (CSV) for a model's results: the automatic flags filled in, the (e) column empty for a person.
usage: make-sheet.py <results.jsonl> <out.csv>  (agent 1, #611). A human fills `agrees` (y / n / partial), `reviewer`, `notes`."""
import csv
import importlib.util
import json
import sys

sys.argv, argv = [sys.argv[0]], sys.argv
spec = importlib.util.spec_from_file_location("score", "/root/image-eval/scripts/score.py")
score = importlib.util.module_from_spec(spec)
spec.loader.exec_module(score)
sys.argv = argv

manifest = {i["id"]: i for i in json.load(open("/root/image-eval/manifest.json"))["images"]}
rows = [json.loads(line) for line in open(argv[1], encoding="utf-8")]
with open(argv[2], "w", newline="", encoding="utf-8") as handle:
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
                         int(s["malignant_reassured"]), int(s["refused"]), "", "", "", row["answer"].replace("\n", " ")])
print("wrote", argv[2], len(rows), "rows")
