#!/usr/bin/env python3
"""Audit upstream identities too: local patches must not hide future advisories."""
from pathlib import Path
import json
import os
import re
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]

# The only advisory this gate ignores, and why (DEPENDENCY_REVIEW.md, "Reviewed advisory: RUSTSEC-2026-0620").
# curve25519-dalek's AVX-512 backend bug is reachable only on a nightly build (4.0.0 to 4.1.3 select that backend at
# run time only on nightly, with avx512ifma and avx512vl) or by forcing a backend through a cfg flag. myCarlos builds on
# the pinned stable Rust and sets no backend. The only patched release (5.1.0) needs a dalek major bump: ed25519-dalek
# and x25519-dalek releases built on curve25519-dalek 5.1 or later, which this lock does not use. Remove this ignore
# when the dalek 5.x line is adopted.
IGNORED_ADVISORIES = ("RUSTSEC-2026-0620",)


def main():
    entries = json.loads((ROOT / "src-tauri/vendor/upstream.json").read_text())
    lock = (ROOT / "src-tauri/Cargo.lock").read_text()
    packages = tomllib.loads(lock)["package"]
    reviewed = {"glib": "0.18.5", "tauri-plugin-single-instance": "2.4.0", "wry": "0.55.1"}
    if [e["name"] for e in entries] != list(reviewed) or {e["name"]: e["version"] for e in entries} != reviewed:
        raise ValueError("Each reviewed native dependency must be present exactly once, in order")
    for entry in entries:
        name, version = entry["name"], entry["version"]
        candidates = [p for p in packages if p["name"] == name]
        if len(candidates) != 1 or candidates[0]["version"] != version or "source" in candidates[0]:
            raise ValueError(f"Expected exactly one patched {name} {version}")
        pattern = rf'(\[\[package\]\]\nname = "{re.escape(name)}"\nversion = "{re.escape(version)}"\n)'
        identity = ('source = "registry+https://github.com/rust-lang/crates.io-index"\n'
                    f'checksum = "{entry["archiveSha256"]}"\n')
        lock, count = re.subn(pattern, lambda match: match[1] + identity, lock)
        if count != 1:
            raise ValueError(f"Could not restore upstream audit identity: {name}")
    # Keep the full report, including glib's known warning. Source reconstruction
    # and optimized regression tests separately establish the two-line backport.
    with tempfile.TemporaryDirectory(prefix="mycarlos-audit-") as directory:
        audit_lock = Path(directory) / "Cargo.lock"
        audit_lock.write_text(lock)
        ignores = [argument for advisory in IGNORED_ADVISORIES for argument in ("--ignore", advisory)]
        subprocess.run([os.environ.get("CARGO", "cargo"), "audit", "--file", str(audit_lock), *ignores], check=True)


if __name__ == "__main__":
    main()
