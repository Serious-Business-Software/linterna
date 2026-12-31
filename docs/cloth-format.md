# Cloth in a model file

A model can say which of its bones are cloth: a coat, a cloak, a skirt, a shroud, or loose strips and ribbons. Then a game needs no code that names bones or copies numbers. A modelling tool writes the cloth into the `.glb` as node extras. `cargo xtask assets` puts it into the packed `.l3d`, and a game builds `ClothRig3d` from that. This page is the reference for both files. The rules it cites are those of the cloth contract (`docs/superpowers/specs/2026-12-31-cloth-contract.md`).

It is optional. A model without cloth packs to the same bytes as before and loads as before. Limits, springs and colliders have a [page of their own](joint-rules-format.md), and the colliders that push a cloth are the `collider` of that page.

## What a tool has to make

A cloth is made of rows of bones. A row runs from the top down, each joint the child of the one before. Rows that lie side by side and are one piece of fabric are a sheet, and a ring of rows that closes is a closed sheet. A single loose strip is a sheet of one row. The mesh is weighted to these bones as to any others. The engine moves the bones, and there are no particles, pins or constraints to export.

- **The start of a row is a pin.** It goes where the animation has it. The ends of all bones in the row swing.
- **Give the rows of a sheet the same number of joints at about the same heights.** Points of the same depth are tied together. Rows of different lengths are allowed and are tied as deep as the shorter one goes.
- **Keep rows straight.** How far a joint bends counts from its angle at rest.
- **Keep the pins out of the colliders.** A pin must be further from a collider than its radius and the cloth's `radius` together. The packer warns if one is not. Only a strip that is meant to start inside a sleeve may be.
- **Strips on a limb, and the rows of a sleeve, are sheets of one row each.** Tied into one sheet they hang worse.

A knee-length coat hangs well with 16 rows of 4 joints. More than 1,024 points in a model are refused, and a row has one point more than it has joints.

## In the `.glb`

Every joint of a row has the object `cloth` in the object `linterna` in the `extras` of its node. The node must be a joint of the file's first skin, because that is the skeleton a game gets.

| Field | On | Meaning |
| --- | --- | --- |
| `sheet` | every joint | the name of the sheet, any text |
| `row` | every joint | the number of the row, a whole number. The rows of a sheet are numbered from 0 without a gap, in the order in which they lie side by side. |
| `out` | the first joint of every row, and no other | the direction away from the body, in that joint's own axes at rest. It need not have length 1, but must have a length. The engine turns it for the joints below. |
| `tail` | the last joint of a row, optional, and no other | where that joint's bone ends, in its own space. Left out or `[0, 0, 0]`, it is the place of its first child, or for a joint without children, as far again as it is from its parent. |
| `settings` | the first joint of row 0, and no other | how the whole sheet moves, below |

The name of a sheet only says which joints belong together, and is not packed. The order of the nodes does not matter.

### `settings`

`radius` and `back` are required. Every other field is optional.

| Field | Range | Meaning | Left out |
| --- | --- | --- | --- |
| `radius` | 0 to 4 | how thick the cloth is to colliders | an error |
| `back` | two of 0 to 32 | how far the cloth gets behind the animation, against `out`: at the top, and how much more for each point further down. This keeps it out of a body without colliders. | an error |
| `closed` | `true` or `false` | whether the last row is also beside row 0, as in a skirt. Such a sheet has three rows or more. | `false` |
| `groups` | a list of whole numbers from 0 to 31 | the groups of colliders that push it | `[]`, none |
| `hertz` | two of 0 to 20 | how strongly it goes back to the animation, at the top and at the hem | `[0.9, 0.4]` |
| `damping` | 0 to 60 | how fast it loses speed, per second | 2.5 |
| `gravity` | -200 to 200 | units per second squared, down in the world | 9.8 |
| `drag` | 0 to 1 | how much of the movement of the whole character it feels | 0.8 |
| `wind` | 0 to 10 | how much of the game's wind it feels | 1 |
| `bend` | 0 to 180 | degrees that a joint bends beyond its angle at rest | 25 |
| `swing` | 0 to 180 | degrees that a bone swings from where the animation has it. 180 is no bound. | 90 |
| `fold` | 0 to 1 | how close neighbouring rows get, times their distance at rest | 0.5 |
| `give` | 1 to 4 | how far apart neighbouring rows get, times their distance at rest | 1.05 |
| `shear` | 1 to 4 | how long a diagonal between two rows gets, times its length at rest | 1.1 |

