# Ember art notes

| File | Dimensions | Frames |
| --- | --- | --- |
| `sprites/ember.aseprite` | 64 × 64 px per frame | 34 across 8 tags |
| `sprites/ember.png` | 2176 × 64 px | 34 in one horizontal strip |
| `sprites/ember.json` | Describes the 2176 × 64 px strip | 34 |
| `ui/portrait_ember.aseprite` | 48 × 48 px | 1 |
| `ui/portrait_ember.png` | 48 × 48 px | 1 |
| `notes/preview_ember.png` | 1536 × 1536 px | 34 in a six-column grid at 4×, read left to right |
| `notes/ember.md` | Text file | N/A |

| Tag | Zero-based range | Count | Durations in ms |
| --- | --- | --- | --- |
| idle | 0–3 | 4 | 140 each |
| walk | 4–9 | 6 | 90 each |
| jab | 10–13 | 4 | 60, 50, 80, 90 |
| heavy | 14–18 | 5 | 90, 70, 50, 110, 120 |
| hit | 19–20 | 2 | 70, 110 |
| ko | 21–25 | 5 | 90, 90, 120, 140, 400 |
| win | 26–29 | 4 | 160 each |
| intro | 30–33 | 4 | 140 each |

Ember wears a crimson-trimmed charcoal singlet, crimson shorts with gold hems, and a small gold earring. Her victory loop pumps a wrapped fist overhead. I kept the walk in a guarded shuffle. The two shoes come close together in the passing poses, which makes the footwork subtler at 1× than the wider contact poses.

Sprite Engine caps exports at 2048 px per side. The horizontal PNG and JSON combine two contiguous Sprite Engine exports, with the second strip's frame coordinates shifted to match.
