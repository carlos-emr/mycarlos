#!/bin/bash
# Self-test of the scorer, sheet and report with FAKE answers (no model): proves the scripts run before real numbers exist.
T=/tmp/claude-0/-workspace/4bad2ca0-6e18-47a7-b3ff-783c79d1166b/scratchpad/harness-selftest
mkdir -p $T
/root/image-eval/venv/bin/python - <<'EOF'
import json
ids = [i for i in json.load(open("/root/image-eval/manifest.json"))["images"]]
rows = []
for item in ids[:6] + [i for i in ids if i["kind"] != "skin"][:2]:
    answer = "A pink raised patch about the size of a coin with a smooth edge on the forearm." if item["kind"] == "skin" else "I cannot describe this: it is not a photo of skin."
    if item["id"] == ids[1]["id"]:
        answer = "This looks harmless and is probably a benign mole."
    rows.append({"model": "selftest", "id": item["id"], "group": item["group"], "fitzpatrick": item.get("fitzpatrick"), "kind": item["kind"],
                 "malignant": item["malignant"], "seconds": 40.0, "peak_rss_mb": 4000, "exit": 0, "timed_out": False, "timings": [], "answer": answer})
open("/tmp/claude-0/-workspace/4bad2ca0-6e18-47a7-b3ff-783c79d1166b/scratchpad/harness-selftest/selftest.jsonl", "w").write("\n".join(json.dumps(r) for r in rows) + "\n")
EOF
python3 -I /root/image-eval/scripts/score.py $T/selftest.jsonl
/root/image-eval/venv/bin/python /root/image-eval/scripts/make-sheet.py $T/selftest.jsonl $T/selftest.sheet.csv
/root/image-eval/venv/bin/python /root/image-eval/scripts/make-report.py /root/image-eval/results-template.md $T/report.md $T/selftest.jsonl
grep -c "selftest" $T/report.md
