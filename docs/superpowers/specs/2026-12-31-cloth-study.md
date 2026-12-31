# How should cloth work? A study with prototypes

2026-12-31, on `develop` at `ca1f14104`. The question: cloaks, shrouds, skirts and hair sheets are rows of spring bones. Is that enough, and if not, what is? The answer: it is not. A small position-based solver on the ends of the same bones is better in the ways that matter, and takes a little more than half the time of the springs. The contract for it is `2026-12-31-cloth-contract.md`.

Prototypes, pictures, a film and how to run it all again: `cloth-study/` beside the shroud studies, outside this repository. Nothing of the prototype is meant to be merged.

## The options

- **Springs**: the engine as it is, with whole bones, soft limits and wind, set up as the last study left it.
- **A**: the same springs, then six rounds that tie neighbouring rows together and push the ties out of colliders.
- **B**: a solver on the ends of the bones: 4 small steps in a tick, ties along, across and diagonal, a bound on bending, colliders swept between ticks. It then turns the bones to the points.
- **C**: the solver of B on a finer grid, drawn as its own mesh that is made anew in each tick.
- **D**: springs only, with a finer rig: 56 rows of 10 bones in place of 28 of 5.

All ran on the study's shroud with its glide, stop, turn and arm sweep, 720 ticks each. The strips of the hem and the sleeves are rows too. All are in fixed point.

## Measured

Means over the run, the most in one tick in brackets. Release build on an M4 Pro that other work was using (load about 20), so times are good for comparing and not as absolute numbers.

| | Springs | A | B | D | B on the rig of D |
| --- | --- | --- | --- | --- | --- |
| Glide: points in the arms | 279 (312) | 259 (309) | 271 (363) | 274 (341) | 270 (360) |
| Sweep: points in the arms | 251 (475) | 257 (1,192) | 230 (347) | 275 (793) | 236 (412) |
| Glide: edges over 1.25 of rest, % | 0.96 (1.74) | 0.29 (0.63) | 0.48 (1.02) | 1.95 (2.68) | 1.03 (1.62) |
| Sweep: edges over 1.25 of rest, % | 0.83 (1.41) | 0.57 (2.38) | 0.44 (1.15) | 2.32 (3.01) | 0.97 (2.08) |
| Sweep: longest edge, times rest | 13.7 | 16.9 | 11.3 | 42.6 | 9.0 |
| Glide: sharpest joint beyond rest, degrees | 32 (92) | 28 (57) | 29 (47) | 37 (155) | 30 (47) |
| Sweep: sharpest joint beyond rest, degrees | 64 (132) | 44 (160) | 33 (67) | 73 (173) | 38 (83) |
| Sweep: joints over 40 degrees beyond rest | 3.8 | 3.7 | 0.7 | 6.5 | 1.7 |
| Glide: widest gap between rows, times rest | 5.0 (8.4) | 1.4 (1.9) | 1.1 (1.5) | 21 (49) | 1.2 (2.6) |
| Sweep: widest gap between rows, times rest | 6.2 (14.2) | 2.1 (6.7) | 1.1 (1.7) | 27 (38) | 1.5 (3.2) |
| Median time in a tick, microseconds, glide and sweep | 470, 501 | 880, 995 | 266, 271 | 1,350, 1,313 | 575, 573 |
| Bar pushed out through the front at 1, 6, 24, 100 units a second: rows left behind | 5 of 5 at each | 5 of 5 at each | 0 of 5 at each | 10 of 10 at each | 0 of 10 at each |
| At rest to the bit with a still pose | yes | no, not in 3,000 ticks | yes | yes | yes |
| Two runs, same hashes | yes | yes | yes | yes | yes |
| Debug and release, same hashes | not compared | not compared | yes, both scenes | not compared | yes, sweep |
| State | about 9.7 KB, computed | as springs | 9,456 bytes | not measured | 20,208 bytes |

**The count of points in the arms hardly tells the options apart, and it would be wrong to sell B by it.** Nearly all of them in the glide, and about 220 in the sweep, are where the arm leaves the cloth: the body, the sleeves and the two upper rings. No option moves those much. In the glide B is no better than the springs, and its worst tick is worse. What is left is the hanging front (the two lowest rings and the hem): in the sweep about 26 points with springs, 36 with A and 11 with B.

The springs have narrow cones in that setup, which is part of why the bar goes through. With 60 degrees they carry 5 of 5 rows at 1 unit a second and 4 of 5 at 6, but none at 24, and then bend past 40 degrees in 46 joints during the glide.

**C.** The solver costs what B costs on the same grid (575 microseconds for the rig of D, which has 804 points with its strips). A mesh of the ring's points alone took 16 microseconds to make. The whole shroud drawn that way took 1.9 ms to skin and 4.2 ms to make for 199,587 positions, before it is sent to the graphics card. It also needs the model to be cut anew: a grid has none of the strips and holes, and a generated mesh cannot use the packed look of the model. The picture is a plain sheet. Its points in the arms were not counted apart.

## What the pictures show

- **After the stop:** all options look nearly the same. The springs are not bad here.
- **After the turn:** springs flare widest, and the back comes apart into wedges with thin strips hanging off. A and B stay one cloth with even folds. B has a few thin strips that stand out sideways, which the springs do not have. That is a fault of the hem strips' settings or of their single rows, and it is not solved.
- **Arms mid sweep:** with springs the cloth lies over and through both forearms. With A it is less so but the front is crumpled. With B both forearms are clear and the cloth is pushed ahead of them. The outer panel of one sleeve is folded into a dark, hard-edged shape in B, worse than with springs. Sleeves are the weak spot of B.
- **The bar from the side:** the springs and A do not notice it. With B the front bulges out over it. Some strips at the chest fly up when it hits.
- **D:** the finer rig comes apart more, not less. More rows without ties are more gaps.

## Why B

It is the only one that holds a sheet together, meets a fast arm and comes to rest, and it is the cheapest that was tried. A costs twice the springs, still lets the bar through because the springs have the first word and the limits the last, and never lies still. D makes every fault of the springs larger and costs almost three times as much. C looks like cloth only for a plain sheet and costs milliseconds for a rich one.

B turns bones that a model already has. Nothing changes in the renderer or in the skinned mesh, and Arcilla has to add only which rows are neighbours, whether the ring closes and which way is out.

What each part of B is for, from leaving it out: without the ties across, gaps are 7 times rest in the glide (from 1.1) and 13 points of the third ring are in the arms in the sweep (from 3). The sweep of colliders was not left out on its own to see what it does. 8 steps in place of 4 change little in this scene and cost a quarter more. Turning bones about their length to follow their neighbours stretched the mesh more and is not in the contract.

## Two faults found on the way

The first version of B never came to rest: strips pinned inside an arm's capsule were thrown from side to side. CLO-20 is the rule that ended it, and points in the arms rose a little for it, 242 to 271 in the glide. And in a push of 1 unit a finer cloth slid off over the end of the bar, which first looked like a hole in the solver. Following the points tick by tick showed that they never cross the bar, so the test with the bar pushes 0.6 units.

## Not known

- No phone, browser or handheld was measured. The 64-bit products will cost more there.
- Only one model was tried, a floating shroud with no legs. A coat over walking legs, a skirt and a sheet of hair were not.
- No game-long run, no extreme numbers and no damaged saves were tried on the prototype. The bound on places in the contract (32 units) was reasoned out and not tested.
- The prototype's times contain memory that it asks for in each tick. The engine's version must not, and may be a little faster.
- Whether the sleeves can be made good with settings, or need a sheet of their own kind, is open.
