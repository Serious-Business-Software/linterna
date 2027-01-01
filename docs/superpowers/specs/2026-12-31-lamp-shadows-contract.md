# Lamp shadows contract (LS)

2026-12-31. Point and spot lights ("lamps") in a 3D scene cast shadows. Today only the sun does, so a torch shines through a wall and authors are told to keep ranges short. `DrawItem3d::Light` already has `shadows: bool`, which lamps ignore.

Status: built, all 13 steps; `docs/LOG.md` has an entry for each. Changed after a first review, which rejected it for LS-10 and LS-11, and after a second, which approved it with the fixes that are now in. The table of LS-6 was measured in step 10 and kept. Everything here is drawing only: it never touches `Game::tick`, a state hash or a replay.

## Goals

- A lamp behind a wall does not light what is in front of it, for every kind of surface that takes lamp light.
- A scene that does not ask draws byte for byte what it drew before, and makes no pipeline, texture or pass for it. A scene with `set_lighting` alone gets the 1 x 1 texture and the small buffer of LS-14, and nothing else.
- The cost has a fixed upper bound that follows the level of detail, and lamps that lose their place fade instead of popping.
- It runs wherever a scene with more light runs, WebGL2 too. It needs nothing of a device that the sun's shadow does not.

Outside this contract: coloured shadows through glass, area lights with wide soft edges, shadows from lamps in fog, and sharper sun shadows over long distances (see the end).

## Approaches

| Way | For | Against |
|---|---|---|
| **One depth atlas, chosen** | One 2D depth texture, as the sun's. Spots and points share it. The pipelines that draw into the sun's map draw into it unchanged | Six faces for a point lamp, and a guard band at their edges |
| Cube maps, one for each point lamp | The hardware finds the face and filters over its edges | An array of them does not exist in WebGL2, so each lamp takes a binding, and spots need a second way |
| Rays through the depth of the picture | No maps, nothing drawn twice | A wall outside the picture or behind something casts nothing, so light still comes through walls. It fails the first goal |

Shadows are in the shaders of scenes with more light (`lit::derive`) only. Putting them in the ordinary shaders too would change those for every game and break the second goal.

## For a game

- **LS-1.** `DrawList3d::set_lamp_shadows(LampShadows3d)` turns them on for this frame. Without it `shadows: true` on a lamp does nothing, as today. `LampShadows3d` is `#[non_exhaustive]` with one field, `most: u8`, how many lamps of a camera's view cast at the same time, and `Default` has 8. `LampShadows3d::new(most)` makes one. 0 is the same as not calling it. `clear` and `is_empty` of the list know it.
- **LS-2.** A scene with lamp shadows and without `set_lighting` is drawn as with `Lighting3d::LIGHTS_ONLY`, which has the shaders that this needs.
- **LS-3.** Only lamps with `shadows: true` cast, and only things with `cast_shadows: true` are cast. A lamp inside its own lantern needs `cast_shadows: false` on the lantern. Things nearer to a lamp than a hundredth of its range cast nothing.
- **LS-4.** A game cannot read back whether shadows were drawn, because nothing about drawing comes back to a game (`game::drawing`). It chooses with LS-1, for instance from a player's graphics setting, and with `Game::drawing`. `port::Features` gets no new field: its only renderer draws no 3D, so nobody could set it. A port that draws 3D adds one. `Renderer3d::lamp_shadow_stats` says for tests and measurements how many lamps cast, how many faces were drawn, skipped and kept, and the bytes of the atlas.

## Which lamps cast

- **LS-5.** For each camera, a lamp can cast when it has `shadows: true`, shines in that camera's view (it is among the 128 of `light_cells`), and has a range and a strength above 0. `strength` is its intensity times the largest of its linear colour channels. Its score is `range * sqrt(strength) / (distance + range / 4) * inside`. `inside` is how deep its ball of light reaches into the view, by the side it reaches past least, divided by its radius and held between 0 and 1. So a lamp that leaves the view goes to 0 smoothly. Those with a score above 0 are ranked, ties by their place in the list, and the first `n` cast. It is found from this frame alone. A lamp whose ball is outside the view casts nothing, also on a particle or splat whose middle is outside while its edge is seen.
- **LS-6.** `n` is the smaller of `most` and the limit of the level of detail:

