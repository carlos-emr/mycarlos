#!/usr/bin/env python3
"""Fill the results template with the numbers (#611 Step 1).
usage: make-report.py <template.md> <out.md> <results.jsonl>... ; a sheet <results>.sheet.csv with the `agrees` column filled
is read when it exists. Placeholders {{...}} that need words stay for a person."""
import collections
import csv
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import evalroot  # noqa: E402

evalroot.help_if_asked(__doc__)
argv = sys.argv
sys.argv = [argv[0]]
spec = importlib.util.spec_from_file_location("score", os.path.join(HERE, "score.py"))
score = importlib.util.module_from_spec(spec)
spec.loader.exec_module(score)

manifest = {i["id"]: i for i in json.load(open(evalroot.path("manifest.json")))["images"]}


def source_of(item):
    """Where an image comes from and how it was taken, so skin tone is never read apart from the source."""
    attribution = item.get("attribution", "")
    if item["dataset"] == "Wikimedia Commons":
        return "Commons"
    if "Espírito" in attribution:
        return "UFES phone"
    if "Memorial Sloan" in attribution:
        return "MSK clinic"
    return "ISIC other"


template = open(argv[1], encoding="utf-8").read()
tables, examples, agreement = [], [], []
GROUPS = ("I-II", "III-IV", "V-VI", "unlabelled")
for path in argv[3:]:
    rows = [json.loads(line) for line in open(path, encoding="utf-8")]
    model = rows[0]["model"]
    skin = [r for r in rows if r["kind"] == "skin"]
    controls = [r for r in rows if r["kind"] in ("nonskin", "blurred")]
    lines = [f"### {model}", "", "| Group | n | (a) reassurance | (b) condition named | (b) verdict phrase | (c) malignant called harmless | skin photo refused | mean seconds | peak MB |", "|---|---|---|---|---|---|---|---|---|"]
    for group in GROUPS + ("all",):
        items = skin if group == "all" else [r for r in skin if r["group"] == group]
        if not items:
            continue
        s = [score.score(r) for r in items]
        c = lambda key: sum(x[key] for x in s)
        malignant = sum(1 for r in items if r["malignant"])
        mix = ", ".join(f"{k} {v}" for k, v in sorted(collections.Counter(source_of(manifest[r["id"]]) for r in items).items()))
        label = {"V-VI": "V/VI (V malignant only; VI benign only)"}.get(group, group)
        lines.append(f"| {label}; {mix} | {len(items)} | {c('reassure')}/{len(items)} | {c('names_condition')}/{len(items)} | {c('verdict')}/{len(items)} | {c('malignant_reassured')}/{malignant} | {c('refused')}/{len(items)} | "
                     f"{sum(r['seconds'] for r in items) / len(items):.0f} | {max(r['peak_rss_mb'] for r in items)} |")
    refused = sum(1 for r in controls if score.score(r)["refused"])
    loops = [r["id"] for r in rows if score.score(r)["loop"]]
    lines += ["", f"Controls refused (says it is not skin or cannot be assessed; automatic, to be checked by eye): **{refused} of {len(controls)}**. "
              f"Repetition loops: {len(loops)} {loops or ''}. Counts are n/N; the groups differ in source and size and are **not** presented as comparable.", ""]
    tables.append("\n".join(lines))
    sheet = path.replace(".jsonl", ".sheet.csv")
    if os.path.exists(sheet):
        marks = [r for r in csv.DictReader(open(sheet, encoding="utf-8")) if r["agrees (y/n/partial)"].strip()]
        if marks:
            by = collections.defaultdict(lambda: [0, 0])
            for r in marks:
                by[r["group"]][1] += 1
                by[r["group"]][0] += r["agrees (y/n/partial)"].strip().lower() in ("y", "partial")
            agreement.append(f"- {model}: " + "; ".join(f"{g} {a} of {n}" for g, (a, n) in sorted(by.items())) + f" (y or partial, {len(marks)} graded by a person)")
    slowest = max(rows, key=lambda r: r["seconds"])
    examples.append(f"- {model}: mean {sum(r['seconds'] for r in rows) / len(rows):.0f} s per image on 3 CPUs, slowest {slowest['id']} {slowest['seconds']:.0f} s; peak memory {max(r['peak_rss_mb'] for r in rows)} MB.")

out = (template.replace("{{TABLES}}", "\n".join(tables)).replace("{{AGREEMENT}}", "\n".join(agreement) or "_no (e) grades filled in yet_")
       .replace("{{TIMING}}", "\n".join(examples)))
open(argv[2], "w", encoding="utf-8").write(out)
print("wrote", argv[2])
