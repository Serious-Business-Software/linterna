---
title: "Particles in 3D"
weight: 25
description: "Fire, smoke, sparks, magic, dust, rain, snow and explosions in a 3D game: ready effects, how to write your own, how they are drawn, and what they cost."
engine_version: "%%ENGINE_VERSION%%"
---

`Emitter3d` keeps thousands of particles in your game's state and draws them all with one draw item. Its particles are part of the simulation, in fixed point, so a replay shows the same ones. For a 2D game, see [Particles](../build/particles.md).

To see every ready effect in one scene, run `linterna mcp --previews` and open `particles_3d`, or write a picture of it:

```bash
linterna game-capture particles_3d --tick 216 --out particles.png
```

## Start with a ready effect

```rust
use linterna::prelude::*;

// In `init`: the emitters live in the state.
let place = WorldPos3::from_units(Fx::from_int(2), Fx::ZERO, Fx::ZERO);
let mut fire = Emitter3d::new(Emitter3dConfig::fire(), place).unwrap();
let mut blast: Vec<Emitter3d> = Emitter3dConfig::explosion()
    .iter()
    .map(|config| Emitter3d::new(config, place).unwrap())
    .collect();

// In `tick`, when something blows up:
for part in &mut blast {
    part.burst(part.config().cap);
}
// Every tick, with the game's seed, the tick number and an id of its own for each emitter:
let (seed, tick) = (1, 0);
fire.tick(seed, tick, 0);
for (i, part) in blast.iter_mut().enumerate() {
    part.tick(seed, tick, 1 + i as u32);
}

// In `hash`:
let mut h = StateHasher::new();
fire.hash(&mut h);

// In `draw_3d`: one draw id for a whole emitter.
let mut out = DrawList3d::new();
fire.draw(&mut out, 100);
for (i, part) in blast.iter().enumerate() {
    part.draw(&mut out, 101 + i as u32);
}
```

The effects are made for 60 ticks a second and a world unit of about a metre:

| Effect | What it is | Where to put it |
|---|---|---|
| `fire()` | A camp fire about a unit and a half high | On the ground or a torch |
| `embers()` | A few glowing specks that drift up | With a fire, as a second emitter |
| `smoke()` | A column of smoke, lit by the scene | At a chimney, or above a fire |
| `sparks()` | A shower of sparks that bounce | Its floor is at height 0 |
| `magic()` | Glowing motes that rise in a turning ring | Around a character or a pickup |
| `dust()` | Dust along the ground, lit by the scene | At the feet. Its floor is at height 0 |
| `rain()` | Rain over 12 by 12 units | 6 to 8 units above the ground, and moving with the camera |
| `snow()` | Slow snow that settles and melts | The same as rain |
| `explosion()` | Three emitters: a ball of fire, sparks and smoke | They spawn only when you call `burst` |

An effect with a floor uses height 0 until you call `set_floor_height`.

## Write your own

An `Emitter3dConfig` is plain data, so it can sit in your game's config file. Numbers are decimal strings, lengths are world units, and times are ticks. Start from a ready effect or from `Emitter3dConfig::default()`, and set only what you change:

```rust
use linterna::game::d3::{EmitShape3d, Floor3d, FloorHit3d, ParticleBlend3d, ParticleLook3d};
use linterna::prelude::*;

// A blue flame from a rocket, pointing down.
let config = Emitter3dConfig {
    spawn_rate: "3".into(),
    lifetime: [10, 20],
    shape: EmitShape3d::Cone { angle: "8".into(), radius: "0.1".into() },
    direction: ["0".into(), "-1".into(), "0".into()],
    speed: ["0.1".into(), "0.16".into()],
    inherit_velocity: "0.5".into(),
    size: vec!["0.3".into(), "0.5".into(), "0.1".into()],
    colors: vec![
        Color::Rgba(Rgba::new(190, 220, 255, 255)),
        Color::Rgba(Rgba::new(60, 110, 255, 160)),
        Color::Rgba(Rgba::new(40, 40, 160, 0)),
    ],
    look: ParticleLook3d::Flame,
    stretch: "4".into(),
    blend: ParticleBlend3d::Add,
    glow: "3".into(),
    floor: Some(Floor3d { hit: FloorHit3d::Die, ..Floor3d::default() }),
    ..Emitter3dConfig::default()
};
config.validate().unwrap();

let mut flame = Emitter3d::new(&config, WorldPos3::ORIGIN).unwrap();
// Each tick, follow the rocket. Particles are born all along the way it moved.
flame.set_position(WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO));
flame.set_direction(Vec3Fx::new(Fx::ratio(1, 5), Fx::from_int(-1), Fx::ZERO));
flame.tick(1, 0, 0);
```

