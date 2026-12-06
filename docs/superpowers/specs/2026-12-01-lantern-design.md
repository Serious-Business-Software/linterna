# Lantern: design

Status: approved by the owner on 2026-12-01 (the concept), with details as Claude's calls. A small second game for the devlog: an AI agent plays a level it has never seen through the new agent interface (rewinding, forking, reading state, taking captures). It is also a first, small taste of the survival game's vision and noise mechanics.

## The game

- **The maze:** a generated maze, in the dark.
- **The player:** carries a lantern and sees only the tiles within the lantern radius. Tiles seen before stay drawn dimly (remembered). Wanderers are drawn only while inside the radius.
- **Wanderers:** a few slow wanderers drift through the maze. Each heads for the most recent noise it heard, otherwise it wanders. If one reaches the player's tile, the run is lost.
- **Noise:** walking is quiet. Running (holding the action button) is twice as fast and makes a noise each step. Every wanderer within the noise radius, by maze distance, heads for where the noise was made.
- **Goal:** reach the exit. The result is win or lose, plus the tick count.

## Rules (Claude's calls, exact values in config)

- **Grid:** the maze is a grid of `width` by `height` cells (default 15 by 11), generated from the seed by a randomised depth-first search, so every cell is reachable and the maze is a perfect maze (one path between any two cells). Then `loops` extra walls are removed (default 6), so there are alternative routes, which forking can actually choose between.
- **Positions:** the player starts at the top-left cell, and the exit is at the bottom-right cell.
- **Movement:** it is on the grid, one cell per move. A walking move takes `walk_ticks` (default 8) and a running move takes `run_ticks` (default 4). The input axis picks the direction; a move into a wall does nothing. Input is read when a move starts.
- **Lantern:** the lantern radius is `light` cells (default 3), measured by maze distance. Light does not pass through walls.
- **Wanderers:**
  - there are `wanderers` of them (default 4), placed from the seed at least 6 cells from the start;
  - each moves one cell every `wander_ticks` (default 14);
  - with no target, it moves to a random open neighbour, avoiding the cell it just left unless that is the only one;
  - with a target, it steps along the shortest maze path to it, and forgets the target on arrival.
- **Noise:** the noise radius is `noise` cells of maze distance (default 6).
- **Randomness:** everything is integer, and all randomness goes through `TickCtx::rand`. Generation uses the counter-based rand from the seed. Same seed and inputs give the same hashes, on desktop and in the browser.
- **Events:** `noise`, `heard` (a wanderer took a target), `caught`, `escaped`.
- **Bots:** a `bot` config option makes the player a simple bot. It follows the shortest path to the exit, walking, and steps back when a visible wanderer is adjacent ahead. This gives the browser demo a self-playing mode and gives tests a baseline. Bots don't need to be good.

## Out of scope

Real lighting, sound, line of sight beyond maze distance, items, multiple levels, and scoring beyond the tick count.

## Acceptance

- The crate `lantern` implements `game::Game` (like `pong`). It is registered in `app/src/registry.rs` and in the web player.
- **Desktop and CLI:**
  - `linterna play lantern` runs it in a window with WASD or arrow keys, Shift to run, and Space to restart after the end;
  - `linterna game-run lantern --ticks N` prints a stable hash.
- **Web:** `cargo xtask web` also builds a `dist/web/lantern/` page, using the same page pattern as Pong.
- **Tests:**
  - generation is deterministic per seed, and every cell is reachable from the start;
  - walls block movement;
  - running emits noise and pulls a wanderer that is within range;
  - a wanderer outside the noise range is unaffected;
  - a catch ends the run, and so does reaching the exit;
  - a golden hash at a fixed tick for seed 1;
  - the replay verifies.
- **Draw list:** what is not lit or remembered is not drawn, which is the presentation of the darkness. It holds stable ids for the player, the exit and each wanderer.
