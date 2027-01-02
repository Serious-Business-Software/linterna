# Stalled peer comparison

Use the same build prerequisites and alternating runner as physics-profile.
Keep this probe unchanged between builds. From this directory run

    sh build.sh /tmp/before
    # Apply the netplay change.
    sh build.sh /tmp/after
    python3 ../physics-profile/compare.py /tmp/before /tmp/after --sim "$UDID" > runs.json

Two simulated peers finish the handshake and advance 20 ticks. Remote
delivery then stops. Once waiting is visible, the host runs 100 batches
of 32 updates at 1 ms intervals. These are accelerated stress updates,
not normal game ticks. Each must stall. The probe checks the final peer
ID and link flag, then reports the timeline tick for comparison.
Allocation traffic includes outgoing messages. No real socket is used.
