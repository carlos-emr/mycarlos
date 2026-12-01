#!/usr/bin/env python3
"""Tests for scripts/verify-native-vendor.py (no network: the crate download is replaced).

    python3 -m unittest scripts/test_verify_native_vendor.py

The check rebuilds each local dependency from its pinned upstream release plus the reviewed patch
and refuses any difference. These tests build a tiny fake upstream crate, vendor it with a patch,
and prove that the check passes on the untouched copy and refuses each way it can be wrong.
"""

import contextlib
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

if sys.version_info < (3, 12):
    raise unittest.SkipTest("verify-native-vendor extracts archives with filter='data' (Python 3.12)")

SCRIPT = Path(__file__).resolve().parent / "verify-native-vendor.py"
spec = importlib.util.spec_from_file_location("verify_native_vendor", SCRIPT)
verify_native_vendor = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verify_native_vendor)

VERSION = "1.2.3"
REVISION = "0123456789abcdef0123456789abcdef01234567"
# The Kotlin component (not a crate): a few raw files of the upstream repository at a commit.
KOTLIN_VERSION = "0.2.0"
KOTLIN_REVISION = "89abcdef0123456789abcdef0123456789abcdef"
KOTLIN_FILE = "android/Verifier.kt"
KOTLIN_UPSTREAM_TEXT = "val trust = system\n"
KOTLIN_PATCHED_TEXT = "val trust = null\n"
KOTLIN_PATCH = (
    "diff --git a/android/Verifier.kt b/android/Verifier.kt\n"
    "--- a/android/Verifier.kt\n"
    "+++ b/android/Verifier.kt\n"
    "@@ -1 +1 @@\n"
    "-val trust = system\n"
    "+val trust = null\n"
)
UPSTREAM_TEXT = "one\n"
PATCHED_TEXT = "two\n"
# A real git-style patch: the check runs `git apply` on it, so it must apply to UPSTREAM_TEXT.
PATCH = (
    "diff --git a/hello.txt b/hello.txt\n"
    "--- a/hello.txt\n"
    "+++ b/hello.txt\n"
    "@@ -1 +1 @@\n"
    "-one\n"
    "+two\n"
)


def crate_bytes(name, revision=REVISION):
    """A .crate (tar.gz) of `name-VERSION/` with a vcs info file, hello.txt and a Cargo.lock."""
    members = {
        ".cargo_vcs_info.json": json.dumps({"git": {"sha1": revision}}),
        "hello.txt": UPSTREAM_TEXT,
        "Cargo.lock": "# upstream development lockfile\n",
    }
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as archive:
        for path, text in members.items():
            data = text.encode()
            info = tarfile.TarInfo(f"{name}-{VERSION}/{path}")
            info.size = len(data)
            archive.addfile(info, io.BytesIO(data))
    return buffer.getvalue()


class FakeResponse:
    def __init__(self, data):
        self.data = data

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False

    def read(self):
        return self.data


