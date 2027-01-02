import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

import footprint


class Sizes(unittest.TestCase):
    def test_simulator_separate(self):
        with tempfile.TemporaryDirectory(suffix=".pdx") as tmp:
            path = Path(tmp)
            for name, size in [("pdex.bin", 2), ("pdex.dylib", 7), ("pdex.dll", 3), ("pdxinfo", 5)]:
                (path / name).write_bytes(bytes(size))
            self.assertEqual(footprint.package(path)["device_bytes"], 7)

    def test_archive(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "test.apk"
            with ZipFile(path, "w") as z:
                z.writestr("assets/game.bin", bytes(100))
                z.writestr("classes.dex", bytes(24))
            data = footprint.package(path)
            self.assertEqual(data["payload_bytes"], 124)
            self.assertEqual(data["file_bytes"], path.stat().st_size)

    def test_missing_metrics_fail_closed(self):
        with self.assertRaises(ValueError):
            footprint.emulator("heap: 1 bytes at most")
        self.assertFalse(footprint.within({}, {"heap_bytes": 1}))
        self.assertTrue(footprint.within({"heap_bytes": 1}, {"heap_bytes": 1}))
        self.assertFalse(footprint.within({"heap_bytes": 2}, {"heap_bytes": 1}))
