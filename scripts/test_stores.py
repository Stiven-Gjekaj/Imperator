"""Tests of the files for the stores. They need no network."""

import json
import unittest

import stores


class Stores(unittest.TestCase):
    def test_each_mark_has_a_value(self):
        values = {name: name.lower() for name in ["VERSION", "DATE", "COMMIT", "MACOS", "WINDOWS"]}
        files = list(stores.SOURCE.rglob("*.*"))
        self.assertEqual(len(files), 5)
        for path in files:
            text = stores.fill(path.read_text(encoding="utf-8"), values)
            self.assertIn("version", text)

    def test_a_mark_with_no_value_stops_the_script(self):
        with self.assertRaises(SystemExit):
            stores.fill("sha256 @LINUX@", {"MACOS": "1"})

    def test_reads_the_hashes(self):
        sums = stores.read_sums("aa  one.dmg\nbb *two.exe\n\n")
        self.assertEqual(sums, {"one.dmg": "aa", "two.exe": "bb"})

    def test_each_crate_of_the_registry_is_a_source(self):
        lock = """
[[package]]
name = "ours"
version = "1.0.0"

[[package]]
name = "theirs"
version = "0.2.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "cc"
"""
        archive, check, config = stores.crates(lock)
        self.assertTrue(archive["url"].endswith("/theirs/theirs-0.2.0.crate"))
        self.assertEqual(archive["sha256"], "cc")
        self.assertEqual(json.loads(check["contents"])["package"], "cc")
        self.assertIn(stores.VENDOR, config["contents"])


if __name__ == "__main__":
    unittest.main()