**Where they start.** `shape` is `Point`, `Sphere`, `Box`, `Cone`, or `Disc`, which is a ring when `inner` is above 0. A cone opens along `direction`. A disc lies flat across it.

**How many.** `spawn_rate` is particles a tick, and may be a fraction. `burst(n)` adds `n` at the next tick. `cap` is the most alive at once: 512 unless you set it, and at most 65,536. Past it, new ones are dropped.

**How they move.** They leave along `direction` at a speed from `speed`, varied by `spread`: `"0"` sends all of them the same way, `"0.2"` makes a narrow jet and `"4"` sends them nearly everywhere. Set `outward` to send them away from the middle of the shape. Then every tick `gravity` is added, the speed is multiplied by `drag` (`"1"` slows nothing), `turbulence` pushes them about, and `swirl` turns them around the upright line through the emitter. `inherit_velocity` gives new particles a share of the emitter's own movement.

**The floor.** `floor` is a flat floor to bounce on, to die at, or with `FloorHit3d::Pass` only to fade at. `soft` is the height over which particles fade out above it, so that smoke has no hard edge on the ground.

**How they look.** `size` and `colors` are spread evenly over a particle's life and blended, alpha included, so start and end on a clear colour to fade in and out. `look` is a `Soft` dot, a round `Puff` of cloud, a `Streak` along the way it moves, or a `Flame`: a tongue that stands on the particle and points the way it moves. `stretch` is how many ticks of movement a streak or a flame is long. `spin` and `random_angle` turn them. For a sprite from your atlas, call `set_sprite`: its frames play through each particle's life, or every `sprite_ticks` ticks.

**How they mix.** `ParticleBlend3d::Alpha` covers what is behind, for smoke and dust. `Add` brightens it, for fire and magic. `glow` above `"1"` makes them bright enough to spread light with `Tonemap3d::Aces` or `Agx`. Set `lit` for smoke that takes its colour from the sun, the sky and the lights. Fog covers all of them.

## Saving and moving

An `Emitter3d` is `Serialize` and `Deserialize`, and goes on exactly where it was. A save with impossible numbers is refused. The sprite is not saved, so call `set_sprite` again.

`set_position` moves the emitter and spawns along the way. `teleport` puts it elsewhere and leaves nothing between. Live particles keep their own paths in both cases. `set_continuous(false)` stops `spawn_rate`, and `is_idle()` says when the last particle is gone.

Each particle is smoothed between ticks by itself, and a new one never slides in from an old one's place.

## On a phone

A lower [level of detail](drawing.md#detail-and-frame-rate-on-a-phone) draws fewer particles, each a little stronger, so the effect keeps its brightness: all of them at `Full` and `High`, 60% at `Medium` and 35% at `Low`. The simulation, its hash and replays do not change.

What costs the most on a phone is large particles over each other, not their number. A few dozen big puffs across the whole screen cost more than thousands of sparks. Keep smoke small on the screen, short-lived, or thin in number.

An iPhone 17 Pro held 60 frames a second at full detail in one short test, with no dropped frames. A whole frame, scenery included, took this long, as a median. There are 16.7 milliseconds for each:

| Scene | Processor | GPU |
|---|---|---|
| A fire with embers | 3.0 ms | 7.8 ms |
| Rain | 3.4 ms | 7.7 ms |
| Snow, about 6,000 particles | 4.9 ms | 10.4 ms |
| About 60 big puffs near the camera | 3.1 ms | 8.0 ms |
| 60,000 particles in six emitters | 6.5 ms | 7.2 ms |

The GPU slows its own clock when it can, so small differences in its column mean nothing. Older phones, Android, 120 frames a second, the lower levels of detail and long play have not been measured. Measure your own game with [`Play::speed_test`](drawing.md#detail-and-frame-rate-on-a-phone).

## Limits

- Particles fade where they meet the emitter's own floor, and near the camera. Against walls and other things they have a hard edge.
- They cast no shadows. Lit ones take those of [point and spot lights](lighting.md#shadows-from-lamps), but not that of the sun.
- Particles are sorted within one emitter, and each emitter is sorted as one thing against other see-through items. Two clouds inside each other can show in the wrong order.
- The floor is flat. Particles go through everything else.
- A `.scene3d.json` level has no node for an emitter. Make it in `init`.
