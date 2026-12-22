---
title: "Platformer jumps"
weight: 110
description: "Give a platformer coyote time, jump buffering, variable jump height and a heavier fall with Jump and JumpConfig, so the game only moves and collides its player."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers `Jump` and `JumpConfig` (both in the prelude, from `linterna::game::platformer`), which give any platformer the jump touches that make it feel good, so a game only moves and collides its player:

- Coyote time: a jump still works for `coyote_ticks` ticks after running off a ledge (6 by default), once.
- Jump buffering: a press up to `buffer_ticks` ticks before landing jumps on landing (7 by default). Holding jump through a landing does not jump again.
- Variable height: letting go while the jump still rises faster than `cut_speed` cuts it to that speed, so a tap hops and a hold jumps high.
- A heavier fall: `fall_gravity` applies when still or falling, `rise_gravity` going up, capped at `max_fall`.
- An optional hang at the top: while jump is held in the air and the vertical speed is within `apex_speed` of zero, gravity is `apex_gravity`. It is off (`apex_speed` 0) by default.

Speeds are world units per tick, positive up. The defaults are a jump in tiles at 60 ticks a second, about three tiles high, with 6 ticks of coyote time and 7 of buffering. `JumpConfig` is `serde(default)`, so a config file sets only what it changes (unknown keys are an error), with fixed-point fields as raw integers (`65536` is one). Keep one `Jump` per player in your state; it saves with serde and hashes with `h.write(&self.jump)`.

Each tick, tell it whether the player stood on the ground after last tick's move, whether jump is held and the vertical speed, and move by the speed it gives back:

```rust,fragment
use linterna::game::serde_fx;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player {
    #[serde(with = "serde_fx::vec2")]
    pos: Vec2Fx,
    #[serde(with = "serde_fx::vec2")]
    vel: Vec2Fx,
    on_ground: bool,
    jump: Jump,
}

fn tick_player(p: &mut Player, config: &JumpConfig, input: PlayerInput, ctx: &mut TickCtx) {
    let held = input.buttons & buttons::ACTION != 0;
    let step = p.jump.step(config, p.on_ground, held, p.vel.y);
    p.vel.y = step.vy;
    if step.jumped {
        ctx.emit("jump", 0, 0);
    }
    // Move by p.vel and collide as before (for example with `world::move_box`), then set p.on_ground
    // to whether the player now stands on something.
}
```

`can_jump`, `buffered` and `rising` read the state for animation or a debug overlay. A game that is y-down negates the speed it passes in and gets back. `crates/game/tests/platformer_jump.rs` checks the exact windows and heights.
