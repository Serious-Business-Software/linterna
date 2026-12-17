# The `.skel.json` skeleton format

A `.skel.json` file holds one skeleton for Linterna's `skel` crate: its bones, slots, skins with their attachments, animations, IK constraints and events. It is the only skeleton format the runtime reads. The Spine and DragonBones importers write it, and an agent or a person can write it by hand. This page is the reference for version 1; the rules it cites are those of the skeletal animation contract (`docs/superpowers/specs/2026-12-17-skeletal-animation-contract.md`).

## Numbers and units

Every number in the file is a JSON integer. A fraction (`1.5`) or an exponent (`1e3`) is an error, so the file means the same thing on every machine.

| Kind | Unit | Example |
| --- | --- | --- |
| Length, position, offset | raw Q16.16: 65536 is one world unit | `"x": 98304` is 1.5 units |
| Angle | degrees as raw Q16.16: 65536 is one degree; counterclockwise, x axis is 0 | `"rotation": 5898240` is 90 degrees |
| Scale | raw Q16.16 factor: 65536 is 1 | `"scale_x": 131072` doubles |
| Time | integer microseconds | `"time_us": 500000` is half a second |
| Colour channel | 0 to 255 | `{"r": 255, "g": 128, "b": 0, "a": 255}` |
| Texture coordinate | 0 (left or top edge of the frame) to 65535 (right or bottom edge) | `[32768, 65535]` |
| Weight | raw Q16.16; a vertex's weights sum to exactly 65536 | `[2, 0, 32768, 65536]` |
| Index | a position in the file's own lists (bones, slots, skins, IK constraints, events) | `"bone": 3` |

The world is y-up: positive y is up, positive rotation is counterclockwise.

## Canonical text

The engine writes the file canonically: fields in the order listed below, no whitespace, optional fields and linear curves left out, and every other field written, defaults included. Reading the canonical text and writing it again gives the same bytes. Files may be pretty-printed and may leave out the fields marked "default" below; the engine reads them the same. Any field not listed here is an error.

The skeleton's fingerprint (rule 4) is a 64-bit hash of the canonical text, followed, once the game binds the skeleton to its atlas, by each bound image's frame rectangles and the page bytes of every atlas the images use. It is not written to the file. Two skeletons whose canonical texts differ in any value have different fingerprints; whitespace and field omissions that read the same do not change it.

## Top level

| Field | Type | Notes |
| --- | --- | --- |
| `version` | integer | `1` |
| `name` | string | the skeleton's name, used by saves and the agent tools |
| `source` | string, optional | the importer and source format version, such as `"spine 4.2.40"`; absent for files written directly |
| `bones` | list of bones | default empty; parent before child, the root first |
| `slots` | list of slots | default empty; the setup draw order, back to front |
| `skins` | list of skins | default empty; the first is the default skin and is named `default` |
| `animations` | list of animations | default empty; sorted by name when read |
| `ik` | list of IK constraints | default empty; applied in this order |
| `events` | list of event definitions | default empty |

## Bones

| Field | Type | Notes |
| --- | --- | --- |
| `name` | string | unique among bones |
| `parent` | index, optional | a lower bone index; absent only for bone 0, the root |
| `length` | length | the bone's length along its x axis (for IK and debug drawing) |
| `setup` | local transform | default the identity |
| `inherit` | string | default `"normal"`; one of `normal`, `only_translation`, `no_rotation`, `no_scale` (rule 6) |

A local transform is an object with `x`, `y` (lengths), `rotation` (angle), `scale_x`, `scale_y` (scales), `shear_x`, `shear_y` (angles). Any field left out takes the identity's value (0, or 65536 for the scales). It applies, in order: scale, then shear (the x axis turned by `shear_x` and the y axis by `shear_y`), then rotation, then translation.

The inherit modes decide what a bone takes from its parent's world transform. The bone's world translation is always the parent's transform applied to `(x, y)`. Its linear part is: `normal`, the parent's linear part times the local one; `only_translation`, the local one alone; `no_rotation`, the parent's scale only (the length of its first column, and its determinant's magnitude divided by that), times the local one; `no_scale`, the parent's rotation (the angle of its first column, with a reflection when its determinant is negative), times the local one.

## Slots

| Field | Type | Notes |
| --- | --- | --- |
| `name` | string | unique among slots |
| `bone` | index | the bone the slot follows |
| `color` | colour | the slot's tint, as `{"r", "g", "b", "a"}` |
| `attachment` | string, optional | the setup pose's attachment name, looked up in the skins (rule 9); absent shows nothing |

## Skins and attachments

A skin is `{"name": string, "attachments": [entry, ...]}`. Each entry is `{"slot": index, "name": string, "attachment": attachment}`; the engine writes entries in (slot, name) order, and a repeated (slot, name) pair in one skin is an error. A slot's attachment named `n` is looked up from the last skin of the skeleton's skin set back to `default` (rule 9).