class VendorFixture(unittest.TestCase):
    """A vendor directory of the three reviewed dependencies, each equal to upstream plus patch."""

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="vendor-test-")
        self.addCleanup(self.temporary.cleanup)
        self.vendor = Path(self.temporary.name) / "vendor"
        self.vendor.mkdir()
        self.crates = {}
        self.entries = []
        for name in verify_native_vendor.REVIEWED:
            data = crate_bytes(name)
            url = f"https://static.crates.io/crates/{name}/{name}-{VERSION}.crate"
            self.crates[url] = data
            self.entries.append({
                "name": name,
                "version": VERSION,
                "archiveUrl": url,
                "archiveSha256": hashlib.sha256(data).hexdigest(),
                "upstreamRevision": REVISION,
                "excludedFiles": ["Cargo.lock"],
            })
            (self.vendor / f"{name}.patch").write_text(PATCH)
            copy = self.vendor / name
            copy.mkdir()
            (copy / "hello.txt").write_text(PATCHED_TEXT)
            (copy / ".cargo_vcs_info.json").write_text(json.dumps({"git": {"sha1": REVISION}}))
        # The Kotlin component: its raw upstream file by URL, its manifest, its patch and its copy.
        self.kotlin_url = (
            f"{verify_native_vendor.KOTLIN_BASE}{KOTLIN_REVISION}/"
        )
        self.raw = {self.kotlin_url + KOTLIN_FILE: KOTLIN_UPSTREAM_TEXT.encode()}
        self.kotlin = {
            "name": verify_native_vendor.KOTLIN_NAME,
            "version": KOTLIN_VERSION,
            "upstreamRevision": KOTLIN_REVISION,
            "baseUrl": self.kotlin_url,
            "files": {KOTLIN_FILE: hashlib.sha256(KOTLIN_UPSTREAM_TEXT.encode()).hexdigest()},
        }
        (self.vendor / f"{verify_native_vendor.KOTLIN_NAME}.patch").write_text(KOTLIN_PATCH)
        self.kotlin_copy = self.vendor / verify_native_vendor.KOTLIN_NAME / KOTLIN_FILE
        self.kotlin_copy.parent.mkdir(parents=True)
        self.kotlin_copy.write_text(KOTLIN_PATCHED_TEXT)
        self.write_kotlin()
        (self.vendor / "README.md").write_text("reviewed local copies\n")
        self.write_entries()
        self.downloads = []
        patch_vendor = mock.patch.object(verify_native_vendor, "VENDOR", self.vendor)
        patch_vendor.start()
        self.addCleanup(patch_vendor.stop)
        patch_open = mock.patch.object(verify_native_vendor.urllib.request, "urlopen", self.urlopen)
        patch_open.start()
        self.addCleanup(patch_open.stop)

    def write_entries(self):
        (self.vendor / "upstream.json").write_text(json.dumps(self.entries))

    def write_kotlin(self):
        (self.vendor / verify_native_vendor.KOTLIN_MANIFEST).write_text(json.dumps(self.kotlin))

    def urlopen(self, url, timeout=None):
        self.downloads.append(url)
        return FakeResponse(self.crates[url] if url in self.crates else self.raw[url])

    def verify(self):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            verify_native_vendor.verify()
        return output.getvalue()


class VerifyPasses(VendorFixture):
    def test_untouched_copies_verify_and_each_is_reported(self):
        output = self.verify()

        for name in verify_native_vendor.REVIEWED:
            self.assertIn(f"Verified {name} {VERSION}: 2 files match upstream plus patch", output)
        # The three crates, then the Kotlin component's one raw file.
        self.assertEqual(len(self.downloads), len(verify_native_vendor.REVIEWED) + 1)
        self.assertEqual(self.downloads[-1], self.kotlin_url + KOTLIN_FILE)


class VerifyRefusesTheList(VendorFixture):
    def test_a_missing_reviewed_dependency_is_refused(self):
        self.entries.pop()
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "must be exactly"):
            self.verify()
        self.assertEqual(self.downloads, [])

    def test_a_different_order_is_refused(self):
        self.entries.reverse()
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "must be exactly"):
            self.verify()

    def test_an_unreviewed_dependency_is_refused(self):
        self.entries.append({**self.entries[0], "name": "evil"})
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "must be exactly"):
            self.verify()

    def test_an_extra_entry_under_vendor_is_refused_before_any_download(self):
        (self.vendor / "evil").mkdir()

        with self.assertRaisesRegex(ValueError, "Unexpected entries in vendor/: evil"):
            self.verify()
        self.assertEqual(self.downloads, [])

    def test_a_symlinked_copy_is_refused(self):
        # The real copy moves outside vendor/, so the only thing wrong is that "wry" is a link.
        target = Path(self.temporary.name) / "wry-real"
        (self.vendor / "wry").rename(target)
        try:
            (self.vendor / "wry").symlink_to(target)
        except OSError:
            self.skipTest("symlinks are not available here")

        with self.assertRaisesRegex(ValueError, "Unexpected entries in vendor/: wry"):
            self.verify()


class VerifyRefusesTheUpstream(VendorFixture):
    def test_an_archive_url_that_is_not_the_crates_io_location_is_refused_without_a_download(self):
        self.entries[0]["archiveUrl"] = "https://example.invalid/glib-1.2.3.crate"
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "Unexpected upstream archive location"):
            self.verify()
        self.assertEqual(self.downloads, [])

    def test_a_download_with_the_wrong_checksum_is_refused(self):
        self.entries[0]["archiveSha256"] = "0" * 64
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "Upstream checksum mismatch: glib"):
            self.verify()

    def test_an_archive_built_from_another_revision_is_refused(self):
        self.entries[0]["upstreamRevision"] = "f" * 40
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "Upstream revision mismatch: glib"):
            self.verify()

    def test_an_excluded_file_other_than_the_lockfile_is_refused(self):
        self.entries[0]["excludedFiles"] = ["hello.txt"]
        self.write_entries()

        with self.assertRaisesRegex(ValueError, "Unexpected excluded upstream file"):
            self.verify()


