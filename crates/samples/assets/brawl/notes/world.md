# Lamplight Brawl world art

| File | Pixel size | Frames |
| --- | --- | --- |
| `stages/market.aseprite` | 480 × 270 | `ambient` 4 |
| `stages/market_back.png` | 480 × 270 | 1 still |
| `stages/market_mid.png` | 480 × 270 | 1 still |
| `stages/market_floor.png` | 480 × 270 | 1 still |
| `stages/harbor.aseprite` | 480 × 270 | `ambient` 4 |
| `stages/harbor_back.png` | 480 × 270 | 1 still |
| `stages/harbor_mid.png` | 480 × 270 | 1 still |
| `stages/harbor_floor.png` | 480 × 270 | 1 still |
| `ui/logo.aseprite` | 256 × 64 | 1 still |
| `ui/logo.png` | 256 × 64 | 1 still |
| `ui/hud.aseprite` | 288 × 48 | 1 still |
| `ui/hud.png` | 288 × 48 | 1 still |
| `ui/hud.json` | 288 × 48 atlas | 1 frame, 9 slices |
| `ui/fx_spark.aseprite` | 32 × 32 per frame | `spark` 5 |
| `ui/fx_spark.png` | 160 × 32 sheet | `spark` 5 |
| `ui/fx_spark.json` | 160 × 32 sheet metadata | `spark` 5 |
| `ui/fx_dust.aseprite` | 32 × 32 per frame | `dust` 4 |
| `ui/fx_dust.png` | 128 × 32 sheet | `dust` 4 |
| `ui/fx_dust.json` | 128 × 32 sheet metadata | `dust` 4 |
| `notes/preview_market.png` | 960 × 540 | 1 composite still |
| `notes/preview_harbor.png` | 960 × 540 | 1 composite still |
| `notes/world.md` | Text | None |

Both stage PNG sets and previews use frame 0. The floor begins on row 180. The `back` and `floor` cels are linked across each loop. The market loop moves three lanterns and the cart steam at 160, 180, 160, and 180 ms. The harbor shimmer runs at 155, 160, 180, and 165 ms.

The hit spark runs at 35, 40, 50, 65, and 75 ms. The dust runs at 50, 65, 80, and 100 ms. The HUD slices include transparent 85 × 6 fill rectangles, both life frames, won and empty pips for both sides, and the VS badge.

I checked both stages with the four fighter sprites at different floor depths. Rook's navy coat has its weakest separation against the market railing near the rear edge, though his face and scarf stay distinct.
