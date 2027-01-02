# CPU crowd tick profile

Build the same probe against both checkouts with NDK_BIN set to the Android NDK LLVM bin path. If the parent lacks this directory, copy the probe there first.

```sh
bash tools/sim-profile/build.sh /tmp/after
python3 tools/physics-profile/compare.py /tmp/before /tmp/after --sim "$UDID" > pairs.json
/tmp/after/mac --large
```

Run the large command on both builds in alternating order for eight groups. It runs clump-1m first on one thread and then with the default Rayon pool. The smaller cross-platform runs use 16,384 agents from clump-1m and swarm-100k with single-threaded simulation. One sample includes a complete tick and state hash. Each process warms three ticks, then measures 12 large or 32 smaller ticks. Nearest-rank p99 is the maximum in each run. Allocation totals cover the measured ticks. The state field folds every measured hash. This measures CPU simulation without rendering or engine startup.
