# Knockabout: design and art bible

Knockabout is an original 2.5D arena brawler built on the Juice lab's fight. It is a showcase, not a full game: 4 brawlers, 2 stages, an announcer, music and sound. It must look and sound like a real, polished indie game. Nothing here may copy or resemble an existing game's characters, logos, stages or art.

## How it plays

- Side view with depth: fighters move left, right and up or down the floor (y is depth, drawn lower on screen is nearer). Sprites face left or right and are mirrored in code, so draw every fighter facing RIGHT.
- Flow: title screen, brawler select (1 or 2 players), stage select, round intro by the announcer, best of three rounds, victory screen with the winner's line.
- The Juice lab's effect switches (hit stop, shake, flash, slow motion, sparks, CRT, bloom) stay, so the blog can still show game feel.

## The four brawlers

| Id | Name | Who | Silhouette and palette | Feel |
|---|---|---|---|---|
| `rook` | Rook | Retired harbour crane operator, gentle giant | Broad, barrel chest, rolled sleeves, flat cap, big forearms. Navy coat, cream shirt, rust orange scarf | Slow, heavy hits |
| `pip` | Pip | Rooftop bicycle courier, cheeky teenager | Small and wiry, oversized messenger bag, goggles on forehead, long yellow scarf that trails. Teal jacket, yellow scarf, grey shorts | Fast, light hits |
| `ember` | Ember | Night market boxing champion | Athletic, high ponytail, red hand wraps, boxing shorts, sleeveless top. Crimson, gold trim, charcoal | Balanced |
| `clank` | Clank | Wind-up tin butler that learned to box | Round tin body, big wind-up key on the back, tiny bow tie, one round lens eye, white gloves. Brass, copper, teal lens | Odd rhythm, stiff |

## Sprite rules (all brawlers)

- Canvas 64 x 64 px per frame, transparent background. Feet on row 60 (baseline), body horizontally centred around x 32 when standing.
- Pixel art, crisp, no anti-aliasing to transparency, no sub-pixel blur. 1 px dark outline (not pure black: use a deep blue-purple `#1b1530`) around the outer silhouette. Light comes from the top left. Use 3 to 4 shades per material.
- Shared palette ramps (use these, add per-character colours only from their row above):
  - Outline `#1b1530`; skin light `#f4c8a0`, mid `#d99a73`, shadow `#a8664a`; dark skin light `#b97a52`, mid `#8a5236`, shadow `#5e3523`.
- Animations, each a tagged range in ONE `.aseprite` file per brawler (`sprites/<id>.aseprite`), with frame durations in ms:
  - `idle` 4 frames, 140 ms each: breathing bob, guard up.
  - `walk` 6 frames, 90 ms: forward step cycle.
  - `jab` 4 frames, 60/50/80/90 ms: wind-up, extend (fist at full reach on frame 2), hold, recover.
  - `heavy` 5 frames, 90/70/50/110/120 ms: big wind-up, lunge, impact, hold, recover.
  - `hit` 2 frames, 70/110 ms: head snaps back, recoil.
  - `ko` 5 frames, 90/90/120/140/400 ms: stagger, fall, hit floor, bounce, lie still.
  - `win` 4 frames, 160 ms: character-specific victory pose loop.
  - `intro` 4 frames, 140 ms: character-specific entrance (Rook cracks knuckles, Pip spins off the bike, Ember taps gloves, Clank winds its own key).
- Also export each as a horizontal sprite sheet PNG plus JSON (`sprites/<id>.png`, `sprites/<id>.json`).
- A 48 x 48 portrait per brawler for the select screen (`ui/portrait_<id>.aseprite` and `.png`), head and shoulders, facing right, with a small character-colour background shape.

## Stages (480 x 270, pixel art, layered for parallax)

1. `market`: Rooftop Market at night. Back layer: deep indigo sky, stars, a distant city skyline with warm windows. Mid layer: strings of triangular cloth bunting flags, wooden market stalls with awnings, a noodle cart, a water tower. Floor: a wide wooden rooftop deck (bottom 90 px) with plank lines that converge slightly for depth.
2. `harbor`: Harbour at Dusk. Back layer: orange to violet sunset sky, sea with sparkles, a lighthouse far away. Mid layer: moored fishing boats, cranes (a nod to Rook), stacked crates, gulls. Floor: weathered dock planks with rope coils and bollards at the edges.
Each stage: `stages/<id>_back.png`, `stages/<id>_mid.png`, `stages/<id>_floor.png` (each 480 x 270, transparent where layers overlap), plus `stages/<id>.aseprite` holding the layers. Optional 2 to 4 frame ambient loops (bunting sway, water shimmer) as a tagged animation in the mid layer.

## UI

- Title logo "KNOCKABOUT" in chunky pixel lettering with a small boxing glove glyph, about 256 x 64 (`ui/logo`).
- Health bar frame (two sides), round pips, "VS" badge, a hit spark (5 frames, 32 x 32), a dust puff (4 frames, 32 x 32).

## Audio (ElevenLabs)

- Announcer: a big, warm arena announcer. Lines: title name, "Choose your brawler!", each brawler's name, each stage's name, "Round one!", "Round two!", "Final round!", "Fight!", "Knockout!", "Double knockout!", "Perfect!", "Time!", "<name> wins!".
- Each brawler: one intro line, one victory line, plus effort grunts and a hurt sound.
- Sound effects: whoosh light and heavy, punch impact light and heavy, KO body fall, round bell, crowd cheer and crowd gasp, menu move, menu select, Clank's wind-up ratchet.
- Music: title theme, market stage theme, harbour stage theme (loopable), victory sting.

## Theme note

The engine's name is not the game's theme: lantern or glow motifs only where the setting calls for them.