A setting that is left out is that of `ClothFeel3d::cloak()` to the bit. One that is written out, even with the number in this table, can differ from it by 1/65,536, because a file is rounded to the nearest and the preset is cut off. That does not show, but the poses and hashes are then not those of a rig made in code with the preset. **To get exactly the default, leave the setting out.**

These defaults suit a coat or a cloak. **A loose strip has to say three of them itself:** `"hertz": [2, 2], "drag": 0.4, "gravity": 10`. With those of a cloak it stands out sideways. They are those of `ClothFeel3d::strip()`.

The bones do not stretch. The other bounds are what the cloth is held to in each step, and it can pass them for a moment where a collider pushes it.

### Units and size

Numbers are plain JSON numbers and are read exactly as written, not by way of a float. They are kept as the nearest 65,536th. Angles are in degrees. Directions and places are in the axes of the glTF file, as the node's own `rotation` and `translation` are. If the model is authored to face another way than the engine's, the import turns them with the rest.

`tail` is in the space of its joint. `radius` and `back` are lengths in the space in which the skin's root joint is placed. That is the units of the file, unless a node above the root joint has a scale. If one does, as the 0.01 of a model in centimetres, they are in the units below that scale.

| When the character is made at another size | |
| --- | --- |
| `radius`, `back` | scale them with it. They are 0.02 and `[0.04, 0.05]` for a character of 1.8 units, and 0.01 and `[0.02, 0.025]` for one of 0.9. |
| `translation`, `tail` and the lengths of a `collider` | scale them with it, as the whole skeleton |
| `gravity` | leave it. Scale it only if a large character should move exactly like a small one, and not look heavy. |
| `out` | a direction, so its length means nothing |
| all others | leave them |

That is why a file has to give `radius` and `back`: no value is right for every size. A thick `radius` on a small coat puts its pins inside the thighs, and it turns inside out.

`back` also depends on what presses on the cloth. A coat over legs wants `[0.04, 0.05]`. A shroud that floats round arms which press it inward hangs flat with `[0.2, 0.1]`, where the narrow one folds it into a hard panel. With the wide one a coat turns inside out more easily, and `swing` does not always bring it back.

### A coat

This is the whole JSON of a file with hips, two thighs with colliders, and a closed coat of six rows of two joints. Row 0 is in front, and the character looks toward -z. A real coat has more rows and joints, and a mesh.

