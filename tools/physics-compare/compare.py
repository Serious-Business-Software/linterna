import subprocess, statistics, os, csv, tempfile, sys, itertools
from pathlib import Path

mode = sys.argv[2:]
direct_3d = mode in (["3d"], ["3d", "shuffled"])
if direct_3d:
    mode = mode[1:]
dimension = "3" if direct_3d else "2"
outdir = Path(sys.argv[1])
with open(outdir / "runs.csv", "w") as out:
    w = csv.writer(out, lineterminator="\n")
    w.writerow(
        [
            "pair",
            "order",
            "boxes",
            "engine",
            "median_us",
            "p95_us",
            "max_rss_bytes",
            "distance",
            "executable_bytes",
            "mean_us",
            "p99_us",
            "max_us",
            "motion",
        ]
    )
    for i in range(8):
        for n in [128, 1024]:
            if direct_3d:
                order = ["Godot", "Linterna"][::1 if i % 2 == 0 else -1]
            else:
                order = list(itertools.permutations(["Godot", "Before", "After"]))[
                    i % 6 if i < 6 else (i - 6) * 5
                ]
            for j, e in enumerate(order):
                cmd = (
                    [
                        "./godot",
                        "--headless",
                        "--fixed-fps",
                        "60",
                        "--quit-after",
                        "180",
                        "--",
                    ]
                    if e == "Godot"
                    else ["./parent" if e == "Before" else "./candidate"]
                )
                with tempfile.TemporaryFile() as f:
                    p = subprocess.Popen(cmd + [dimension, str(n)] + mode, stdout=f, stderr=f)
                    _, s, r = os.wait4(p.pid, 0)
                    p.returncode = os.waitstatus_to_exitcode(s)
                    f.seek(0)
                    lines = f.read().decode().splitlines()
                    ts = sorted(
                        int(l.split()[1]) / 1000 for l in lines if l.startswith("TIME ")
                    )
                    assert (
                        p.returncode == 0
                        and len(ts) == 120
                        and not any("ERROR" in l for l in lines)
                    ), lines[:6]
                    dist = float(
                        next(l for l in lines if l.startswith("POS ")).split()[1]
                    ) / (65536 if e != "Godot" else 1)
                    assert abs(dist - (1.886 if direct_3d else 2.5)) < 0.005, dist
                    w.writerow(
                        [
                            i + 1,
                            j + 1,
                            n,
                            e,
                            round(statistics.median(ts), 4),
                            round(ts[113], 4),
                            r.ru_maxrss,
                            dist,
                            os.stat(cmd[0]).st_size,
                            round(statistics.mean(ts), 4),
                            ts[118],
                            ts[-1],
                            mode[0] if mode else "uniform",
                        ]
                    )
                    out.flush()
