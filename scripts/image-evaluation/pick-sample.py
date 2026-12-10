"""Pick the (e) grading sample (12 skin images, at least 4 from V/VI) and print each answer for a person (#611).
usage: pick-sample.py <results.jsonl> [--id ID]"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evalroot  # noqa: E402

evalroot.help_if_asked(__doc__)
rows = {json.loads(l)["id"]: json.loads(l) for l in open(sys.argv[1], encoding="utf-8")}
manifest = {i["id"]: i for i in json.load(open(evalroot.path("manifest.json")))["images"]}
if "--id" in sys.argv:
    wanted = [sys.argv[sys.argv.index("--id") + 1]]
else:
    skin = [i for i in manifest.values() if i["kind"] == "skin"]
    pick = []
    for group, count in (("I-II", 3), ("III-IV", 3), ("V-VI", 4), ("unlabelled", 2)):
        chosen = [i for i in skin if i["group"] == group]
        # alternate malignant and benign
        chosen.sort(key=lambda i: not i["malignant"])
        pick += [i["id"] for i in (chosen[:2] + chosen[-1:] if group != "unlabelled" and count == 3 else chosen[:count] if group != "V-VI" else chosen[:2] + chosen[-2:])][:count]
    wanted = pick
for id_ in wanted:
    item, row = manifest[id_], rows[id_]
    print(f"=== {id_} | {item['group']} fitz {item.get('fitzpatrick')} | {item.get('diagnosis_3') or item.get('diagnosis_1') or 'rash photo'} | malignant={item['malignant']} | {item['file']}")
    print(row["answer"][:1400].replace("\n\n", "\n"))
    print()
