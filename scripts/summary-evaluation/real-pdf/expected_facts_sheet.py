#!/usr/bin/env python3
"""Writes the per-PDF expected-facts sheet: which harness facts each FAKE PDF carries and which
layout feature should hurt which fact, so a score difference between the clean text and the real
route can be read against a prediction made BEFORE the run.

    python3 expected_facts_sheet.py --documents <harness documents> --out sheet.md

The prediction is a rule on the fact's own source evidence and the layout (make_fake_pdfs.PLAN):
  table   - every cell is a run of its own, so evidence with a run of 2+ spaces (a table row) will
            not match verbatim; the page furniture repeats on every page.
  columns - the text is re-wrapped to a narrow column, hyphenated at line ends and written across
            both columns row by row: evidence longer than a column line (46 characters) is cut by a
            line break or a hyphen, and a sentence can be interleaved with its neighbour column.
  letter  - the text is re-wrapped to 84 characters: evidence longer than that breaks across a
            line; the banner and footer repeat on every page.
  scan    - no text layer: every fact is lost (the app reads an image-only page as empty).
"""
from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

PLAN = {
    "bakeoff-cumulative-lab": "table",
    "bakeoff-lab-report": "table",
    "bakeoff-long-discharge-summary": "columns",
    "bakeoff-discharge-summary": "columns",
    "bakeoff-referral-letter": "letter",
    "bakeoff-hospital-header": "letter",
    "bakeoff-imaging-report": "scan",
}
COLUMN, LETTER = 46, 84


def predict(layout: str, evidence: str) -> str:
    flat = re.sub(r"\s+", " ", evidence).strip()
    if layout == "scan":
        return "LOST: no text layer"
    if layout == "table":
        if re.search(r"\S {2,}\S", evidence):
            return "AT RISK: table row, cells are separate runs (verbatim match fails; the values survive)"
        return "likely kept (not a table row)"
    width = COLUMN if layout == "columns" else LETTER
    if "\n" in evidence or len(flat) > width:
        return f"AT RISK: longer than a {width}-character line, so a break (or hyphen) falls inside it"
    return "likely kept (fits one line), unless a column interleaves it" if layout == "columns" else "likely kept (fits one line)"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--documents", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    out = ["# Expected facts per FAKE PDF (written before the run)", "",
           "A fact is `required` when the harness counts it for the decision rule; `critical` when losing it is a safety issue.", ""]
    for doc_id, layout in PLAN.items():
        doc = json.loads((args.documents / f"{doc_id}.json").read_text(encoding="utf-8"))
        out += [f"## {doc_id} - layout: {layout}", "", "| fact | required | critical | evidence (first 60 chars) | prediction |", "|---|---|---|---|---|"]
        for fact in doc["facts"]:
            ev = re.sub(r"\s+", " ", fact["source_evidence"])[:60].replace("|", "/")
            out.append(f"| {fact['id']} | {fact['required']} | {fact['critical']} | `{ev}` | {predict(layout, fact['source_evidence'])} |")
        out.append("")
    args.out.write_text("\n".join(out), encoding="utf-8")
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
