# Solver comparison

The wall_convoy case moves 64 CCD boxes at the same velocity with a static
box outside their paths. The wall_mixed case alternates speeds of 1 and 7/8
unit per second with the same obstacle. The offset case moves the obstacle
collider one unit off its body center to exercise the full cast path.
The turn_offset case uses the same offset with 64 rotating CCD boxes to
exercise each angular sample. The platform case holds the 64 boxes
stationary and moves a kinematic box by 1/16 unit on alternating ticks.
These scenes isolate collider searches without impacts. The platform uses a
kinematic target command every tick instead of the zero impulse.

The turn_ccd case rotates 32 dynamic CCD boxes at one turn per second in a
world without static targets. The turn_wall case adds a separate static box
to exercise rotation checks with a valid target. Compare each final snapshot
hash on the same platform.
The tile case adds one static map outside the paths of 64 moving non-CCD
boxes to isolate the cost of finding possible tile targets.
Other cases include 128 stationary CCD bodies and 512 moving boxes without
CCD. These workloads use a zero impulse on body 1 to exercise
the command path and bypass cached flight. Drifters allow sleep, so they use
the general solver instead of the separate-batch shortcut.

On macOS with the Android NDK LLVM bin directory in NDK_BIN, a booted iOS
simulator, Rust targets from build.sh, wasm-bindgen 0.2.130 and Chrome,
keep the same probe in both checkouts and run from this directory.

    sh build.sh /tmp/before
    # Apply the solver change, then rebuild.
    sh build.sh /tmp/after
    python3 compare.py /tmp/before /tmp/after --sim "$UDID" > runs.json

Eight pairs alternate build order. Chrome also runs the whole workload once before timing, to warm Wasm code. Each run warms 10 steps, then times 100.
Allocation totals cover the timed window. The checksum folds the final
snapshot outside the timer. The report compares that value within each
target. Mobile executable sizes exclude packaging. Playdate does not build
this std-based backend.

The fresh-world cases exercise 1,024 separated moving boxes. Gravity and
rotation include the insertion step and the next command-free tick. Fall and
spin isolate that next tick. Each process warms three fresh worlds then times
32 more. The p99 is the slowest of 32 samples. Allocation totals cover those
32 measurements. Each case hashes the last world's snapshot. Use dynamic.py
under physics-compare to compare every tick against the parent and Godot.

Convoy and mixed use 64 moving CCD boxes at the default 64-body sweep budget.
Convoy moves every box at 1 unit/s. Mixed alternates 1 and 7/8 unit/s.
Both warm ten steps then measure 100, like idle_ccd and drift.
