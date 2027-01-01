# Lamp shadows contract (LS)

2026-12-31. Point and spot lights ("lamps") in a 3D scene cast shadows. Today only the sun does, so a torch shines through a wall and authors are told to keep ranges short. `DrawItem3d::Light` already has `shadows: bool`, which lamps ignore.

Status: design, nothing is built. Numbers in the table of LS-6 are first choices, to be measured in step 7 and changed there if needed. Everything here is drawing only: it never touches `Game::tick`, a state hash or a replay.

## Goals

- A lamp behind a wall does not light what is in front of it, for every kind of surface that takes lamp light.
- A scene that does not ask draws byte for byte what it drew before, and makes no pipeline, texture or pass for it.
- The cost has a fixed upper bound that follows the level of detail, and lamps that lose their place fade instead of popping.
- It runs on WebGL2, or says once that it cannot and draws lamps without shadows.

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
- **LS-4.** A game cannot read back whether shadows were drawn, because nothing about drawing comes back to a game (`game::drawing`). It chooses with LS-1, for instance from a player's graphics setting, and with `Game::drawing`. A host can ask: `port::Features` gets `lamp_shadows_3d`. The renderer tells through `take_lighting_messages`, once, when a device cannot.

## Which lamps cast

- **LS-5.** For each camera, every lamp with `shadows: true` and a range above 0 gets a score: `range * sqrt(strength) / (distance + range / 4) * inside`. `strength` is its intensity times the largest of its linear colour channels. `inside` is how deep its ball of light reaches into the view, by the side it reaches past least, divided by its radius and held between 0 and 1. So a lamp that leaves the view goes to 0 smoothly. Those with a score above 0 are ranked, ties by their place in the list, and the first `n` cast. It is found from this frame alone.
- **LS-6.** `n` is the smaller of `most` and the limit of the level of detail:

| Level | Lamps | Side of a face | Atlas | Memory |
|---|---|---|---|---|
| `Full` | 8 | 512 | 3072 x 4096 | 48 MiB |
| `High` | 8 | 256 | 1536 x 2048 | 12 MiB |
| `Medium` | 4 | 256 | 1536 x 1024 | 6 MiB |
| `Low` | 2 | 256 | 1536 x 512 | 3 MiB |

  `Quality::Reduced` gets `Medium` at most. When a side is more than the device's largest texture, the side of a face is halved until it fits. The atlas has places for `n` lamps, two side by side, whether they are there or not, so a lamp that comes on makes no texture.
- **LS-7.** When a lamp with a score was left out, and the best score left out is `c`, a lamp that casts does so with the share `clamp((score / c - 1) * 4, 0, 1)`. So a lamp has faded out before it loses its place. Without one left out the share is 1. Equal lamps at the limit all have weak shadows, which the docs say.

## The maps

- **LS-8.** A lamp has one block of 3 x 2 faces in the atlas, by its place in the draw list among those that cast. A point lamp uses the faces for +x, -x, +y, -y, +z and -z. A spot whose outer cone is up to 60 degrees from its axis uses one square of 2 x 2 faces, and a wider one is drawn like a point lamp. Its cone still cuts its light in the shader.
- **LS-9.** A face sees 90 degrees and two texels more on each side, so that the four comparisons of a pixel on its edge stay inside. Its half angle therefore has the tangent `side / (side - 4)`. A spot has the same band around its cone. The near plane is at `range / 100` and the far one at `range`.
- **LS-10.** A face that cannot matter is not drawn and is left clear: one whose frustum does not meet the camera's view, and for a wide spot one that its cone does not reach.
- **LS-11.** What is drawn into a face is found with `ClipView` on its matrix, from the boxes that parts already have. Something outside the camera's view is kept while packing only if the sun needs it or its box meets the ball of a lamp that casts. So lamps are chosen before anything is packed. Whether the sun needs a part must not change because lamps are on.
- **LS-12.** The existing shadow pipelines draw the faces. They read only `shadow_vp` of the lights uniform, so each face has a uniform buffer of that layout and a bind group, made once. The level of detail of a part is the one the camera picked. Clusters are cut for each face.
- **LS-13.** Casters are those of the sun: shapes, terrain, packed, skinned, generated and rigged meshes, fields, blobs, and billboards. A spherical or cylindrical billboard is turned to face the lamp, with a draw uniform of its own for each lamp that reaches it. Clouds of splats cast nothing from lamps, because their shadow pipeline takes the light to be parallel. The docs say so.

## In the shaders