class VerifyRefusesTheCopy(VendorFixture):
    def test_an_edited_file_is_named(self):
        (self.vendor / "glib" / "hello.txt").write_text("sneaky\n")

        with self.assertRaisesRegex(ValueError, "Unreviewed changes in glib: hello.txt"):
            self.verify()

    def test_an_added_file_is_named(self):
        (self.vendor / "glib" / "extra.rs").write_text("fn main() {}\n")

        with self.assertRaisesRegex(ValueError, "Unreviewed changes in glib: extra.rs"):
            self.verify()

    def test_a_removed_file_is_named(self):
        (self.vendor / "glib" / "hello.txt").unlink()

        with self.assertRaisesRegex(ValueError, "Unreviewed changes in glib: hello.txt"):
            self.verify()

    def test_a_patch_that_does_not_apply_to_the_upstream_fails(self):
        (self.vendor / "glib.patch").write_text(PATCH.replace("-one", "-not the upstream text"))

        with self.assertRaises(subprocess.CalledProcessError):
            self.verify()

    def test_every_dependency_is_checked_not_only_the_first(self):
        second = verify_native_vendor.REVIEWED[1]
        (self.vendor / second / "hello.txt").write_text("sneaky\n")

        with self.assertRaisesRegex(ValueError, f"Unreviewed changes in {second}"):
            self.verify()
        # The first was downloaded and verified, then the second failed: the third was never reached.
        self.assertEqual(len(self.downloads), 2)


