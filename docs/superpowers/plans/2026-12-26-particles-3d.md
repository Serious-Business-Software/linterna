# 3D particles

A game gets fire, smoke, sparks, magic, dust, rain, snow and explosions in 3D. Particles live in the game's state like the 2D `Emitter`, so they replay exactly, and a whole emitter is one draw item however many particles it has. They ship as a plain module in `game::d3`, with no trait.

## Rules

- The simulation is integers and `Fx` only, seeded by `fixed::rand` from the game's seed, the tick and an id the game gives each emitter. Nothing about a phone, a camera or a detail level reaches it.
- The 2D emitter, its hashes and every existing golden stay as they are.
- Everything drawn works on WebGL2: vertex attributes and uniforms only, no compute and no storage buffers.
- New code is in new files. `draw.rs`, `frame3d.rs`, `d3/mod.rs`, `pipelines.rs`, `aov.rs` and `detail.rs` get a few added lines each, because `feat/l3d2-format` and `feat/relightable-3dgs` change the same files.

## Simulation: `crates/game/src/d3/particles/`

`Emitter3dConfig` follows `EmitterConfig`: decimal strings, `deny_unknown_fields`, `validate`, defaults that work. Fields:

| Field | Meaning |
| --- | --- |
| `spawn_rate`, `lifetime`, `speed`, `direction`, `spread`, `gravity`, `drag`, `cap` | As in 2D, with three axes. `cap` is at most `MAX_PARTICLES` (65,536) |
| `shape` | `point`, `sphere { radius, shell }`, `box { half }`, `cone { angle, radius }`, `disc { radius, inner }`. An `inner` above 0 makes a ring. A cone's base and a disc are square to `direction` |
| `outward` | Particles leave away from the middle of the shape instead of along `direction` |
| `inherit_velocity` | The share of the emitter's own movement a new particle starts with, 0 to 1 |
| `turbulence`, `turbulence_size` | A push that varies smoothly over space and time, and the size of its swirls |
| `swirl` | Degrees a tick that particles turn around the upright axis through the emitter |
| `floor` | `{ height, hit, bounce, friction, soft }`: at a world height, `pass`, `bounce` or `die`; `soft` is the distance over which particles fade as they near it |
| `size`, `size_jitter` | Width stops over life, and how much particles differ |
| `spin`, `random_angle` | Degrees a tick, and whether each starts turned at random |
| `colors` | Colour and alpha stops over life, always blended by the 2D emitter's integer rule |
| `look`, `blend`, `lit`, `glow`, `sprite_ticks` | How it is drawn. Not hashed |

**Particles are kept dense, oldest first, instead of in slots.** The 2D emitter searches for a free slot for each new particle, which is quadratic for a burst of thousands, and a reused slot needs care when drawing. Here each particle has a `serial` (`u64`), the count of particles the emitter had made before it. The list is always in order of serial, an expired particle is removed in the same pass that moves the others, and two draw lists are matched by serial in one walk. A particle that takes a dead one's place is a different serial, so it cannot slide.

**A replaced emitter is not the same emitter.** Serials start at 0 in each emitter, so a game that puts a new explosion in a pool under the same draw id would match its particles with the old one's. Each emitter therefore has a `stamp`, a random number from the seed, tick and id of its first tick, saved and hashed. Two clouds are matched only when their stamps agree.

**Births are spread over the tick.** Particles that leave together at the same speed would show as shells, one for each tick. Each new particle is born at a fraction of the tick given by its serial, and is moved by its velocity for the rest of it. The renderer hides it until the picture reaches that fraction, then moves it from its place of birth. The draw list marks only the particles of the latest tick this way, so an old one with no match is drawn where it is.

**Turbulence** is an ABC flow: the push along each axis depends only on the other two, so particles are stirred and not gathered into clumps. The waves are integer parabolas in place of sines, which are smooth and cost a few multiplications. Phase is a wrapping multiple of the position's raw bits, so it is continuous across chunks.

**Moving emitters.** `set_position` moves it, and the particles of `spawn_rate` are born along the path it took in that tick, each at its own fraction, so a fast rocket leaves a line and not dots, and smoke never shows ahead of the rocket. Bursts happen at the new place, so in the picture they can start up to a tick before the emitter arrives. `teleport` moves it without a path or inherited velocity. `set_floor_height` lets one emitter follow a character over uneven ground.

**Saves.** Position, last position, direction, floor height, config, particles, serial count, stamp, spawn credit, queued burst and whether it spawns. Loading checks the config first, then that there are at most `cap` particles, that each is younger than its lifetime and its lifetime is no longer than the config's, that serials are in order and below the count, and that the spawn credit is below one particle. All arithmetic on loaded numbers saturates or wraps, so a hostile save cannot panic.

**Hash.** Like 2D: the parameters that move particles, then the emitter's state and every particle. Look, colours and glow are left out.

**API**, with the 2D names where they exist: `new`, `tick(seed, tick, id)`, `burst`, `set_continuous`, `continuous`, `is_emitting`, `is_idle`, `len`, `is_empty`, `particles`, `particle_cap`, `config`, `position`, `set_position`, `teleport`, `direction`, `set_direction`, `set_sprite`, `hash`, `draw(&mut DrawList3d, id)`.

## Drawing

`DrawItem3d::Particles { cloud: ParticleCloud3d }`. A cloud has an origin, a stamp, a look, a blend, `lit`, `glow`, the floor to fade at, a sprite, and a `Vec<ParticleDraw3d>` (serial, offset from the origin, velocity, width, angle, colour, frame, and when in the tick it was born). An emitter with no particles pushes no item, so an empty one never widens a view. It owns its particles, as terrain owns its heights, so a tool that copies one item into another list still draws it. `cloud.bounds()` gives its centre and half size. A game can also fill a cloud itself, with serials going up; one out of order is drawn without blending.