```json
{
  "asset": {"version": "2.0", "extras": {"renderForward": "-Z"}},
  "scenes": [{"nodes": [0]}],
  "nodes": [
    {"name": "hips", "children": [1, 2, 3, 5, 7, 9, 11, 13], "translation": [0, 0.95, 0]},
    {"name": "thigh_l", "translation": [-0.1, 0, 0], "extras": {"linterna": {"collider": {"radius": 0.085, "to": [0, -0.44, 0], "groups": [1]}}}},
    {"name": "thigh_r", "translation": [0.1, 0, 0], "extras": {"linterna": {"collider": {"radius": 0.085, "to": [0, -0.44, 0], "groups": [1]}}}},
    {"name": "coat_0_a", "children": [4], "translation": [0, 0.07, -0.17], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 0, "out": [0, 0, -1], "settings": {"closed": true, "radius": 0.02, "back": [0.04, 0.05], "groups": [1]}}}}},
    {"name": "coat_0_b", "translation": [0, -0.27, -0.055], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 0, "tail": [0, -0.27, -0.055]}}}},
    {"name": "coat_1_a", "children": [6], "translation": [0.173, 0.07, -0.085], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 1, "out": [0.866, 0, -0.5]}}}},
    {"name": "coat_1_b", "translation": [0.039, -0.27, -0.028], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 1, "tail": [0.039, -0.27, -0.028]}}}},
    {"name": "coat_2_a", "children": [8], "translation": [0.173, 0.07, 0.085], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 2, "out": [0.866, 0, 0.5]}}}},
    {"name": "coat_2_b", "translation": [0.039, -0.27, 0.027], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 2, "tail": [0.039, -0.27, 0.027]}}}},
    {"name": "coat_3_a", "children": [10], "translation": [0, 0.07, 0.17], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 3, "out": [0, 0, 1]}}}},
    {"name": "coat_3_b", "translation": [0, -0.27, 0.055], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 3, "tail": [0, -0.27, 0.055]}}}},
    {"name": "coat_4_a", "children": [12], "translation": [-0.173, 0.07, 0.085], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 4, "out": [-0.866, 0, 0.5]}}}},
    {"name": "coat_4_b", "translation": [-0.039, -0.27, 0.028], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 4, "tail": [-0.039, -0.27, 0.028]}}}},
    {"name": "coat_5_a", "children": [14], "translation": [-0.173, 0.07, -0.085], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 5, "out": [-0.866, 0, -0.5]}}}},
    {"name": "coat_5_b", "translation": [-0.039, -0.27, -0.028], "extras": {"linterna": {"cloth": {"sheet": "coat", "row": 5, "tail": [-0.039, -0.27, -0.028]}}}}
  ],
  "skins": [{"joints": [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]}]
}
```

### Loose strips

Two ends of a belt that hang side by side and are not tied to each other. Each is a sheet of its own, with settings of its own. The left one is pushed by the left thigh.

```json
{
  "asset": {"version": "2.0", "extras": {"renderForward": "-Z"}},
  "scenes": [{"nodes": [0]}],
  "nodes": [
    {"name": "hips", "children": [1, 2, 5], "translation": [0, 0.95, 0]},
    {"name": "thigh_l", "translation": [-0.1, 0, 0], "extras": {"linterna": {"collider": {"radius": 0.085, "to": [0, -0.44, 0], "groups": [1]}}}},
    {"name": "belt_l_a", "children": [3], "translation": [-0.12, 0.05, -0.16], "extras": {"linterna": {"cloth": {"sheet": "belt_l", "row": 0, "out": [0, 0, -1], "settings": {"radius": 0.02, "back": [0.04, 0.05], "groups": [1], "hertz": [2, 2], "drag": 0.4, "gravity": 10}}}}},
    {"name": "belt_l_b", "children": [4], "translation": [0, -0.12, 0], "extras": {"linterna": {"cloth": {"sheet": "belt_l", "row": 0}}}},
    {"name": "belt_l_c", "translation": [0, -0.12, 0], "extras": {"linterna": {"cloth": {"sheet": "belt_l", "row": 0, "tail": [0, -0.12, 0]}}}},
    {"name": "belt_r_a", "children": [6], "translation": [0.12, 0.05, -0.16], "extras": {"linterna": {"cloth": {"sheet": "belt_r", "row": 0, "out": [0, 0, -1], "settings": {"radius": 0.02, "back": [0.04, 0.05], "groups": [1], "hertz": [2, 2], "drag": 0.4, "gravity": 10}}}}},
    {"name": "belt_r_b", "children": [7], "translation": [0, -0.12, 0], "extras": {"linterna": {"cloth": {"sheet": "belt_r", "row": 0}}}},
    {"name": "belt_r_c", "translation": [0, -0.12, 0], "extras": {"linterna": {"cloth": {"sheet": "belt_r", "row": 0, "tail": [0, -0.12, 0]}}}}
  ],
  "skins": [{"joints": [0, 1, 2, 3, 4, 5, 6, 7]}]
}
```

### Sheets that hang on sheets

A row can start on a joint of another sheet, as a ribbon on the hem of a coat. It is a sheet with a name of its own, and its first joint is a child of a joint of the coat. The engine moves the coat first and then the ribbon, whatever their names are. A row that hangs on its own sheet is an error, and so are sheets that hang on each other in a circle.

