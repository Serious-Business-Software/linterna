# Fixed math comparison

Use the physics-profile prerequisites. Keep the same benchmark between builds.

    sh build.sh /tmp/before
    # Apply the math change.
    sh build.sh /tmp/after
    python3 ../physics-profile/compare.py /tmp/before /tmp/after --sim "$UDID" > runs.json

Each run times 100 batches after 10 warmups. A batch runs 2,048
deterministically generated ray intersections or spherical quaternion
blends. Fixture generation is outside the timer. Compare the folded
output within each target. The fixed library uses no default features,
but the timing harness itself needs std. Mobile sizes are probe sizes.

The nearby-key case interpolates adjacent yaw keys separated by 1/2048 of a turn. The random case uses independent orientations. Both use the same interpolation API.
