---
title: "Particles"
weight: 100
description: "linterna::game::particles::Emitter keeps deterministic particles in your state; tick it, burst it from events and call draw."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers particle effects that live inside the game's state. `linterna::game::particles::Emitter` keeps deterministic particles in your state: create it from an `EmitterConfig`, call `tick` every game tick, call `burst` from your events, and call `draw` to push the particles onto the draw list. Because the particles are part of the simulation, they replay exactly. For a 3D game, see [Particles in 3D](../3d/particles.md).

```rust
use linterna::game::particles::{Emitter, EmitterConfig, ParticleShape};
use linterna::prelude::*;

// A quick burst of warm square dots, snapped to a 16 pixels per tile art grid.
let mut config = EmitterConfig::hit_sparks();
config.shape = ParticleShape::Square;
config.pixel = "0.0625".to_string();
let mut sparks = Emitter::new(&config, WorldPos::from_units(Fx::from_int(3), Fx::from_int(2))).unwrap();

// In `tick`, when something is hit:
sparks.burst(12);
// Every tick, with the game's seed, the tick number and an id for this emitter:
sparks.tick(1, 0, 0);

// In `draw`: particle ids are `id_base + slot`, so leave `cap` ids free from 1000.
let mut out = DrawList::default();
sparks.draw(&mut out, 1000);
```

`EmitterConfig` sets the spawn rate (a fraction of a particle per tick, `spawn_rate`, with 0 for burst-only emitters), `lifetime` in ticks, `speed`, `direction` and `spread`, `gravity`, `drag`, `size` and `colors` (colour stops sampled over a particle's life; the stops may be any `Color`, custom ones with alpha included), and how they look: a sprite, smooth circles (the default), or with `"shape": "square"` solid squares that snap to an art pixel grid (`"pixel": "0.0625"` for sixteen pixels to a tile) to match pixel art. Numbers are decimal strings in JSON (`"0.25"` is a quarter), so a config can live in the game's own config file. `cap` is the most live particles (256 by default, at most 65536); once every slot is full, new particles are dropped. By default the colour steps from one stop to the next; set `smooth_colors` to true (in JSON `"smooth_colors": true`, written only when true) to blend between stops instead, with integer maths so it stays exact. `layer` puts them in front of or behind your sprites. `EmitterConfig::default()` is a continuous yellow-to-red fountain, and `EmitterConfig::hit_sparks()` is a ready burst of sparks.

An emitter spawns continuously when its `spawn_rate` is above 0 (turn that off with `set_continuous(false)`), and `is_idle()` tells you when nothing is alive and nothing more will spawn, so you can drop it. Move it with `set_position`; particles already alive keep their path.

An `Emitter` is `Serialize` and `Deserialize`, so it can live in saved state and restore exactly (its slots, queued bursts and spawn credit included). The sprite is not saved, so set it again after a restore with `set_sprite`. Sprite, colour and `smooth_colors` choices are presentation only and are not part of the emitter's hash; the movement and timing are.
