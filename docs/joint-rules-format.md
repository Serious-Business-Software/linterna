# Joint limits and springs in a model file

A model can say how far its joints bend and which of its bones swing, so a game does not have to copy those numbers. A modelling tool writes them into the `.glb` as node extras. `cargo xtask assets` puts them into the packed `.l3d`, and a game builds `JointLimits3d` and `SpringRig3d` from that. This page is the reference for both files. The rules it cites are those of the joint limits and springs contract (`docs/superpowers/specs/2026-12-30-joint-limits-and-springs-contract.md`).

Both are optional. A model without them packs to the same bytes as before and loads as before.

## In the `.glb`

The rules of a joint are in the `extras` of its node, in the object `linterna`, as `limit`, `spring` and `collider`. A joint can have any of them, or none. The node must be a joint of the file's first skin, because that is the skeleton a game gets. This is a shoulder, an elbow that was modelled bent, a wrist and a finger:

```json
[
  {"name": "upper_arm", "extras": {"linterna": {"limit": {
    "kind": "cone", "axis": [0, 1, 0], "swing": 80, "twist": [-45, 60], "center": [0, 0.9, 0.436]
  }}}},
  {"name": "forearm", "extras": {"linterna": {"limit": {
    "kind": "hinge", "axis": [1, 0, 0], "min": 0, "max": 150, "straight": [0, 0, 0]
  }}}},
  {"name": "hand", "extras": {"linterna": {
    "limit": {"kind": "cone", "axis": [0, 1, 0], "swing": 66, "side": [1, 0, 0], "side_swing": 30, "twist": [-10, 10]},
    "spring": {"hertz": 2, "damping": 0.6, "max_angle": 20, "parent_drag": 0.25}
  }}},
  {"name": "finger", "extras": {"linterna": {
    "limit": {"kind": "hinge", "axis": [1, 0, 0], "min": -5, "max": 90},
    "spring": {"tail": [0, 0.03, 0], "hertz": 8.5, "damping": 0.4, "gravity": 0, "max_angle": 25, "drag": 0.25, "parent_drag": 0.1, "max_twist": 0}
  }}}
]
```

Numbers are plain JSON numbers and are read exactly as written, not by way of a float. Angles are in degrees, from -180 to 180. Lengths are in the units of the file. Directions need not have length 1. All of them are in the axes of the glTF file, as the node's own `rotation` and `translation` are. If the model is authored to face another way than the engine's, the import turns them with the rest.

An unknown field, a missing one, a field that does not go with the kind, a number outside its range or a node that is not a joint of the first skin is an error that names the node, and nothing is packed.

### `limit`

| Field | For | Meaning |
| --- | --- | --- |
| `kind` | all | `"hinge"` or `"cone"` |
| `axis` | hinge | what the joint turns about, in the joint's own axes |
| `min`, `max` | hinge | how far it turns about `axis`, by the right hand. `min` is not above `max`. |
| `axis` | cone | which way the bone runs, in the joint's own axes |
| `swing` | cone | how far the bone leans from `center`, 0 to 180 |
| `twist` | cone, optional | `[min, max]` of the turn about the bone's length. Left out, it is free. |
| `center` | cone, optional | the middle of the cone, in the joint's own axes at 0. Left out, it is `axis`. |
| `side`, `side_swing` | cone, optional, both or neither | the cone reaches `side_swing` toward `side` and away from it, and `swing` square to that (JSP-24). `side` must not lie within 2 degrees of `center` or of its opposite. |
| `straight` | all, optional | the angles count from where the bone points along this direction, in the axes of the parent joint (JSP-22). `[0, 0, 0]` is the way from the parent joint to this one, which for a forearm is the upper arm. |
| `from` | all, optional | the angles count from this rotation, a unit quaternion `[x, y, z, w]` like the node's `rotation` (JSP-21) |

Without `straight` and `from` the angles count from the pose in which the file has the node, its rest. Only one of the two can be given. A hinge needs `straight` to be at least a degree off its axis, and the bone too. That depends on the skeleton, so it is an error when the game builds the limits, not when the model is packed.

A right and a left joint that are mirror images have mirrored axes. For the same numbers to mean the same bend on both, `axis` must be such that the bend is positive by the right hand on each side.

### `spring`

Every field is optional, so `"spring": {}` is a spring with the values in the last column.

| Field | Range | Meaning | Left out |
| --- | --- | --- | --- |
| `tail` | not checked | where the bone ends, in the joint's own space. `[0, 0, 0]` is the place of its first child, or for a bone at the end, as far again as it is from its parent. Give it for a bone with several children, like a hand. | `[0, 0, 0]` |
| `hertz` | 0.1 to 20 | how often it swings in a second. A game lowers it to a quarter of its tick rate at most | 3 |
| `damping` | 0.05 to 4 | how soon it comes to rest. From 1 on it does not swing past. | 0.5 |
| `gravity` | -200 to 200 | units per second squared, down in the world | 0 |
| `max_angle` | 0 to 180 | how far it gets from the animation | 60 |
| `max_twist` | 0 to 180 | how far its turn about its own length gets from the animation | 0 |
| `drag` | 0 to 1 | how much of the movement of the whole character it feels | 0.25 |
| `parent_drag` | 0 to 1 | how much of the movement of the bones above it within the character it feels | 1 |
| `radius` | 0 or more | how thick the bone is to colliders, from its start to its end, in the joint's own space (JSP-38) | 0 |
| `groups` | a list of whole numbers from 0 to 31 | the groups of colliders that push it | `[]`, none |
| `wind` | 0 to 10 | how much of the wind it feels (JSP-44) | 0 |

### `collider`