### Mistakes

A mistake is an error that names the node, and nothing is packed: an unknown field in `cloth` or `settings`, a missing one, one on the wrong joint, a number outside its range, a gap in the numbers of the rows, joints of a row that are not one chain, a node that is not a joint of the first skin, a bone without a length, and more than 128 sheets, 1,024 points, or 16 joints in a row.

A joint with a `cloth` has no `spring` and no `collider`. A `limit` is allowed, but the cloth is moved after limits and does not keep to it. A collider on a joint below a cloth is an error too, because the cloth moves that joint. A word as the `collider`, which is for physics, is allowed as on any node.

A pin inside a collider is a warning that names both nodes.

**A packer from before this format drops the cloth without a word.** It does not know the field, so it makes a pack without cloth, and the character moves by its animation alone. A game that needs its cloth checks that `ClothRules3d::decode(blob)?` is not empty.

## In the `.l3d`

The packed file (`L3D2`) has one more chunk with the tag `CLTH`, stored without compression. It is there only if the model has cloth. All numbers are little-endian. The chunk is a head, then the sheets, then the rows:

| Offset | Type | Head, 16 bytes |
| --- | --- | --- |
| 0 | `u16` | version, 1 |
| 2 | `u16` | 0 |
| 4 | `u32` | how many joints the first skin has, 1 to 65,536 |
| 8 | `u32` | how many sheets, 1 to 128 |
| 12 | `u32` | how many rows of all sheets together, at most 512 |

| Offset | Type | A sheet, 68 bytes |
| --- | --- | --- |
| 0 | `u32` | 1 if closed, else 0 |
| 4 | `u32` | how many rows, 1 or more |
| 8 | 2 `i32` | `hertz`, Q16.16 |
| 16 | 5 `i32` | `damping`, `gravity`, `drag`, `wind`, `radius`, Q16.16 |
| 36 | `u32` | `groups`, a bit for each: bit 0 is group 0 |
| 40 | 2 `i32` | `back`, Q16.16 |
| 48 | 2 `u32` | `bend`, `swing` |
| 56 | 3 `i32` | `fold`, `give`, `shear`, Q16.16 |

| Offset | Type | A row, 32 bytes |
| --- | --- | --- |
| 0 | `u16` | the number of its sheet |
| 2 | `u16` | first joint, in the order of the packed skin |
| 4 | `u16` | last joint |
| 6 | `u16` | 0 |
| 8 | 3 `i32` | `tail`, Q16.16. 0 if the skeleton says it. |
| 20 | 3 `i32` | `out`, Q16.16 |

An angle is a 32-bit part of a full turn, so 180 degrees is `0x80000000`. Directions and tails are in the engine's axes, turned as the rest of the model is. Sheets are in the order of the bytes of their names in UTF-8, and rows by sheet and then by their number, so one model always gives the same chunk. The joints between the first and the last of a row are found by going up from the last. Colliders are in `JNTR`, with those of springs.

The length must be exactly `16 + 68 * sheets + 32 * rows`. A reader checks that and the two counts before it reserves memory, and then every number: joints that are there and in one row at most, an `out` with a length, the ranges above, and 0 wherever this page says 0. A row has two points or more, so 512 rows are the most that 1,024 points allow. The exact count needs the skeleton, and is checked when packing and when a game builds the rig.

The rest of the file is as it was, `JNTR` included. A reader that does not know `CLTH` skips it. The model's `sim_fingerprint` covers the chunk if there is one, so two players with different cloth do not count as having the same model.

## In a game

```rust,ignore
let blob = MODELS.blobs[0];
let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(blob)?)?;
let body = BodyRules3d::decode(blob)?;
let cloth = ClothRig3d::from_rules(&rig, 60, &ClothRules3d::decode(blob)?, &body)?;
let mut state = ClothState3d::new();
// In each tick, after inverse kinematics, springs and joint limits:
cloth.step(&mut state, root, &mut pose, ClothWorld3d::default());
```

60 is the game's tick rate. A model without cloth gives a rig that does nothing.
