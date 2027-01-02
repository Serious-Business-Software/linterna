# 3D flight profile

Build the same tool against each checkout with NDK_BIN set to the Android NDK LLVM bin directory. Copy this directory into the parent checkout if absent. Use a booted iOS simulator and separate output directories.

```sh
bash tools/physics3d-profile/build.sh /tmp/after
python3 tools/physics-profile/compare.py /tmp/before /tmp/after --sim "$UDID" > pairs.json
```

The fixed 60 Hz world advances separated boxes with damping, without gravity, sleep or CCD. The small and ordered cases use 128 and 1,024 boxes in spatial order. The scattered control permutes insertion order for 128 boxes. Ten warmup steps precede 100 timed steps. Each process records allocation traffic during timing and hashes the final world outside timing. The runner checks hashes within each platform and records eight pairs in alternating order. Use physics-compare for the independent uninstrumented Godot comparison.

The permuted case also runs 1,024 boxes in the same scrambled placement as the shuffled Godot probe.
