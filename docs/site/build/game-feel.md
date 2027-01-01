---
title: "Game feel"
weight: 130
description: "The small pieces that make hits land: screen shake, hit sparks, effects of your own type, and hit stop, all saved, hashed and replayed with the game state."
engine_version: "%%ENGINE_VERSION%%"
---

This page lists the small pieces that make hits land. Each is game state: it saves with serde, hashes with the rest, and plays back exactly in a replay.

- **Screen shake.** `ScreenShake` (in the prelude, and built into `Camera`) holds trauma from 0 to 1 that decays every tick and shakes the view by up to trauma squared times its amplitude on each axis. Add trauma on a hit (`camera.add_trauma(Fx::ONE)` for the biggest hit, less for smaller ones, or `shake.add_trauma` on a shake of your own), call `tick(tick)` once per tick, and draw through `camera.view()` (or `shake.apply(view)`). `Camera::set_shake(seed, amplitude, decay)` tunes it. The offset depends only on the seed, the tick and the trauma, so two runs shake the same way.
- **Sparks at the contact.** `EmitterConfig::hit_sparks()` is a quick radial burst of warm dots: place an `Emitter` with it at the contact and `burst` it on the hit (see [Particles](particles.md)).
- **Hit effects of your own.** `HitSparks<T, CAP>` keeps at most `CAP` short-lived effects of your own type, oldest first, in your state. `T` implements `Spark` (the tick it was born on); `push` adds one and drops the oldest when full, `expire(now, lifetime)` removes the finished ones (`lifetime` is a closure that gives each effect's length in ticks), and `iter` draws them. Call `hash_into` from your hash (it needs `T` to implement `HashState`). The cap `CAP` is part of the type, not of the saved state.
- **Rewinding a hit.** In a debug build, or a release build with the `rewind` feature, F6 pauses and scrubs back over the last 30 seconds, which is a quick way to look at a hit again (see [Moments and rewind](moments-and-rewind.md)).
- **Hit stop and slow motion.** `TimeScale` freezes or slows your update for a few ticks; see [Hit stop and slow motion](hit-stop.md), and keep the shake ticking outside its gate so it keeps going during a freeze.
