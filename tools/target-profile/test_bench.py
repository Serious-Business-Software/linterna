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


class Scaling(unittest.TestCase):
    def test_capacity_stops_at_first_miss(self):
        from scale import LEVELS, ladder
        rows = [dict(count=n, frame_p99_ns=10, live_bytes=100, allocations=0) for n in LEVELS]
        self.assertEqual(ladder([rows])["highest_passing"], 8192)
        rows[2]["allocations"] = 1
        self.assertEqual(ladder([rows])["highest_passing"], 512)
        with self.assertRaises(ValueError):
            ladder([rows[1:]])
