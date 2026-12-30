# Meshes with a skeleton, made while the game runs

2026-12-29. `DrawItem3d::GeneratedMesh` draws a mesh that a game made, but nothing bends it: only models that were packed at build time follow bones. This lets a game make a mesh with a skin, pose it, and put another in its place at any tick.

## What a game maker gets

```rust
let body = RiggedMesh3d::new(mesh, skin)?;      // mesh: GeneratedMesh3d, skin: Vec<SkinWeights3d>
out.push(7, DrawItem3d::RiggedMesh {
    pose, scale, mesh: body.clone(),
    skin_pose: hero.skin_pose(&rig, out),       // as for a packed model
    material, textures: None, cast_shadows: true,
});
```

- `SkinWeights3d { joints: [u16; 4], weights: [Fx; 4] }`, one for each position of the mesh. `SkinWeights3d::one(joint)` and `between(a, b, part)` write the usual ones. The joints are those of the matrices in `skin_pose`. `SkeletonData3d::new` puts parents before children, which changes the numbers of bones that were listed otherwise; the docs say to list them that way, and `mapped_bone` gives the new number.
- `RiggedMesh3d` is shared like `GeneratedMesh3d`: a clone costs nothing, equal numbers are equal meshes, its hash is two words, and it can be saved.
- To swap the body, push another `RiggedMesh3d`. The skeleton and its animation are the game's own state and do not notice.
- The skeleton is the `SkeletonData3d` there is, which can already be made in code. New is `bound_at_rest`, which works out the `inverse_bind` of each bone from the pose at rest, so nobody has to do so by hand.

## What is refused

Everything that `GeneratedMesh3d::new` refuses, and, with an error that names the place:

- a number of weights other than that of positions,
- a weight below 0, or four that are all 0,
- more than 64 different joints with a weight in one mesh. The graphics card is given 64 at a time, on WebGL2 too. The skeletons of the engine have at most 64 bones too, but a pose that the game makes itself can have more: the mesh lists the joints that it uses. The error says to split the mesh.

Weights need not add up to 1. They are taken in proportion: summed in 64 bits, brought to 65,535 together, and what rounding leaves goes to the largest, since the shader does not divide by their sum.

A joint that the pose does not have stays where the mesh was made, as with packed models. It is not refused, since pose and mesh meet only in the draw list.

## Drawing

- The mesh is uploaded once as a model with one part in the format of packed skinned models, `Skinned44`, and drawn by their pipelines. Light, shadows, captures and `Lighting3d` come with them.
- Its part lists the joints that it uses (`bone_palette`), and each vertex names a place in that list. One with a weight of 0 may not be in the list and becomes place 0. `PartMoves` is made from the vertices, as for packed parts.
- It lives in the cache of generated meshes, whose entries say which of the two kinds they are and compare all of it, skin included. The rule is the same: uploaded when first drawn, given back after two frames without it. A pose uploads nothing but its matrices.
- `SkinnedJob` names a packed model today. It gets the key that ordinary mesh jobs have (`ModelKey`), and names its material in the way that those do.
- Between two ticks the matrices are blended when both ticks have the same number of them, also if the mesh was swapped, so a swap does not make the motion jump. (Packed models blend only for the same model. Those stay as they are.)
- The box around it follows the pose: for each joint the box of the positions that it moves, carried by its matrix, all joined. No blend of the four can leave that. The camera, the shadow map, and an agent's checks and framing use it. The shadow map sizes other skinned models from their scale alone, so this kind is taken out of that and gives its own ball. The part for agents is worked out in fixed point.

## What does not change

`GeneratedMesh3d`, its saves, hashes and shape on the card. A game that uses none of this has the same pictures and saves. `DrawItem3d` has a new kind, so a `match` that lists all of them needs an arm.

## Steps

1. `RiggedMesh3d` in `game`: checks, identity, hash, saves, the box in a pose. Tests with bad input, damaged saves, a proptest that posed positions stay in the box.
2. `DrawItem3d::RiggedMesh` in the list, blending between ticks, and the agent's bounds.
3. The renderer: `SkinnedJob` with a general key, upload, color and shadow, captures, cache. Tests: a strip rigged at run time to joints 70, 3 and 9 gives the picture of the same strip bent by hand, with normals given; the same mesh plain, in one skin and in another in one frame are three uploads; a pose far from the mesh at rest is seen and casts its whole shadow; a diagnostic capture as the first thing a renderer does; a swap shows at once and the old one is given back; textures; the diagnostic captures.
4. `bound_at_rest`, which names a bone whose rest pose cannot be undone, such as one with a scale of 0, and a sample: an eel made in code that swims and changes its body at a button.
5. Docs.

## Limits

- No morph targets and no simpler versions for the distance, as for generated meshes. A morph is another mesh.
- Four joints to a position.
- Normals turn with the matrices as packed models have it, so a bone stretched unevenly shades a little wrong.
- Physics does not know of it.
