# Track B World Design

2026-12-01 · Base `fc3a546`

## Purpose

Give Lantern and future top-down games a deterministic tile world they can use from `Game::State`, `Game::tick`, `Game::hash`, and `Game::draw`. A new workspace library, `world`, depends on `fixed` and `game`. Each game owns its generator, tile meanings, palette, and draw ID allocation. The `Game` trait and existing games keep their current contracts.

## Approach

Eager chunks make reads simple, but require generating and keeping terrain that the game may never visit. TileMap caches up to 64 generated chunks and stores edits separately. A working set of more than 64 generated chunks can cause chunks to be regenerated on later reads. Games can visit new terrain on demand, and saves and hashes depend only on the seed, generator revision, and edits.

An axis-ordered move or fixed substeps would be simpler, but the first method changes the path of diagonal motion and the second ties the guarantee to step size. Use a swept AABB with exact entry times, then spend the remaining movement along any unblocked axis. Use a grid DDA for point rays so traversal follows the crossings of the segment.

## Tiles and state

- Tiles are unit squares in world space. Their coordinates are signed `i32` on each axis. A tile holds a `u16` ID and independent solid and opaque flags. The empty tile has ID zero and both flags clear. Games may assign any meaning to other combinations. World-to-tile conversion floors each axis and returns no tile when the result lies outside the grid.
- Chunks are 16 by 16 tiles in row-major storage. A tile at `(-1, -17)` is in chunk `(-1, -2)` at local cell `(15, 15)`. A nearby iterator visits a square of chunks around the supplied tile, in ascending x then y, with the square clipped at the tile grid limits. It yields owned snapshots one at a time.
- A generator is a pure function of the world seed and chunk coordinate. A game may use integer formulas for layout or `TickCtx::new(seed, 0).rand(stream, id)` for stateless generation. It supplies and maintains a generator revision, including when it changes the meaning of generated tiles.
- A diff holds the format version, seed, generator revision, and full replacement for each changed chunk. Resetting a chunk to its generated contents removes it from the diff. The serializable diff uses canonical chunk order. Loading treats unversioned JSON diffs as version 1 and rejects unsupported versions. It validates the generator revision, range, and unique chunk keys, then drops entries equal to the generated base. A snapshot clone copies edits and can regenerate cached chunks on demand.
- `TileMap::hash` writes a format tag, seed, generator revision, edit count, and each changed chunk's coordinates and tiles to `StateHasher`. Cache contents and access order are irrelevant to saves and hashes. `TileMap` serializes as its diff. Loading requires the game to supply the generator.
- The draw helper emits a `DrawItem::Rect` per colored tile in the inclusive visible rectangle. `DrawList` carries each item's `u32` ID. A game reserves an ID interval and maps it to a fixed rectangular region. A tile keeps its ID across camera moves and tile changes within that region. The reservation lets games choose IDs disjoint from their other draw items.

## Geometry

- Use `WorldPos` for world locations and `Fx` or `Vec2Fx` for local distances. Convert positions to wide integer Q16.16 coordinates for geometry. This preserves precision across chunk boundaries and at the limits of the tile grid. The outer grid edges are valid positions for boxes and segments.
- An AABB has positive width and height. AABB against AABB counts edge and corner contact, matching `fixed::Aabb::overlaps`. Tile penetration means positive-area overlap with a solid tile. A sweep reports blocking contact even at the end of a move. Face contact permits travel away from or along the wall. At the earliest impact, face contacts block their entering axes and take priority over corner contacts. If only corners are hit at that time, both axes are blocked. A single-instant graze is clear.
- The sweep accepts at most 64 world units of requested displacement per axis and a box at most 16 units wide and high. It rejects initial penetration and out-of-grid endpoints. The broad phase covers the entire swept rectangle. Exact rational comparisons find the first impact and preserve ties. At a contact, round each displacement component toward its start to whole raw units. Keep the remaining displacement on the unblocked axes and sweep again. At most two impacts can remove motion, one for each axis. This gives the no-tunnelling guarantee throughout the accepted range.
- Rays are closed segments up to 1,024 units per axis. The DDA visits every touched cell in the grid, including at endpoints, along grid lines and at corners. At equal distances choose the least tile by x then y. Raycasts hit solid tiles and return Euclidean distance from the start, rounded down to a raw `Fx` unit. Line of sight tests opaque tiles using the same traversal, so reversing the endpoints gives the same visibility. A zero-length segment tests the cells touching its point.

## Proof and scope

A test moves a box into a three-tile wall, slides along it and turns past its end. It checks raw box coordinates and a combined map and box hash on each tick. Separate tests cover high-speed impacts, boundary and corner behavior, save and restore, hash order, and stable draw IDs. Games can adopt the library in a later change. There are no new external crates.
