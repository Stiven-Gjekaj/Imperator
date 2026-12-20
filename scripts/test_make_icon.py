#!/usr/bin/env python3
"""Tests of the icon files. Run them with `python3 scripts/test_make_icon.py`."""

import struct
import unittest
from pathlib import Path

ICON = Path(__file__).resolve().parent.parent / "assets" / "icon"
PNG = b"\x89PNG\r\n\x1a\n"


def side(png: bytes) -> int:
    """The side of a PNG file that must have the shape of a square."""
    if not png.startswith(PNG):
        raise ValueError("not a PNG file")
    width, height = struct.unpack(">II", png[16:24])
    if width != height:
        raise ValueError("not a square")
    return width


class Icon(unittest.TestCase):
    def test_windows_has_each_size(self) -> None:
        file = (ICON / "imperator.ico").read_bytes()
        _, kind, count = struct.unpack("<HHH", file[:6])
        self.assertEqual(kind, 1)
        sizes = set()
        for index in range(count):
            size, start = struct.unpack("<II", file[14 + index * 16 : 22 + index * 16])
            sizes.add(side(file[start : start + size]))
        self.assertLessEqual({16, 24, 32, 48, 256}, sizes)

    def test_macos_has_each_size(self) -> None:
        file = (ICON / "imperator.icns").read_bytes()
        self.assertEqual(file[:8], b"icns" + struct.pack(">I", len(file)))
        sizes, place = set(), 8
        while place < len(file):
            size = struct.unpack(">I", file[place + 4 : place + 8])[0]
            part = file[place + 8 : place + size]
            if part.startswith(PNG):
                sizes.add(side(part))
            place += size
        self.assertLessEqual({32, 64, 128, 256, 512, 1024}, sizes)

    def test_linux_has_each_size(self) -> None:
        for size in (16, 24, 32, 48, 64, 128, 256, 512):
            self.assertEqual(side((ICON / "png" / f"{size}.png").read_bytes()), size)


if __name__ == "__main__":
    unittest.main()
