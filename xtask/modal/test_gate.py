"""Unit tests for the Modal app's fail-closed result check: `python3 -m unittest xtask/modal/test_gate.py`."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import gate  # noqa: E402

PASS = {"rows": [["size", "PASS", "1"], ["twins", "SKIP", "SKIP (inactive)"]]}
FAIL = {"rows": [["size", "PASS", "1"], ["tests", "FAIL", "1 failed"]]}


class VerdictAgrees(unittest.TestCase):
    def test_a_pass_needs_exit_zero(self):
        self.assertTrue(gate.verdict_agrees(0, PASS))
        self.assertFalse(gate.verdict_agrees(1, PASS))
        self.assertFalse(gate.verdict_agrees(-9, PASS))

    def test_a_fail_needs_exit_one(self):
        self.assertTrue(gate.verdict_agrees(1, FAIL))
        self.assertFalse(gate.verdict_agrees(0, FAIL))
        self.assertFalse(gate.verdict_agrees(101, FAIL))

    def test_no_or_malformed_rows_never_agree(self):
        for emitted in [{}, {"rows": []}, {"rows": "PASS"}]:
            self.assertFalse(gate.verdict_agrees(0, emitted), emitted)


if __name__ == "__main__":
    unittest.main()


class PrivatePath(unittest.TestCase):
    def test_a_planted_symlink_fails_closed(self):
        import os
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            target = Path(d) / "elsewhere"
            target.mkdir()
            corpus = Path(d) / "corpus"
            corpus.symlink_to(target)
            with self.assertRaises(FileExistsError):
                gate.private_path(corpus, 0o700)
            planted = Path(d) / "file.json"
            planted.symlink_to(target / "x")
            with self.assertRaises(FileExistsError):
                gate.private_path(planted, 0o600, data="secret")
            self.assertFalse((target / "x").exists())
            fresh = Path(d) / "fresh"
            gate.private_path(fresh, 0o700)
            self.assertEqual(os.lstat(fresh).st_mode & 0o777, 0o700)