| Level | Lamps | Side of a face | Atlas | Memory |
|---|---|---|---|---|
| `Full` | 8 | 512 | 3072 x 4096 | 48 MiB |
| `High` | 8 | 256 | 1536 x 2048 | 12 MiB |
| `Medium` | 4 | 256 | 1536 x 1024 | 6 MiB |
| `Low` | 2 | 256 | 1536 x 512 | 3 MiB |

  Step 10 measured these on an Apple M4 Pro, where the most lamps of a level cost the graphics card 1.9, 1.6, 1.2 and 0.6 ms, from `Full` to `Low`, and the processor 0.5, 0.6, 0.3 and 0.2 ms. Each lamp costs about the same as the one before, and `High` saves mostly memory. So the table stayed as it was first chosen. Nothing was measured on a phone, where the same table may cost several times as much; a lower row there is a change of numbers only.

  `Quality::Reduced` gets `Medium` at most. When a side is more than the device's largest texture, the side of a face is halved until it fits. The atlas has places for `n` lamps, two side by side, whether they are there or not, so a lamp that comes on makes no texture. It is always two blocks wide, and `n / 2` rounded up high.
- **LS-7.** When a lamp with a score was left out, and the best score left out is `c`, a lamp that casts does so with the share `clamp((score / c - 1) * 10, 0, 1)`. So a lamp has faded out before it loses its place. Without one left out the share is 1. A lamp whose share is 0 would cast nothing that can be seen, so it gets no maps and no block. The price: lamps within a tenth of `c` have weak shadows, and lamps exactly equal to it have **none**. Nine equal lamps at equal distances therefore all shine through walls. No rule with a fixed number of places can avoid both that and popping. A test pins it, and the docs tell authors to mark only the lamps that matter and to vary their strength.

## The maps

- **LS-8.** A lamp has one block of 3 x 2 faces in the atlas, by its place in the draw list among those that cast. A point lamp uses the faces for +x, -x, +y, -y, +z and -z. A spot whose outer cone is up to 60 degrees from its axis uses one square of 2 x 2 faces, and a wider one is drawn like a point lamp. Its cone still cuts its light in the shader. A cone narrower than 1 degree has the map of 1 degree, and a spot without a direction casts nothing. No face matrix mirrors, or the pipelines would hide the wrong sides.
- **LS-9.** A face sees 90 degrees and two texels more on each side, so that the four comparisons of a pixel on its edge stay inside. Its half angle therefore has the tangent `side / (side - 4)`. A spot has a band of `1.875 / cos(outer)^2 + 1` texels around its cone, rounded up, since its point is moved after the cone is known. Every lookup is also held inside the rectangle of its face, half a texel from the edge, and the depth it compares is at most 1. The near plane is at `range / 100` and the far one at `range`.
- **LS-10.** A face that no lookup can reach is not drawn and is left clear. That is so when the lamp and the four far corners of the face's pyramid (at `range` and the largest move along its axis, so it holds the whole part of the ball) are all outside the same side of the camera's view, moved out by the largest move of LS-17 along `n`. For a wide spot it is also so when its cone, wider by the band, does not reach the face. In a frame with lit particles or splats that take light, which are looked up at their middles, only the second reason counts.
- **LS-11.** Lamps are chosen before anything is packed, so the lists of `light_cells` are worked out there too, and only uploaded where they are now. The functions of step 2 take the lamps that `light_cells` kept, since `render_core` cannot see `render`. Packing keeps a part outside the view if the sun casts at all, as today, or if the part's box meets the ball of a lamp that casts. The two reasons are two flags. What the sun's map is fitted to is filled for every caster before any is skipped, as today. After packing, the sun's list is filtered with its `CastView` as today, and the list of each face with `ClipView` on its matrix, from casters that the sun's filter has not used up. So lamps never change the sun's map.
- **LS-12.** The shaders of the sun's shadow draw the faces. They read only `shadow_vp` of the lights uniform, so each face has a uniform buffer of that layout and a bind group with the camera's, made once. Lamps stand on both sides of walls, so parts with `double_sided` are drawn into faces with pipelines that hide no side, made when lamp shadows are on and that kind of thing is first drawn. The sun keeps its own. The level of detail of a part is the one the camera picked. Clusters are cut for each face.
- **LS-13.** Casters are those of the sun: shapes, terrain, packed, skinned, generated and rigged meshes, fields, blobs, and billboards. A spherical or cylindrical billboard is turned to face the lamp, with a draw uniform of its own for each lamp that reaches it. Clouds of splats cast nothing from lamps, because their shadow pipeline takes the light to be parallel. The docs say so.

## In the shaders

