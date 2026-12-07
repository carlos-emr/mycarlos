#!/usr/bin/env python3
"""Builds the harness documents for the real-PDF route and reports, without a model, what the PDF
extractor did to each document's text.

    python3 build_pdf_documents.py --documents <harness documents> --extracted <dir of <id>.json>
                                   --out <pdf documents dir> [--report report.md]

`--extracted` is what the manual route (`demo_pdfs_through_the_real_document_text_command`) wrote:
the pages the app's document-text command read from each FAKE PDF. The output keeps every other
field of the harness document (facts, traps, source evidence), so `compare.py score --documents
<out>` scores a model run on the real extracted text against the same facts as the clean text.

The model-free report, per document: pages and characters (clean vs extracted); the share of
words that survive in order; the facts whose source evidence still occurs verbatim (the app's own
quote check is exact apart from whitespace); and the extracted text's repeated page furniture.
"""
from __future__ import annotations

import argparse
import difflib
import json
import re
from pathlib import Path


def squash(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip().lower()


def words(text: str) -> list[str]:
    return re.findall(r"[\w.%/:-]+", text.lower())


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--documents", required=True, type=Path)
    parser.add_argument("--extracted", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    rows = ["| document | pages (clean/PDF) | characters (clean/PDF) | words kept in order | facts with evidence verbatim (clean/PDF) | repeated page lines |", "|---|---|---|---|---|---|"]
    for path in sorted(args.extracted.glob("*.json")):
        got = json.loads(path.read_text(encoding="utf-8"))
        doc = json.loads((args.documents / f"{got['id']}.json").read_text(encoding="utf-8"))
        pages = [dict(index=i, text=p["text"]) for i, p in enumerate(got["pages"])]
        if not any(p["text"].strip() for p in pages):
            pages = [dict(index=0, text="")]
        out = dict(doc)
        out["pages"] = pages
        out["source"] = (doc.get("source", "") + " | real-PDF route (FAKE PDF through the app's document-text command)").strip(" |")
        (args.out / f"{doc['id']}.json").write_text(json.dumps(out, ensure_ascii=False) + "\n", encoding="utf-8")
        clean = "\n".join(p["text"] for p in doc["pages"])
        real = "\n".join(p["text"] for p in pages)
        cw, rw = words(clean), words(real)
        kept = sum(b.size for b in difflib.SequenceMatcher(None, cw, rw, autojunk=False).get_matching_blocks()) / max(1, len(cw))
        facts = doc.get("facts", [])
        def verbatim(text: str) -> int:
            blob = squash(text)
            return sum(squash(f["source_evidence"]) in blob for f in facts)
        lines = [l.strip() for l in real.split("\n") if l.strip()]
        repeated = sorted({l for l in lines if lines.count(l) > 1 and len(l) > 12})
        rows.append(
            f"| {doc['id']} | {len(doc['pages'])}/{len(pages)} | {len(clean)}/{len(real)} | {kept:.0%} | {verbatim(clean)}/{verbatim(real)} of {len(facts)} | {len(repeated)} |"
        )
    text = "\n".join(rows) + "\n"
    print(text)
    if args.report:
        args.report.write_text(text, encoding="utf-8")


if __name__ == "__main__":
    main()
