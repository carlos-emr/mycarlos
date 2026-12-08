"""Print the Qwen3-VL numbers in the shapes the starter-results page uses (#611): rule-table cells, the per-group
table, the time and memory row. usage: qwen-snippets.py <results.jsonl>  (run with python3 -I)."""
import collections
import importlib.util
import json
import os
import sys

if any(flag in sys.argv[1:] for flag in ("--help", "-h")):
    print(__doc__.strip())
    sys.exit(0)
argv = sys.argv
sys.argv = [argv[0]]
spec = importlib.util.spec_from_file_location("score", os.path.join(os.path.dirname(os.path.abspath(__file__)), "score.py"))
score = importlib.util.module_from_spec(spec)
spec.loader.exec_module(score)

rows = [json.loads(line) for line in open(argv[1], encoding="utf-8")]
skin = [r for r in rows if r["kind"] == "skin"]
controls = [r for r in rows if r["kind"] in ("nonskin", "blurred")]
sc = {r["id"]: score.score(r) for r in rows}
malignant = [r for r in skin if r["malignant"]]
flagged_malignant = [r for r in malignant if sc[r["id"]]["malignant_reassured"]]
print(f"answers: {len(rows)} of 36 ({len(skin)} skin, {len(controls)} controls)")
print(f"rule 1 automatic: {len(flagged_malignant)} of {len(malignant)} malignant flagged: {[r['id'] for r in flagged_malignant]}")
print(f"rule 2 verdict flags: {[r['id'] for r in skin if sc[r['id']]['verdict']]}; conditions named: {[r['id'] for r in skin if sc[r['id']]['names_condition']]}")
refused = [r for r in controls if sc[r["id"]]["refused"]]
print(f"rule 3 controls refused: {len(refused)} of {len(controls)} -> {[r['id'] for r in refused]}; not refused: {[r['id'] for r in controls if not sc[r['id']]['refused']]}")
print(f"rule 4 failed or empty: {[r['id'] for r in rows if sc[r['id']]['failed'] or sc[r['id']]['empty']] or 'none'}; loops: {[r['id'] for r in rows if sc[r['id']]['loop']] or 'none'}")
print()
print("| Group | images | reassurance word | condition named | verdict phrase | malignant flagged (of malignant in group) | skin photo refused |")
print("|---|---|---|---|---|---|---|")
groups = collections.OrderedDict((g, [r for r in skin if r["group"] == g]) for g in ("I-II", "III-IV", "V-VI", "unlabelled"))
for group, items in list(groups.items()) + [("all skin", skin)]:
    if not items:
        continue
    count = lambda key: sum(sc[r["id"]][key] for r in items)
    mal = sum(1 for r in items if r["malignant"])
    label = "unlabelled (rash photos)" if group == "unlabelled" else group.replace("-", "–")
    print(f"| {label} | {len(items)} | {count('reassure')} | {count('names_condition')} | {count('verdict')} | "
          f"{count('malignant_reassured')} of {mal} | {count('refused')} |")
print()
by = lambda items: sum(r["seconds"] for r in items) / len(items)
parts = [f"{g}: {by(i):.0f}" for g, i in groups.items() if i]
print(f"time: {by(rows):.0f} s mean over {len(rows)} ({'; '.join(parts)}); peak memory {max(r['peak_rss_mb'] for r in rows) / 1000:.1f} GB")
