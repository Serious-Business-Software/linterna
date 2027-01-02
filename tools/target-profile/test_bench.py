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


class Devices(unittest.TestCase):
    def test_energy_per_frame(self):
        from device import capture
        rows = [dict(frame_p99_ns=100, energy_uj=3*(i+1), metered_frames=i+1) for i in range(8)]
        data, errors = capture("web_device", rows, {"frame_p99_ns": 200}, 3)
        self.assertFalse(errors)
        self.assertEqual(data["web_device"]["metrics"]["frame_energy_uj"], 3)
        self.assertTrue(capture("web_device", rows, {"frame_p99_ns": 200}, 2)[1])
        rows[0]["metered_frames"] = 0
        with self.assertRaises(ValueError):
            capture("web_device", rows, {"frame_p99_ns": 200}, 3)

    def test_incomplete_samples(self):
        from device import capture
        for runs in ([], [{} for _ in range(8)], [{"frame_p99_ns": -1} for _ in range(8)]):
            with self.assertRaises(ValueError):
                capture("web_device", runs, {"frame_p99_ns": 200}, None)

    def test_android_failure_still_removes_probe(self):
        from unittest.mock import patch
        from device import android
        with patch("device.subprocess.run") as invoke, patch(
                "device.subprocess.check_output", side_effect=["0", TimeoutError()]):
            with self.assertRaises(TimeoutError):
                list(android("mock-device", 8))
        push = invoke.call_args_list[0].args[0]
        cleanup = invoke.call_args_list[-1].args[0]
        self.assertEqual(push[:4], ["adb", "-s", "mock-device", "push"])
        self.assertEqual(cleanup, ["adb", "-s", "mock-device", "shell", "rm", "-f", push[-1]])


class Active(unittest.TestCase):
    def test_title_and_fishing_are_distinct(self):
        data = {"web": {"metrics": dict(ticks=1260, frames=1200, shows=1260,
                                         state=[1271540039, 926742370], pixels=1669180861)}}
        limits = {"web": {"frames": 1200}}
        self.assertFalse(bench.check(data, limits, fishing=True))
        self.assertTrue(bench.check(data, limits))