`render_core::particles3d` turns a cloud into instances of 48 bytes: camera-relative centre and width, half-length axis and angle, colour, texture rectangle and page. It blends place, width, angle and colour with the particle of the same serial in the previous list. The floor height blends too when the clouds match. A particle not in the previous list is drawn from its birth if it is new, and otherwise where it is. `Frame3d` gets `particles`, one record for each cloud: draw id, item index, the previous item's index when it can be matched (not snapped, same stamp), the blend fraction, the cloud's origin relative to both eyes, the previous origin relative to the previous eye, and the average depth. The instances are made in the renderer, where the detail level is known, so `render_one` and `render_aov` also get the previous list.

**Order.** Alpha particles are sorted far to near inside their cloud, by a 64-bit key of depth and index so equal depths keep one order. Additive ones need no order. The cloud goes into the existing sorted transparent list at the average depth of its particles. Two clouds that pass through each other can show in the wrong order, as `Blend` items already can.

**Looks.** `soft` (a round falloff), `puff` (a round falloff broken up by noise, four of them), `streak { stretch }` (as long as `stretch` ticks of travel, always at least round) and `sprite` (an atlas sprite with frames). The first three are a 64 by 64 texture array made by integer code at start-up, so every look is one texture sample and one pipeline. They have a smooth sampler of their own; sprites use the 3D atlas sampler, which keeps pixels sharp like billboards.

**Blend.** The shader writes premultiplied colour with blend `(One, OneMinusSrcAlpha)`. Alpha writes its alpha, additive writes 0, so both share the pipeline. Fog turns alpha particles towards its colour and fades additive ones out.

**Light.** `lit` particles take the sun, the sky and ground colours and the eight point and spot lights at each corner of the quad, with a normal that leans outwards from the middle, so a puff is bright on the sun's side. A scene with no lights gets the same stand-in light the other 3D shaders use. No shadows are cast or received.

**Close to the camera** a particle fades out between one and a half and one half of its width away, which avoids a full-screen quad popping in and costs less. An orthographic camera has no such distance and skips it.

**Soft edges against solid things** are left out. They need the depth buffer read while it is attached, or copied: on a phone's tile GPU that ends the pass and writes depth to memory, and WebGL2 cannot read it in the same pass at all. It is queued. `floor.soft` covers the common case, smoke and dust cut by flat ground, for nothing: each pixel fades by its own height above the floor.

**Detail.** `DetailCost` gets `particles`, the percent drawn: 100, 100, 60, 35. Which ones are drawn comes from a hash of the serial, so a particle never flickers. The rest are made stronger to match: additive ones by a gain for the whole cloud, outside the 8-bit colour, alpha ones with `1 - (1 - a)^(1 / share)`. A cloud always keeps about 32 particles, so a lone flash or a small burst is drawn whole at every level, and the particles nearest the limit are faint, so none pops as the count changes. The level is known only to the renderer.

**Diagnostic passes and agents.** Depth, normal, id and wireframe draw particles as solid where shape times alpha is at least a tenth, with shader entry points and a layout of their own, so faded smoke hides nothing and an agent can find an emitter by id. `scene_bounds` and `spatial_check` framing use `cloud.bounds()`; for a picture of the whole scene, particles count only when nothing else is there, so rain does not push the camera away. `scene3d` turns scene nodes into draw items and reads none, so nothing there drops the new item. A `particles` node in scene files is queued.

## Steps

At most 300 changed lines of engine source each, each with tests and a LOG entry.

| Step | What |
| --- | --- |
| PT-0 | This plan |
| PT-1 | `Emitter3d` and its config: spawn, move, expire |
| PT-2 | Spread, gravity, drag, moving emitters and the hash |
| PT-3 | Shapes and `outward` |
| PT-4 | Turbulence, swirl and the floor |
| PT-5 | Save and restore |
| PT-6 | `DrawItem3d::Particles`: size, colour, spin, looks and `Emitter3d::draw` |
| PT-7 | Instances: blending between ticks, order, thinning |
| PT-8 | The renderer: textures, shader, pipeline and the sorted pass, unlit |
| PT-9 | Light, fog, the floor and the camera in the shader |
| PT-10 | Detail levels draw fewer |
| PT-11 | Diagnostic passes and agent tools |
| PT-12 | Presets: fire, smoke, sparks, magic, dust, rain, snow, explosion |
| PT-13 | The `particles_3d` preview |
| PT-14 | Docs, guide, changelog, facade exports |
| PT-15 | Flames: a look for tongues of fire, and embers |

## Tests

- Same seed gives the same hash, another seed another; a run restored from a save in the middle matches at every later tick.
- Hostile saves: a huge cap, more particles than the cap, serials out of order, an expired particle, credit out of range, extreme positions and velocities ticked without a panic.
- Each shape puts particles inside itself and sends them the right way; a burst of the cap finishes; the cap holds.
- A full emitter whose particles are replaced in one tick shows none between the old place and the new. Nor does an emitter replaced by another under the same draw id.
- A one-particle cloud is drawn at all four levels.
- Order inside a cloud, and a cloud between two see-through boxes, by pixels.
- The four levels draw fewer instances and leave the hash alone.
- The shader passes `portable_violations`, and several clouds in one picture each draw their own instances.
- A rendered capture of each look, both blends, lit and fog, checked by pixels in the right places.
- 10,000 particles: time for a tick and for building instances, printed by an example and quoted in the LOG with the machine. No test asserts a time.