- **LS-14.** The lit frame layout gets three bindings after its four: the atlas as `texture_depth_2d`, the comparison sampler, and a uniform with 48 faces. A face is its matrix, its rectangle in the atlas, and the size of a texel at distance 1: 96 bytes, so 4,608 in all. Without lamp shadows they are bound to a 1 x 1 texture and a buffer of 4,608 zeros, since a smaller one is refused. Every group with these bindings, `Active::group` and the three of `Near`, is made again when the atlas is made, changes size or goes.
- **LS-14a.** The matrix of a face is relative to the lamp, always. The shader looks up `at - light.point_pos.xyz`, moved as in LS-17. The matrix in the uniform of LS-12 is the same one for casters placed relative to the lamp (LS-21), and that one times a move by minus the lamp's place for casters placed relative to the camera.
- **LS-15.** The third and fourth number of a light's `spot_extra`, now always 0, are 1 plus its first face, and its share (LS-7). 0 means that it casts nothing, and the shader then reads no map. A spot has one square when the rectangle of its first face is two faces wide, and six faces otherwise. The shader asks that, and compares no angles.
- **LS-16.** `derive` takes the light of a list through one function, `lamp_light(light, at, n)`, which multiplies its strength by what the map lets through. This is the only place: no loop over lights is written anew. The text for `n` is that of each shader. Splats have none there, so theirs is `lamp_light(light, s)`, which takes the way to the lamp for `n`. It does not go out of its own shadow as `sun_on` does, since clouds are in no map of a lamp (LS-13), and doing so lost the shadows of things that touch the cloud (found in the review).
- **LS-17.** The point that is looked up is moved along `n` by `1.5 * texel * distance * (1.25 - max(dot(n, l), 0))`. Then it is moved half a texel straight toward the lamp: where a floor meets a wall, the way along `n` stays in the plane of the wall, and a pixel there came out dark (found in step 7). The face is chosen from the moved point. Four `textureSampleCompareLevel` half a texel to each side are averaged. `Level` is needed because this runs in a loop over lights and, for particles and splats, in the vertex shader. A billboard's point is also moved toward the lamp, or its own turned square would darken it: by half its diagonal when spherical, half its width over the length of the level part of `l` when cylindrical (its square only turns about the upright axis, so a steep way to the lamp leaves it slowly) but no further than to where that way passes its upper or lower edge by a texel and a half, as the lamp sees them (without this a lamp nearly overhead shone on it through a roof, found in the review), nothing when fixed or when the billboard does not cast, since its square is then in no map, and never more than nine tenths of the way. This comes after the move along `n` and goes straight toward the lamp, so it never changes the face. Half the width or half the diagonal is in the fourth number of its `normal_cols[2]`, now 0 and unread, below 0 for a cylindrical one. Round things are made of flat parts, so near the edge of their lit side they can darken themselves. That is accepted where `dot(n, l)` is under 0.2, and the docs say so.
- **LS-18.** The survey for light between surfaces sees shadowed lamps as well, so a wall in shadow hands on no light.
- **LS-19.** Every derived shader passes `portable_violations`. The atlas is not bound while it is drawn into.

## Maps that are kept

- **LS-20.** A face can be kept from the last frame only if drawing it again would give the same bits. The docs promise that a frame looks the same whatever came before, and that stays true. So a face has a key: its place in the atlas, its matrix, and for every caster, in the order of the list, its mesh, part, level, whether it is double sided, and matrix **relative to the lamp**, bit for bit. The order in which casters are drawn changes with the camera, but never the depth that comes out. For terrain the mesh is the number of its upload: its draw id and revision are not enough, since diagnostic pictures make the renderer forget a ground while the atlas still has it. For a packed model it is the key of the renderer's cache, whose entries are never replaced. If that changes, the key needs a counter. A face that was skipped has the key of an empty one. All keys go when the atlas is made again and in a frame without lamp shadows. Same place and same key: it is not drawn. `Renderer3d::keep_lamp_maps` turns this off for tests and measurements, and it is off in a `Capturer`, whose pictures need not follow each other.
- **LS-21.** Matrices relative to the camera change whenever the camera moves, so for a face whose casters are all shapes, terrain or packed meshes without clusters, the matrices are made relative to the lamp, in a draw uniform more for each such caster and lamp, from the exact places of both. `Frame3d` keeps the places of casters and lamps in both ticks for this, and `rel_lerp` takes the lamp as the eye. Something that did not move between two ticks then gives the same bits at every `alpha`. Beyond 256 units from the lamp a rounding can differ, which draws the face again and never gives a wrong picture. A face with any other caster is drawn every frame, relative to the camera. Which of the two it is depends on this frame alone.
- **LS-22.** The keys say what the atlas holds at that moment, so they also hold from one camera to the next, and no rule for frames with more cameras is needed. Each camera still fills the atlas in turn, and takes what the one before it left that is the same. A face is cleared by a triangle at depth 1 inside its own rectangle. When nothing in the atlas stays, all of it is cleared at once, which costs less.
- **LS-23.** This part is built after step 10 has measured the rest. If in the still room there it would save less than a quarter of what lamp shadows cost, the numbers go to the owner before it is built or dropped. Step 10 found that filling the maps of the still room takes 33 to 44% of what lamp shadows cost the graphics card, and 53 to 77% of what they cost the processor, so it is worth building. With it built, the still room spends 37 to 68% less of the graphics card's time on lamp shadows and 62 to 73% less of the processor's, comparing included. Where balls roll in most maps it makes no clear difference, but for the 48 MiB of `Full`, where it costs about 0.1 to 0.2 ms, most likely to load the atlas. With very many casters the processor tells more: 4000 boxes under 8 lamps took 12.6 ms with every map anew and 4.9 kept when all kept still, and 13.1 and 15.3 ms when all moved.

