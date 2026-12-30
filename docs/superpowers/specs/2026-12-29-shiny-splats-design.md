# Shiny splat clouds

2026-12-29. A cloud that takes the light of the scene (`DrawItem3d::LiveSplatCloud`) is always matt. This gives it roughness and metal, and with them highlights from the sun, point and spot lights and a reflection of the sky, as on a mesh.

## What a game maker gets

```rust
light: Some(SplatLight3d {
    gloss: SplatGloss3d::Even { roughness: Fx::ratio(3, 10), metallic: Fx::ZERO },
    ..SplatLight3d::default()
}),
```

`SplatGloss3d` has three kinds:

- `Packed`, the default: each splat has its own roughness and metal if the pack has them, and is matt if not. So a cloud packed before looks as it did.
- `Matt`: as today, whatever the pack has.
- `Even { roughness, metallic }`: the same for the whole cloud, 0 to 1 each, with the meaning they have in `Material3d`.

`"gloss": true` for a cloud in `assets.json` reads the properties `roughness` and `metallic` of its `.ply`, which tools that split light from material write. A file with neither is an error that says so. A file with one gets the other as roughness 1 or metal 0. These tools write either plain numbers or, as for the opacity, the number before a sigmoid. If any finite value of a property lies more than 0.001 outside 0 to 1, all of that property are taken for the second kind, and the packer says so. A value that is no number counts as matt. Properties that are not `float` or `double` are refused.

Not done: working out the gloss from how a colour changes with the direction of view (`f_rest`). It would be a guess, and there is no real scan here to try it on.

## What is kept where

- The pack has a new optional chunk `SPLG`, two bytes a splat: roughness and metal. Older engines pass over chunks that they do not know. A pack without it has the bytes it has today.
- The texture of extras has a free word in each texel. It holds the two bytes, and a third that says there are some.
- The uniform of a cloud gets four numbers more: the kind, roughness, metal.

## The shader

A matt cloud runs the lines that it runs today, on the same numbers, and gives the same picture but for how a graphics driver rounds. Of 36 pictures compared with those of the parent commit, 32 were the same to the last bit, and 4, all with `Lighting3d`, differed in one of 102,400 colour values, by 1 of 255.

A glossy splat is lit once, at its middle, as today, and not for each pixel: splats are small, and a cloud covers each pixel many times. For its lights it uses `eval_light`, `eval_ibl_spec` and `sample_env_sky` of the shader of models. They are cut out of that text when the shader is put together, as the lit shaders already are derived, so a change to those reaches clouds too. The rest is written again: metal takes `1 - 0.75 * metal` of the light of the sky, and a scene without any lamp has the same matt stand-in as for meshes. All lights go through the one loop that is there, since `lit.rs` swaps it.

Four things differ from a mesh, because a splat is not a piece of a surface with an outside:

- It is lit on the side that is seen. Near its edge it is a mix of both sides, as today.
- One that faces no way (`sure` below 1) mixes in what a matt ball takes, with no highlight. Hair and smoke stay soft at any roughness.
- The directions that splats face are 8 bits a side and uneven in a scan, so a mirror would glitter. Roughness is at least 0.3 on a cloud, whose highlight is some 3 degrees of facing wide, where a mesh stops at 0.045.
- A light straight behind a splat, which a mesh never takes, has no highlight. The way between it and the eye would be no number.

`baked` and `strength` work as before: `strength` also scales highlights and reflections.

## Steps

1. The type, the uniform and the shader, with `Packed` meaning matt. Tests: a ball of splats beside a ball mesh of the same material under a sun, a point light and the sky has its highlight in the same place and of about the same strength, for a rough, a smooth and a metal one; a matt cloud gives the picture it gave before.
2. The chunk `SPLG` in `assets3d`: what goes in comes out, damaged ones are refused, a pack without is as before.
3. The packer reads the two properties and keeps them beside their splats as it drops, sorts and pads. Test: a shuffled file whose gloss goes with its colour.
4. The renderer reads the chunk. Test: a cloud that is half shiny.
5. The picture, docs.

## Limits

- No shadows from point and spot lights, no reflection but the sky, as for meshes.
- The light between near surfaces of `Lighting3d` leaves clouds out, as before.
- The colours of a scan still hold the highlights of its photographs.
- A `SplatLight3d` that is written with all its fields needs one more, or `..SplatLight3d::default()`.
