import unittest
import bench


class Gate(unittest.TestCase):
    def test_limits(self):
        limits = {"ios": {"bytes": 20}}
        for value in (21, -1, True, None, float("nan")):
            self.assertTrue(bench.check({"ios": {"metrics": {"bytes": value}}}, limits))
        self.assertFalse(bench.check({"ios": {"metrics": {"bytes": 20}}}, limits))
        self.assertTrue(bench.check({}, limits))
        self.assertTrue(bench.check({"ios": {"metrics": {"other": 1}}}, limits))

    def test_incomplete(self):
        for name in ("ios_sim", "web", "playdate"):
            self.assertTrue(bench.check({name: {"metrics": {"frames": 1}}}, {name: {"frames": 10}}))

    def test_variance(self):
        runs = [{"frame_p99_ns": n, "peak_bytes": n, "pixels": 1} for n in (3, 8, 5)]
        self.assertEqual(bench.summarize(runs)["metrics"],
                         {"frame_p99_ns": 5, "peak_bytes": 8, "pixels": 1})
        runs[1]["pixels"] = 2
        with self.assertRaises(ValueError):
            bench.summarize(runs)