## Tests that decide

Pictures are small and drawn without a window, on the software GPU of the gate too.

1. Without `set_lamp_shadows`, a list whose lamps have `shadows: true` is byte for byte the one where they have `false`, with and without `set_lighting`, and the stats are 0. The ordinary shader texts do not change. That `set_lighting` scenes look as on the parent is compared by hand on one machine in step 3, against its parent, and again in step 4 against the commit before step 3, and written in the LOG.
2. A wall between a spot and a floor: the floor behind it is as dark as without the lamp, and beside it as bright as without shadows. The same for a point lamp with a wall on each of its six sides.
3. A point lamp in a closed room: no line is seen where two faces meet, and nothing outside the room is lit.
4. A floor, a ramp and a ball with nothing between them and the lamp are as bright as without shadows, within 2 of 255, at a close and a far lamp, where `dot(n, l)` is above 0.2. A lit billboard of 1 by 3, spherical and cylindrical, is not darkened by itself under a lamp right above it and one at (1, 3, 1).
5. Each kind of receiver is darkened, and each kind of caster of LS-13 casts. A caster outside the view casts into it. A double-sided wall casts from both sides. Turning lamps on leaves the sun's shadow in the picture as it was.
6. Nine lamps on a path: moving the camera in small steps never changes a pixel by more than a small bound at the moment the choice changes. Nine exactly equal ones have no shadows, and eight have all.
7. Each face is drawn or not as LS-10 says, and a picture with every face forced on is the same byte for byte, also with lit particles and with a face that is only reached by the move of LS-17.
8. Two cameras each give the picture that they give alone.
9. With kept maps on and off, a run of frames with moving and still things is the same byte for byte, in order, in reverse and after a jump. One terrain takes the place of another with the same revision in it.
10. Every derived shader is portable. The web render check draws a lamp shadow in a real browser, and its result is written down. It did in step 13, in headless Chrome with WebGL2 on a software device: the picture is the native one but for a few pixels at edges, and still maps are kept there too.

## Steps

Each is one gated commit of at most 300 lines outside tests, with a test that fails first.

1. `LampShadows3d` and the setter (LS-1).
2. Choosing lamps, shares, blocks and face matrices relative to the lamp (LS-5 to LS-10), as plain functions in `render_core` without a GPU.
3. Shaders and layout (LS-14 to LS-17, LS-19), and a scene with lamp shadows alone drawn with the lit shaders (LS-2). The first failing tests are on the derived texts and on LS-2. Nothing is in the maps yet.
4. Two reasons for a caster and lists for each face (LS-11), tested by counts, with the sun's counts and pictures as they were.
5. Atlas, groups, stats and passes for spots: shapes and terrain, then packed meshes with clusters (LS-12). Every receiver of LS-16 and the survey (LS-18) is tested here, since they all work at once.
6. Pipelines that hide no side.
7. Point lamps and wide spots.
8. Skinned, rigged, generated, field and blob casters.
9. Billboards as casters, and their move as receivers.
10. An example that measures a torch-lit room with still and with moving things, for 1 to 8 lamps at each level, and the table of LS-6 settled from it.
11. Casters relative to the lamp (LS-21).
12. Kept faces (LS-20, LS-22). Steps 11 and 12 wait for LS-23.
13. The docs: `lighting.md`, `drawing.md`, `known-gaps.md` and the changelog, and the web render check.

A step that grows past its limit is split where a sentence above has a comma.

## Sharper sun shadows

Splitting the sun's one map into several for near and far is the next contract, not this one. It changes how the sun's map is fitted, which today covers all casters and not the view, and shares only the sampling with this. It starts when step 10 has shown what a phone can carry.

## Risks

- **No phone or Android device has drawn this**, and a browser only a small scene. The limits for them are guesses until the example of step 10 runs there. The table is one place to change.
- Each face draws its casters again. Eight point lamps in one crowded room are up to 48 passes over it. LS-10, LS-11 and short ranges are what keep that down, and `view_stats` counts it.
- One-sided walls seen from behind cast nothing, as with the sun, since the pipelines hide the backs of triangles. Give walls a thickness or `double_sided`.
- The first frame with the setting makes lit pipelines, as `set_lighting` does now. The docs already say to turn that on while a level loads.
