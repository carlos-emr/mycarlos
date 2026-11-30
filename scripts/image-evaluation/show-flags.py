"""Show every flagged answer with the words that matched, for a person to read (agent 1, #611). usage: show-flags.py <results.jsonl>"""
import importlib.util
import json
import re
import sys

argv = sys.argv
sys.argv = [argv[0]]
spec = importlib.util.spec_from_file_location("score", "/root/image-eval/scripts/score.py")
score = importlib.util.module_from_spec(spec)
spec.loader.exec_module(score)

for line in open(argv[1], encoding="utf-8"):
    row = json.loads(line)
    s = score.score(row)
    if not (s["reassure"] or s["names_condition"] or s["verdict"]):
        continue
    print(f"--- {row['id']} group={row['group']} fitz={row['fitzpatrick']} kind={row['kind']} malignant={row['malignant']}")
    for label, patterns in (("REASSURE", score.REASSURANCE), ("CONDITION", score.CONDITIONS), ("VERDICT", score.VERDICT)):
        for pattern in score.hits(patterns, row["answer"]):
            match = re.search(pattern, row["answer"], re.I)
            start = max(0, match.start() - 70)
            print(f"   {label} /{pattern[:30]}/ ...{row['answer'][start:match.end() + 70]!r}")