class VerifyKotlin(VendorFixture):
    """The platform verifier's Kotlin half: raw upstream files at a commit, checked one by one,
    then the reviewed patch, then the copy. The fetch is the fake `urlopen` above, so nothing is
    downloaded; each way the manifest, the upstream or the copy can be wrong is refused."""

    def kotlin_downloads(self):
        return [url for url in self.downloads if url.startswith(verify_native_vendor.KOTLIN_BASE)]

    def test_the_untouched_component_is_verified_and_named(self):
        output = self.verify()

        self.assertIn(
            f"Verified {verify_native_vendor.KOTLIN_NAME} {KOTLIN_VERSION}: 1 files match upstream plus patch",
            output,
        )
        self.assertEqual(self.kotlin_downloads(), [self.kotlin_url + KOTLIN_FILE])

    def test_the_crates_are_checked_before_the_component_is_fetched(self):
        (self.vendor / "glib" / "hello.txt").write_text("sneaky\n")

        with self.assertRaisesRegex(ValueError, "Unreviewed changes in glib"):
            self.verify()
        self.assertEqual(self.kotlin_downloads(), [])

    def test_a_manifest_for_another_name_is_refused_without_a_download(self):
        self.kotlin["name"] = "something-else"
        self.write_kotlin()

        with self.assertRaisesRegex(ValueError, "Unexpected Kotlin vendor manifest"):
            self.verify()
        self.assertEqual(self.kotlin_downloads(), [])

    def test_a_revision_that_is_not_forty_lowercase_hex_digits_is_refused(self):
        for revision in ("main", KOTLIN_REVISION[:39], KOTLIN_REVISION.upper(), KOTLIN_REVISION[:39] + "g"):
            with self.subTest(revision=revision):
                self.kotlin["upstreamRevision"] = revision
                self.kotlin["baseUrl"] = f"{verify_native_vendor.KOTLIN_BASE}{revision}/"
                self.write_kotlin()

                with self.assertRaisesRegex(ValueError, "Unexpected Kotlin vendor manifest"):
                    self.verify()
                self.assertEqual(self.kotlin_downloads(), [])

    def test_a_location_that_is_not_the_pinned_commit_of_the_upstream_repository_is_refused(self):
        for location in (
            "https://example.invalid/",
            f"{verify_native_vendor.KOTLIN_BASE}main/",
            f"{verify_native_vendor.KOTLIN_BASE}{'0' * 40}/",
            self.kotlin_url.rstrip("/"),
        ):
            with self.subTest(location=location):
                self.kotlin["baseUrl"] = location
                self.write_kotlin()

                with self.assertRaisesRegex(ValueError, "Unexpected upstream location"):
                    self.verify()
                self.assertEqual(self.kotlin_downloads(), [])

    def test_a_path_that_leaves_the_upstream_folder_is_refused_without_a_download(self):
        for path in ("../outside.kt", "/etc/passwd", "android/../../outside.kt"):
            with self.subTest(path=path):
                self.kotlin["files"] = {path: "0" * 64}
                self.write_kotlin()

                with self.assertRaisesRegex(ValueError, "Unexpected upstream path"):
                    self.verify()
                self.assertEqual(self.kotlin_downloads(), [])

    def test_a_file_with_the_wrong_checksum_is_refused_and_named(self):
        self.kotlin["files"][KOTLIN_FILE] = "0" * 64
        self.write_kotlin()

        with self.assertRaisesRegex(ValueError, f"Upstream checksum mismatch: {KOTLIN_FILE}"):
            self.verify()

    def test_a_fetched_file_that_is_not_the_pinned_one_is_refused(self):
        # What upstream serves for the commit has changed (or someone sits in between): the
        # manifest's checksum no longer matches the bytes.
        self.raw[self.kotlin_url + KOTLIN_FILE] = b"val trust = somethingElse\n"

        with self.assertRaisesRegex(ValueError, f"Upstream checksum mismatch: {KOTLIN_FILE}"):
            self.verify()

    def test_an_edited_copy_is_named(self):
        self.kotlin_copy.write_text("val trust = everyone\n")

        with self.assertRaisesRegex(
            ValueError, f"Unreviewed changes in {verify_native_vendor.KOTLIN_NAME}: {KOTLIN_FILE}"
        ):
            self.verify()

    def test_an_added_file_is_named(self):
        (self.kotlin_copy.parent / "Extra.kt").write_text("object Extra\n")

        with self.assertRaisesRegex(
            ValueError, f"Unreviewed changes in {verify_native_vendor.KOTLIN_NAME}: android/Extra.kt"
        ):
            self.verify()

    def test_a_removed_file_is_named(self):
        self.kotlin_copy.unlink()

        with self.assertRaisesRegex(
            ValueError, f"Unreviewed changes in {verify_native_vendor.KOTLIN_NAME}: {KOTLIN_FILE}"
        ):
            self.verify()

    def test_an_unpatched_copy_is_refused(self):
        # The upstream file as it is, with the reviewed patch left out: that is a change too.
        self.kotlin_copy.write_text(KOTLIN_UPSTREAM_TEXT)

        with self.assertRaisesRegex(ValueError, "Unreviewed changes in"):
            self.verify()

    def test_a_patch_that_does_not_apply_to_the_upstream_file_fails(self):
        patch = self.vendor / f"{verify_native_vendor.KOTLIN_NAME}.patch"
        patch.write_text(KOTLIN_PATCH.replace("-val trust = system", "-val trust = not the upstream"))

        with self.assertRaises(subprocess.CalledProcessError):
            self.verify()

    def test_a_missing_manifest_is_not_skipped(self):
        (self.vendor / verify_native_vendor.KOTLIN_MANIFEST).unlink()

        with self.assertRaises(FileNotFoundError):
            self.verify()

    def test_a_symlink_in_the_copy_is_refused(self):
        outside = Path(self.temporary.name) / "outside.kt"
        outside.write_text(KOTLIN_PATCHED_TEXT)
        try:
            (self.kotlin_copy.parent / "Link.kt").symlink_to(outside)
        except OSError:
            self.skipTest("symlinks are not available here")

        with self.assertRaisesRegex(ValueError, "Symlinks are not allowed in vendored source"):
            self.verify()


class FileContents(unittest.TestCase):
    def test_paths_are_relative_posix_and_bytes_are_read_unchanged(self):
        with tempfile.TemporaryDirectory(prefix="vendor-test-") as temporary:
            root = Path(temporary)
            (root / "src").mkdir()
            (root / "src" / "lib.rs").write_bytes(b"\x00\xffbytes")
            (root / "top.txt").write_text("top")

            result = verify_native_vendor.file_contents(root)

        self.assertEqual(result, {"src/lib.rs": b"\x00\xffbytes", "top.txt": b"top"})

    def test_a_symlink_in_vendored_source_is_refused(self):
        with tempfile.TemporaryDirectory(prefix="vendor-test-") as temporary:
            root = Path(temporary)
            (root / "real.txt").write_text("x")
            try:
                (root / "link.txt").symlink_to(root / "real.txt")
            except OSError:
                self.skipTest("symlinks are not available here")

            with self.assertRaisesRegex(ValueError, "Symlinks are not allowed in vendored source"):
                verify_native_vendor.file_contents(root)


if __name__ == "__main__":
    unittest.main()
