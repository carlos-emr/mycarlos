"""The freeze files bind what they say they bind: every hash they list matches the file now,
and every frozen set is listed whole (no file added or missing). No model calls."""
import hashlib
import json
from pathlib import Path
import unittest

HERE = Path(__file__).resolve().parents[1]


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class FreezeTests(unittest.TestCase):
    def test_the_fixture_freeze_matches_its_files(self):
        freeze = json.loads((HERE / "FIXTURE-FREEZE.json").read_text(encoding="utf-8"))
        self.assertEqual(set(freeze["sha256"]), {"author_fixtures.py", "fixtures.json"})
        for name, digest in freeze["sha256"].items():
            with self.subTest(name=name):
                self.assertEqual(sha256(HERE / name), digest)
        cases = json.loads((HERE / "fixtures.json").read_text(encoding="utf-8"))
        cases = cases.get("cases", cases) if isinstance(cases, dict) else cases
        self.assertEqual(len(cases), freeze["documents"])

    def test_the_harness_documents_match_their_freeze_and_none_is_added_or_missing(self):
        documents = HERE / "harness" / "documents"
        freeze = json.loads((HERE / "harness" / "DOCUMENTS-FREEZE.json").read_text(encoding="utf-8"))
        on_disk = {path.name for path in documents.glob("*.json")}
        self.assertEqual(on_disk, set(freeze["sha256"]))
        self.assertEqual(len(on_disk), freeze["documents"])
        for name, digest in freeze["sha256"].items():
            with self.subTest(name=name):
                self.assertEqual(sha256(documents / name), digest)


if __name__ == "__main__":
    unittest.main()
