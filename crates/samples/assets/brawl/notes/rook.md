# Rook

| File | Pixel dimensions |
| --- | --- |
| `sprites/rook.aseprite` | 64 × 64 per frame, 34 frames |
| `sprites/rook.png` | 2176 × 64, horizontal strip |
| `sprites/rook.json` | Describes a 2176 × 64 strip with 64 × 64 frames |
| `ui/portrait_rook.aseprite` | 48 × 48, one frame |
| `ui/portrait_rook.png` | 48 × 48 |
| `notes/preview_rook.png` | 1536 × 2048, one row per tag at 4× |
| `notes/rook.md` | Text |

| Tag | Frames | Timing in ms |
| --- | ---: | --- |
| `idle` | 4 | 140 each |
| `walk` | 6 | 90 each |
| `jab` | 4 | 60, 50, 80, 90 |
| `heavy` | 5 | 90, 70, 50, 110, 120 |
| `hit` | 2 | 70, 110 |
| `ko` | 5 | 90, 90, 120, 140, 400 |
| `win` | 4 | 160 each |
| `intro` | 4 | 140 each |

The victory gesture is a dockside wave. The knuckle crack is subtle at 1× because the hands overlap during the squeeze.

Sprite Engine exported the atlas in two rows due to its 2048 px limit. The final horizontal PNG and its JSON preserve the exported frame pixels, order, tags, and timing.
