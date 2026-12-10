# Pip

| File | Dimensions and contents |
| --- | --- |
| `sprites/pip.aseprite` | 64 × 64 px per frame, 34 frames with eight tags |
| `sprites/pip.png` | 2176 × 64 px, 34 frames laid out left to right |
| `sprites/pip.json` | Frame coordinates, ranges, and durations for the 2176 × 64 px sheet |
| `ui/portrait_pip.aseprite` | 48 × 48 px, one frame |
| `ui/portrait_pip.png` | 48 × 48 px, one frame |
| `notes/preview_pip.png` | 1536 × 1536 px, all 34 frames at 4× in a six-column grid, read left to right |
| `notes/pip.md` | Review notes, Markdown |

| Tag | Frame count | Durations (ms), in order |
| --- | ---: | --- |
| idle | 4 | 140, 140, 140, 140 |
| walk | 6 | 90, 90, 90, 90, 90, 90 |
| jab | 4 | 60, 50, 80, 90 |
| heavy | 5 | 90, 70, 50, 110, 120 |
| hit | 2 | 70, 110 |
| ko | 5 | 90, 90, 120, 140, 400 |
| win | 4 | 160, 160, 160, 160 |
| intro | 4 | 140, 140, 140, 140 |

Pip flashes a V sign and winks in the victory loop. The bicycle's rear wheel rolls off the right edge during the intro landing. The four-frame entrance leaves the airborne turn sharper than I would like between the saddle and the landing.

Sprite Engine's 2048 px limit required a two-row export. The delivery sheet was laid out in one row, with the JSON coordinates updated to match.
