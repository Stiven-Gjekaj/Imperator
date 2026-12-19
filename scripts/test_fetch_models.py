"""The tests of fetch_models.py. They use small local files and no network.

Run them from the root of the repository:

    python3 -m unittest discover scripts
"""

import hashlib
import io
import os
import stat
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

import fetch_models


def digest(data):
    return hashlib.sha256(data).hexdigest()


class Download(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.source = self.root / "source.bin"
        self.source.write_bytes(b"weights")
        self.target = self.root / "models" / "target.bin"

    def fetch(self, sha256):
        return fetch_models.download(self.source.as_uri(), self.target, sha256)

    def test_writes_a_file_with_the_correct_hash(self):
        self.assertTrue(self.fetch(digest(b"weights")))
        self.assertEqual(self.target.read_bytes(), b"weights")

    def test_refuses_a_file_with_a_different_hash(self):
        with self.assertRaises(fetch_models.FetchError):
            self.fetch(digest(b"other"))
        self.assertEqual(list(self.target.parent.iterdir()), [])

    def test_does_not_download_a_correct_file_again(self):
        self.fetch(digest(b"weights"))
        self.source.unlink()
        self.assertFalse(self.fetch(digest(b"weights")))

    def test_replaces_a_damaged_file(self):
        self.target.parent.mkdir()
        self.target.write_bytes(b"half")
        self.assertTrue(self.fetch(digest(b"weights")))
        self.assertEqual(self.target.read_bytes(), b"weights")


class Extract(unittest.TestCase):
    MEMBERS = {
        "stockfish/src/search.cpp": b"source",
        "stockfish/stockfish-test": b"program",
        "stockfish/Copying.txt": b"license",
    }

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.target = self.root / "out" / "stockfish"

    def check(self, archive):
        fetch_models.extract(
            archive,
            "stockfish/stockfish-test",
            "stockfish/Copying.txt",
            self.target,
        )
        self.assertEqual(self.target.read_bytes(), b"program")
        # Windows has no mode bit for a program. It uses the .exe suffix.
        if os.name != "nt":
            self.assertTrue(self.target.stat().st_mode & stat.S_IXUSR)
        self.assertEqual(
            (self.target.parent / "Copying.txt").read_bytes(), b"license"
        )

    def test_reads_the_program_from_a_tar(self):
        archive = self.root / "a.tar.gz"
        with tarfile.open(archive, "w:gz") as tar:
            for name, data in self.MEMBERS.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
        self.check(archive)

    def test_reads_the_program_from_a_zip(self):
        archive = self.root / "a.zip"
        with zipfile.ZipFile(archive, "w") as file:
            for name, data in self.MEMBERS.items():
                file.writestr(name, data)
        self.check(archive)


class Platform(unittest.TestCase):
    def test_gives_the_archive_of_each_platform(self):
        cases = {
            ("Darwin", "arm64"): "stockfish-macos-universal",
            ("Darwin", "x86_64"): "stockfish-macos-universal",
            ("Linux", "x86_64"): "stockfish-linux-x86-64-universal",
            ("Linux", "aarch64"): "stockfish-linux-arm64-universal",
            ("Windows", "AMD64"): "stockfish-windows-x86-64-universal",
            ("Windows", "ARM64"): "stockfish-windows-arm64-universal",
        }
        for (system, machine), name in cases.items():
            build = fetch_models.find_build(fetch_models.STOCKFISH, system, machine)
            self.assertEqual(build.name, name)

    def test_refuses_a_platform_with_no_archive(self):
        with self.assertRaises(fetch_models.FetchError):
            fetch_models.find_build(fetch_models.STOCKFISH, "Plan9", "mips")

    def test_knows_the_program_in_each_archive(self):
        def program(tool, system, suffix):
            build = fetch_models.find_build(tool, system, "x86_64")
            return fetch_models.members(tool, build, suffix)

        self.assertEqual(
            program(fetch_models.FASTCHESS, "Windows", ".exe"),
            (
                "fastchess-windows-x86-64/fastchess.exe",
                "fastchess-windows-x86-64/LICENSE",
            ),
        )
        self.assertEqual(
            program(fetch_models.STOCKFISH, "Linux", ""),
            (
                "stockfish/stockfish-linux-x86-64-universal",
                "stockfish/Copying.txt",
            ),
        )


if __name__ == "__main__":
    unittest.main()