An attachment is an object with exactly one of these keys:

- `region`: one image as a quad. `sprite` (the image's name in the game's atlas), `frame` (integer), `local` (a local transform in the slot bone's space; the quad's centre and turn), `half` (`[w, h]`, the half extents in lengths), `color`.
- `mesh`: a textured triangle list. `sprite`, `frame`, `uvs` (one `[u, v]` per vertex), `triangles` (`[[i, j, k], ...]`, vertex indices), `vertices` (below), `hull` (the number of vertices on the outline, first in the list), `color`.
- `point`: a position and angle in the slot bone's space, such as a muzzle. `x`, `y` (lengths), `rotation` (angle).
- `bounding_box`: a polygon for hit tests. `vertices` (below).

Mesh and bounding box vertices are one of:

- `{"plain": [[x, y], ...]}`: positions in the slot bone's space.
- `{"weighted": [[[bone, x, y, weight], ...], ...]}`: per vertex, one to four influences, each a bone index, a position in that bone's space and a weight. Each vertex's weights are positive and sum to exactly 65536.

## Animations

An animation is `{"name": string, "duration_us": integer, "timelines": [timeline, ...]}`. A timeline is an object with exactly one of these keys; every numeric timeline holds one channel, so each channel has its own keys and curves.

| Key | Fields | Values |
| --- | --- | --- |
| `bone` | `bone` (index), `channel`, `keys` | `channel` is `rotate`, `x`, `y`, `scale_x`, `scale_y`, `shear_x` or `shear_y`. Rotation, translation and shear values are added to the setup value; scale values multiply it (65536 keeps it). Rotation interpolates numerically, so 0 to 350 degrees turns 350 degrees. |
| `color` | `slot`, `channel`, `keys` | `channel` is `r`, `g`, `b` or `a`; values 0 to 255 multiply the slot's setup colour (`setup * value / 255`). |
| `attachment` | `slot`, `keys` | keys are `[time_us, name or null]`; stepped. |
| `deform` | `slot`, `skin` (index), `attachment` (name), `keys` | each key is `{"time_us", "offsets": [[x, y], ...], "curve"}` with one offset per mesh vertex, in the slot bone's space for a plain mesh and in skeleton space for a weighted one. |
| `draw_order` | `keys` | keys are `[time_us, [slot, ...] or null]`: the full order, back to front, or `null` for the setup order; stepped. |
| `ik_mix` | `constraint` (index), `keys` | values are raw Q16.16 mixes, 0 to 65536. |
| `ik_bend` | `constraint`, `keys` | keys are `[time_us, bend_positive]`; stepped. |
| `event` | `keys` | keys are `[time_us, event (index), {"int", "string"}]`; `int` defaults to 0 and `string` may be left out. |

A numeric key is `{"time_us": integer, "value": integer, "curve": curve}`, and `curve` describes the change from this key to the next of the same channel. It is `"linear"` (the default, left out when written), `"stepped"` (hold the value until the next key) or `{"bezier": {"control": [[time_us, value], [time_us, value]]}}`, a cubic Bezier through the two absolute control points between this key and the next, in the channel's own units. A deform key's Bezier values run from 0 to 65536, the fraction of the way to the next key.

## Events and IK

An event definition is `{"name": string, "int": integer, "string": string}`; `int` defaults to 0 and `string` is optional. Event keys carry their own values, which the game receives when the event fires.

An IK constraint is `{"name": string, "bones": [index] or [parent, child], "target": index, "mix": raw Q16.16, "bend_positive": bool}`. Two bones must be a parent and its child, and the target bone must not be one of them or descend from them.

## Importing

The Spine and DragonBones importers (`cargo xtask assets`, contract rules 29 and 31) convert at build time into this format. Their conventions, including the axis conversion of each source format and how they round weights so each vertex sums to exactly 65536, follow.

Both importers read every number as exact decimal text, never through a float: a length is the number times the `scale` from `assets.json` (itself decimal text) times 65536, rounded once to nearest with ties to even; degrees, scales and mixes are times 65536; uvs are times 65535; weights are times 65536, and each vertex's rounding residue (65536 minus the sum of its rounded weights) is added to its largest weight, ties going to the lowest bone index, so every vertex sums to exactly 65536. Times are microseconds. A feature that changes the pose but this format does not have is an error naming the feature and the item, unless `assets.json` lists the feature under the skeleton's `"ignore"`, which drops it with a warning; fields that do not change the pose (editor colours, audio, image paths of the editor) are skipped. `source` records the reader and the export's version, as in `"spine 4.2.40"`.

### Spine

