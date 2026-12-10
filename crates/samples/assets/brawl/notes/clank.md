# Clank

| File | Pixel dimensions | Contents |
| --- | --- | --- |
| `sprites/clank.aseprite` | 64 × 64 per frame | 34 frames, four editable layers |
| `sprites/clank.png` | 2176 × 64 | 34 frames in one row |
| `sprites/clank.json` | 2176 × 64 sheet, 64 × 64 per frame | 34 frame rectangles and durations, eight tags |
| `ui/portrait_clank.aseprite` | 48 × 48 | One portrait, four editable layers |
| `ui/portrait_clank.png` | 48 × 48 | One portrait |
| `notes/preview_clank.png` | 1664 × 2048 | All 34 frames at 4× with tag and timing labels |
| `notes/clank.md` | N/A | Art notes |

| Tag | Frames | Durations in ms |
| --- | ---: | --- |
| idle | 4 | 140, 140, 140, 140 |
| walk | 6 | 90, 90, 90, 90, 90, 90 |
| jab | 4 | 60, 50, 80, 90 |
| heavy | 5 | 90, 70, 50, 110, 120 |
| hit | 2 | 70, 110 |
| ko | 5 | 90, 90, 120, 140, 400 |
| win | 4 | 160, 160, 160, 160 |
| intro | 4 | 140, 140, 140, 140 |

The lifted boot still overlaps the near glove in the two walk passing poses at 1×. The toe clears the glove's silhouette.

Sprite Engine's export limit required two rows. I joined the rows into one strip and updated the JSON coordinates to match.