- **LS-14.** The lit frame layout gets three bindings after its four: the atlas as `texture_depth_2d`, the comparison sampler, and a uniform with 48 faces. A face is its matrix, its rectangle in the atlas, and the size of a texel at distance 1: 96 bytes, so 4.5 KiB in all. Without lamp shadows they are bound to a 1 x 1 texture and an empty buffer, since the layout is the same.
- **LS-15.** The third and fourth number of a light's `spot_extra`, now always 0, are 1 plus its first face, and its share (LS-7). 0 means that it casts nothing, and the shader then reads no map.
- **LS-16.** `derive` takes the light of a list through one function, `lamp_light(light, at, n)`, which multiplies its strength by what the map lets through. This is the only place: no loop over lights is written anew. The text for `n` is that of each shader. Splats have none there, and use the way to the lamp and the depth that `sun_on` uses to get out of their own shadow.
- **LS-17.** The point that is looked up is moved along `n` by `1.5 * texel * distance * (1.25 - max(dot(n, l), 0))`. The face is chosen from the moved point. Four `textureSampleCompareLevel` half a texel to each side are averaged. `Level` is needed because this runs in a loop over lights and, for particles and splats, in the vertex shader. A billboard moves its point toward the lamp by half its width too, or its own turned square would darken half of it.
- **LS-18.** The survey for light between surfaces sees shadowed lamps as well, so a wall in shadow hands on no light.
- **LS-19.** Every derived shader passes `portable_violations`. The atlas is not bound while it is drawn into.

## Maps that are kept

- **LS-20.** A face can be kept from the last frame only if drawing it again would give the same bits. The docs promise that a frame looks the same whatever came before, and that stays true. So a face has a key: the lamp's place in the block, its matrix, and for every caster its mesh, level, and matrix **relative to the lamp**, bit for bit. Same place and same key: it is not drawn.
- **LS-21.** Matrices relative to the camera change whenever the camera moves, so for a face whose casters are all shapes, terrain or packed meshes without clusters, the matrices are made relative to the lamp, from the exact places of both (`WorldPos3::delta_raw`), and something that did not move between two ticks gives the same bits at every `alpha`. A face with any other caster is drawn every frame, relative to the camera. Which of the two it is depends on this frame alone.
- **LS-22.** Only frames with one camera keep faces. With more, each camera fills the atlas in turn. A face is cleared by a triangle at depth 1 inside its own rectangle.
- **LS-23.** This part is built after step 7 has measured the rest. If in the still room there it would save less than a quarter of what lamp shadows cost, the numbers go to Aaron before it is built or dropped.

## Tests that decide

Pictures are small and drawn without a window, on the software GPU of the gate too.

1. The same list with `set_lamp_shadows` never called is byte for byte that of the parent, with and without `set_lighting`, and the lamp stats are 0.
2. A wall between a spot and a floor: the floor behind it is as dark as without the lamp, and beside it as bright as without shadows. The same for a point lamp with a wall on each of its six sides.
3. A point lamp in a closed room: no line is seen where two faces meet, and nothing outside the room is lit.
4. A floor, a ramp and a ball with nothing between them and the lamp are as bright as without shadows, within 2 of 255, at a close and a far lamp.
5. Each kind of receiver is darkened, and each kind of caster of LS-13 casts. A caster outside the view casts into it.
6. Nine equal lamps on a path: moving the camera in small steps never changes a pixel by more than a small bound at the moment the choice changes.
7. Each face is drawn or not as LS-10 says, and a picture with every face forced on is the same byte for byte.
8. Two cameras each give the picture that they give alone.
9. With kept maps on and off, a run of frames with moving and still things is the same byte for byte, in order, in reverse and after a jump.
10. Every derived shader is portable. The web render check draws a lamp shadow in a real browser, and its result is written down.

## Steps

Each is one gated commit of at most 300 lines outside tests, with a test that fails first.

1. `LampShadows3d` and the setter (LS-1), and `port::Features::lamp_shadows_3d`, false until step 4.
2. Choosing lamps, shares, blocks and face matrices (LS-5 to LS-10), as plain functions in `render_core` without a GPU.
3. Shaders and layout (LS-14 to LS-17, LS-19), with nothing in the maps, so pictures do not change.
4. Atlas and passes for spots: shapes, terrain and packed meshes, with culling (LS-11, LS-12).
5. Point lamps and wide spots.
6. Skinned, rigged, generated, field and blob casters, then billboards, and the other receivers (LS-13, LS-18). Two commits if it is too long for one.
7. An example that measures a torch-lit room with still and with moving things, for 1 to 8 lamps at each level, and the table of LS-6 settled from it.
8. Kept maps (LS-20 to LS-23). Two commits: matrices relative to the lamp, then keeping.
9. The docs: `lighting.md`, `drawing.md`, `known-gaps.md` and the changelog, and the web render check.

## Sharper sun shadows

Splitting the sun's one map into several for near and far is the next contract, not this one. It changes how the sun's map is fitted, which today covers all casters and not the view, and shares only the sampling with this. It starts when step 7 has shown what a phone can carry.

## Risks

- **No phone, browser or Android device has drawn this.** The limits for them are guesses until step 7 runs there. The table is one place to change.
- Each face draws its casters again. Eight point lamps in one crowded room are up to 48 passes over it. LS-10, LS-11 and short ranges are what keep that down, and `view_stats` counts it.
- One-sided walls seen from behind cast nothing, as with the sun, since the pipelines hide the backs of triangles.
- The first frame with the setting makes lit pipelines, as `set_lighting` does now. The docs already say to turn that on while a level loads.