The Spine reader takes the JSON export of Spine 4.1 to 4.3. Spine is y-up with counterclockwise degrees, like this format, so no axis conversion is needed. Bones read `inherit` (4.2) or the older `transform`; `noRotationOrReflection` becomes `no_rotation`, and `noScaleOrReflection` is refused. A region's image is its `path`, else its `name`, else its key; its `half` is half its `width` and `height`. A mesh is plain when its `vertices` list has two numbers per uv pair, otherwise weighted (a bone count, then per bone an index, x, y and weight); at most four bones per vertex. Every channel of a combined timeline (`translate`, `scale`, `shear`) becomes its own timeline, each with its own Bezier numbers, written as two absolute control points. Spine's colour keys are absolute and this format's multiply the setup colour, so each key channel is divided by the setup channel (a key brighter than its setup is refused). A deform key's `offset` counts numbers, not vertices; deforms of weighted meshes, sequences, dark colours, clipping, linked meshes, paths, transform, path and physics constraints, non-normal blend modes and IK stretch, compress and softness are refused. A draw-order key's offsets move the named slots from their setup places, and the other slots keep their setup order in the places left over. Unknown top-level or animation keys are refused, since they may be newer features.

### DragonBones

The DragonBones reader takes the JSON export (`_ske.json`) of DragonBones 5.5, and reads the file's only armature, or the one named like the skeleton when there are several; armatures that are not skeletal (`MovieClip`, `Stage`) are refused. DragonBones is y-down and its skews turn clockwise on screen, so every transform is mirrored through the x axis: `y` is negated, `rotation` is `-skY`, `shear_y` is `skY - skX` and `shear_x` is 0, while `x`, `scX` and `scY` carry over. `inheritRotation` false becomes `no_rotation`, `inheritScale` false `no_scale`, both `only_translation`; `inheritTranslation` or `inheritReflection` false is refused. A slot's colour multipliers (percent) become bytes, rounded half up; colour offsets and non-normal blend modes are refused. DragonBones shows a slot's display by index and this format by name, so every display is named after the first display at the same index in any skin, the default skin first (the skin named `default` or unnamed, else the first), and a slot's setup attachment is the default skin's display at its `displayIndex` (-1, or an index no skin fills, shows nothing). A name shown at two indexes of a slot gets `#` and the later index added (`head#2`). A key of a bone, slot or imported display that the reader does not read is refused as a feature named after it (such as `the bone key "type"`), and an export with global transforms (`isGlobal` other than 0) is refused. An image display's image is its `path`, else its `name`; its `half` is half the image's pixel size (the export does not record it, so the importer reads it from the image file) times the asset scale, and its pivot must be the centre. An unweighted mesh's `vertices` and a polygon bounding box's are in the slot's space, moved by the display's own `transform`. A weighted mesh's `weights` give, per vertex, a bone count and then a bone index and weight per bone; its `vertices` are in the slot's space at setup, `slotPose` takes them into the armature's space and each bone's `bonePose` takes that bone's space there (both six numbers in Flash order, `a b c d tx ty`), so a vertex's position in a bone is the inverse of the bone's pose applied to the slot's pose applied to the vertex. A weighted mesh with its own display transform, linked meshes (`share`), rectangle and ellipse bounding boxes, armature and path displays, and IK chains longer than two bones are refused. An IK constraint's `chain` of 1 solves its `bone` and the bone's parent; `weight` is the mix; `bendPositive` is inverted, because a clockwise bend on a y-down screen is counterclockwise here.

DragonBones animations are in frames: a frame's time is the sum of the durations before it at the armature's `frameRate` (else the file's, else 24), and the animation lasts its `duration` frames. A frame of no duration before the last (except in an animation's event frames, which may stack at one time), or one that starts after the animation ends, is refused. A frame's `tweenEasing` of 0 tweens linearly to the next frame and an absent or null one holds (stepped); other easings are refused, and a four-number `curve` is one Bezier over the segment. A last frame that starts before the end and tweens (DragonBones tweens it back to the first frame while the animation loops) is refused, and holds its value when ignored. Bone `translateFrame`, `rotateFrame` and `scaleFrame` keys are mirrored like the setup (rotation is `-rotate`, unwrapped the shorter way; `skew` is a y shear of `-skew`). IK frames give `weight` (the mix) and `bendPositive` (inverted). A `displayFrame` names its display like the setup does, and an index no skin fills shows nothing. A `colorFrame`'s multipliers are absolute, so each channel is divided by the slot's setup channel; a key brighter than its setup is refused, and held at the setup colour when ignored. A deform (`ffd`) frame's `vertices` are offsets starting `offset` numbers in, in the display's space; deforms of weighted meshes are refused. A `zOrder` frame's `[slot, offset, ...]` pairs move slots from their setup places, as a Spine draw-order key does. An animation's own `frame` list carries its events (`events`, or the older single `event`); DragonBones has no event definitions, so each event name met becomes one with no default values, a key's first int and string are its values, and events at one time go in separate event timelines in the order listed. A vertex with more than four bones is refused, and keeps its four heaviest bones, scaled back to a whole, when ignored.