A sphere or a capsule that goes with the joint and keeps spring bones out of it, over their whole length (JSP-37 to 43 and 51). `collider` is one object, or a list of them for a joint with several. The joint needs no spring or limit of its own. The same colliders push [cloth](cloth-format.md). This is a thigh, and a coat bone that it pushes:

```json
[
  {"name": "thigh_l", "extras": {"linterna": {
    "collider": {"radius": 0.09, "from": [0, 0, 0], "to": [0, 0.42, 0], "groups": [1]}
  }}},
  {"name": "coat_l", "extras": {"linterna": {
    "spring": {"hertz": 1.2, "gravity": 5, "radius": 0.02, "groups": [1], "wind": 0.8}
  }}}
]
```

| Field | Range | Meaning | Left out |
| --- | --- | --- | --- |
| `radius` | above 0 | in the joint's own space | an error |
| `from` | not checked | the middle of the sphere or of one end of the capsule, in the joint's own space | `[0, 0, 0]` |
| `to` | not checked | the middle of the capsule's other end | the same as `from`, a sphere |
| `groups` | a list of whole numbers from 0 to 31 | the groups that it is in | `[0]` |

A word in the place of the object, such as `"convex"`, is not for springs. It says which shape physics makes of a mesh, as before, and is allowed on any node.

## In the `.l3d`

The packed file (`L3D2`) has one more chunk with the tag `JNTR`, stored without compression. Its version is its own, since nothing else in the file depends on it. All numbers are little-endian. The chunk is a head, then the limits, then the springs:

| Offset | Type | Head |
| --- | --- | --- |
| 0 | `u16` | version, 1 or 2 |
| 2 | `u16` | 0 |
| 4 | `u32` | how many joints the first skin has, 1 to 65,536 |
| 8 | `u32` | how many limits |
| 12 | `u32` | how many springs |

| Offset | Type | A limit, 72 bytes |
| --- | --- | --- |
| 0 | `u16` | joint, in the order of the packed skin |
| 2 | `u8` | kind: 0 hinge, 1 cone, 2 cone with two widths |
| 3 | `u8` | counts from: 0 the rest, 1 a rotation, 2 a direction |
| 4 | 4 `i32` | that rotation (Q2.30: x, y, z, w) or direction (Q16.16: x, y, z, then 0) |
| 20 | 3 `i32` | axis, Q16.16 |
| 32 | 3 `i32` | center, Q16.16. 0 for a hinge. |
| 44 | 3 `i32` | side, Q16.16. 0 but for kind 2. |
| 56 | `i32` | `min`, or the lower end of the twist |
| 60 | `i32` | `max`, or the upper end of the twist |
| 64 | `u32` | `swing`. 0 for a hinge. |
| 68 | `u32` | `side_swing`. 0 but for kind 2. |

| Offset | Type | A spring, 44 bytes |
| --- | --- | --- |
| 0 | `u16` | joint, in the order of the packed skin |
| 2 | `u16` | 0 |
| 4 | 3 `i32` | tail, Q16.16 |
| 16 | 5 `i32` | hertz, damping, gravity, drag, parent_drag, Q16.16 |
| 36 | `u32` | `max_angle` |
| 40 | `u32` | `max_twist` |

An angle is a 32-bit part of a full turn: 2^32 is 360 degrees. Half a turn is `0x80000000`, which as a lower end is -180 degrees and as an upper end 180. Directions and tails are in the engine's axes, turned as the rest of the model is.

Version 2 is written only if there are colliders or feels, and then has at least one of either. Its head has two numbers more, and the two lists come after the springs. Everything else is as in version 1:

| Offset | Type | More of the head |
| --- | --- | --- |
| 16 | `u32` | how many colliders |
| 20 | `u32` | how many feels |

| Offset | Type | A collider, 36 bytes |
| --- | --- | --- |
| 0 | `u16` | joint, in the order of the packed skin |
| 2 | `u16` | 0 |
| 4 | 3 `i32` | `from`, Q16.16 |
| 16 | 3 `i32` | `to`, Q16.16. The same as `from` for a sphere. |
| 28 | `i32` | `radius`, Q16.16, above 0 |
| 32 | `u32` | `groups`, a bit for each: bit 0 is group 0 |

| Offset | Type | A feel, 16 bytes: what a spring feels |
| --- | --- | --- |
| 0 | `u16` | joint, which must have a spring |
| 2 | `u16` | 0 |
| 4 | `i32` | `radius`, Q16.16, 0 or more |
| 8 | `u32` | `groups`, as above |
| 12 | `i32` | `wind`, Q16.16, 0 to 10 |

A spring whose `radius`, `groups` and `wind` are all left out or 0 gets no feel.

Limits, springs and feels are each in rising order of their joints, one for a joint at most. Colliders are in rising order of their joints too, and a joint can have several. The length of the chunk must be exactly `16 + 72 * limits + 44 * springs` in version 1 and `24 + 72 * limits + 44 * springs + 36 * colliders + 16 * feels` in version 2. A reader checks that before it reserves memory for them, and then every number: joints that are there, directions with a length, ends in order, the ranges above, unit rotations, and 0 wherever this page says 0.

The rest of the file is as it was. A reader that does not know `JNTR` skips it. One that knows only version 1 refuses version 2 when a game asks for the rules, and reads the model as before. The model's `sim_fingerprint` covers the chunk if there is one, so two players with different rules do not count as having the same model.

## In a game

```rust,ignore
let blob = MODELS.blobs[0];
let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(blob)?)?;
let rules = BodyRules3d::decode(blob)?;
let limits = JointLimits3d::from_rules(&rig, &rules.joints)?;
let springs = SpringRig3d::from_rules(&rig, 60, &rules)?;
```

A model without rules gives limits that hold nothing and springs that do nothing.
