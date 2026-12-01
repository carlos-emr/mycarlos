#!/usr/bin/env python3
"""Reconstruct each local dependency from its pinned release plus reviewed patch."""
from pathlib import Path
import hashlib
import json
import subprocess
import tarfile
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
VENDOR = ROOT / "src-tauri" / "vendor"
# The local copies, in the order upstream.json lists them. Anything else is unreviewed.
REVIEWED = ["glib", "tauri-plugin-single-instance", "wry"]
# The platform verifier's Kotlin half is not a crate: it is a few files of the upstream repository at a commit,
# compiled into the app's Android trust plugin. Its provenance is its own manifest, checked the same way.
KOTLIN_NAME = "rustls-platform-verifier-android-kotlin"
# A name, not a path: VENDOR is read when the check runs, so a test can point it at a fake directory.
KOTLIN_MANIFEST = "android-kotlin-upstream.json"
KOTLIN_BASE = "https://raw.githubusercontent.com/rustls/rustls-platform-verifier/"


def verify_kotlin():
    entry = json.loads((VENDOR / KOTLIN_MANIFEST).read_text())
    revision = entry["upstreamRevision"]
    if entry["name"] != KOTLIN_NAME or not (len(revision) == 40 and all(c in "0123456789abcdef" for c in revision)):
        raise ValueError("Unexpected Kotlin vendor manifest")
    if entry["baseUrl"] != f"{KOTLIN_BASE}{revision}/":
        raise ValueError("Unexpected upstream location for the Kotlin component")
    with tempfile.TemporaryDirectory(prefix="mycarlos-vendor-kotlin-") as temporary:
        expected = Path(temporary)
        for relative, sha256 in entry["files"].items():
            if relative.startswith("/") or ".." in Path(relative).parts:
                raise ValueError(f"Unexpected upstream path: {relative}")
            with urllib.request.urlopen(entry["baseUrl"] + relative, timeout=60) as response:
                data = response.read()
            if hashlib.sha256(data).hexdigest() != sha256:
                raise ValueError(f"Upstream checksum mismatch: {relative}")
            target = expected / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        patch = VENDOR / f"{KOTLIN_NAME}.patch"
        subprocess.run(["git", "apply", "--check", str(patch)], cwd=expected, check=True)
        subprocess.run(["git", "apply", str(patch)], cwd=expected, check=True)
        original = file_contents(expected)
        actual = file_contents(VENDOR / KOTLIN_NAME)
        changed = sorted(key for key in original.keys() | actual.keys() if original.get(key) != actual.get(key))
        if changed:
            raise ValueError(f"Unreviewed changes in {KOTLIN_NAME}: {', '.join(changed)}")
        print(f"Verified {KOTLIN_NAME} {entry['version']}: {len(actual)} files match upstream plus patch")


def file_contents(directory):
    result = {}
    for path in directory.rglob("*"):
        if path.is_symlink():
            raise ValueError(f"Symlinks are not allowed in vendored source: {path}")
        if path.is_file():
            result[path.relative_to(directory).as_posix()] = path.read_bytes()
    return result


def verify():
    entries = json.loads((VENDOR / "upstream.json").read_text())
    if [entry["name"] for entry in entries] != REVIEWED:
        raise ValueError(f"The reviewed dependencies must be exactly {REVIEWED}, once each")
    # Anything else under vendor/ would be unreviewed source that no check covers.
    allowed = {"README.md", "upstream.json", KOTLIN_MANIFEST, KOTLIN_NAME, f"{KOTLIN_NAME}.patch"} | {
        item for entry in entries for item in (entry["name"], f"{entry['name']}.patch")
    }
    unexpected = sorted(path.name for path in VENDOR.iterdir()
                        if path.name not in allowed or path.is_symlink())
    if unexpected:
        raise ValueError(f"Unexpected entries in vendor/: {', '.join(unexpected)}")
    for entry in entries:
        name, version = entry["name"], entry["version"]
        with tempfile.TemporaryDirectory(prefix="mycarlos-vendor-") as temporary:
            temporary = Path(temporary)
            archive = temporary / "upstream.crate"
            url = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
            if entry["archiveUrl"] != url:
                raise ValueError("Unexpected upstream archive location")
            with urllib.request.urlopen(url, timeout=60) as response:
                archive.write_bytes(response.read())
            if hashlib.sha256(archive.read_bytes()).hexdigest() != entry["archiveSha256"]:
                raise ValueError(f"Upstream checksum mismatch: {name}")
            with tarfile.open(archive) as source:
                source.extractall(temporary, filter="data")
            expected = temporary / f"{name}-{version}"
            revision = json.loads((expected / ".cargo_vcs_info.json").read_text())["git"]["sha1"]
            if revision != entry["upstreamRevision"]:
                raise ValueError(f"Upstream revision mismatch: {name}")
            # Dependency snapshots do not need their own development lockfiles.
            for excluded in entry["excludedFiles"]:
                if excluded != "Cargo.lock":
                    raise ValueError(f"Unexpected excluded upstream file: {excluded}")
                (expected / excluded).unlink()
            subprocess.run(
                ["git", "apply", "--check", str(VENDOR / f"{name}.patch")],
                cwd=expected, check=True,
            )
            subprocess.run(
                ["git", "apply", str(VENDOR / f"{name}.patch")],
                cwd=expected, check=True,
            )
            original = file_contents(expected)
            actual = file_contents(VENDOR / name)
            changed = sorted(key for key in original.keys() | actual.keys()
                             if original.get(key) != actual.get(key))
            if changed:
                raise ValueError(f"Unreviewed changes in {name}: {', '.join(changed)}")
            print(f"Verified {name} {version}: {len(actual)} files match upstream plus patch")
    verify_kotlin()


if __name__ == "__main__":
    verify()
