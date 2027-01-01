# Light in skin, and eyes that shine

2027-01-01. Characters look dry and opaque and their eyes look dead. A study head showed it. This says what was measured, what is added, and what was turned down.

## What was measured first

The head was drawn without a window with the engine as it is.

**Eyes need no work on the engine.** Their material had a roughness of 0.06. The highlight of a light is then a pixel wide or less on an eye, and the brow shadows the sun, so nothing shone. With a roughness of 0.13 and one small light without shadows near the camera, both eyes have a clear highlight. At 0.3 it is a dull smear. A sky with a brighter top adds a soft gradient. There is no clear coat, no refraction and no picture of the surroundings in the reflection, only the colours of the sky, and an eye in a game does not miss them at the sizes drawn. So this is a matter for documents and for what the asset tool writes.

**Skin does.** Lower roughness, softer shadows and a brighter sky help a little, but every shadow stays grey and black, and an ear in front of the sun is as dark as a stone. The engine has nothing that lets light into a surface.

## What a game maker gets

Nothing to call. A material in a `.glb` with two standard extensions, both of them, lets light in:

```json
"extensions": {
  "KHR_materials_diffuse_transmission": {
    "diffuseTransmissionFactor": 0.5,
    "diffuseTransmissionColorFactor": [1.0, 0.35, 0.25]
  },
  "KHR_materials_volume": {
    "thicknessFactor": 0.01,
    "attenuationDistance": 0.00367,
    "attenuationColor": [0.368, 0.069, 0.0045]
  }
}
```

- `diffuseTransmissionFactor` is the share of light that gets through to the other side, and the colour factor tints it.
- `attenuationDistance` and `attenuationColor` say how deep each colour goes: at the distance, the share in the colour is left. The depth that the engine uses is where 1/e is left, `distance / -ln(color)`. Above it is 3.7 mm for red, 1.4 for green and 0.7 for blue, in a model whose unit is a metre.
- `thicknessFactor` has to be above 0, which in the standard says that the mesh is closed and has an inside. Its value is not used, as the thickness is measured.

The meaning is that of the standard, which names candles as a use of the two together. `KHR_materials_volume_scatter` would say more, but it is not in the standard yet. The textures of both are not read, and the packer warns of them. Either extension alone is glass or a thin leaf, is reported as not understood, and is drawn as before.

`Renderer3d::subsurface_stats` says how many parts were drawn with it, and `subsurface_lookups` whether light gets through at a level of detail.

## What is kept where

The pack has a new optional chunk `SUBS`, 20 bytes for each such material. Older engines pass over chunks that they do not know. A pack without such a material has the bytes it has today. The simulation does not see it: `SIM0` and its fingerprint stay, so saves, hashes and replays do too. Only the fingerprint for drawing changes.

The uniform of a draw had three free places, of which this takes two.

## The shader

It is made from the text of the one for models, as the shaders for more light are, and only parts with such a material are drawn with it. So nothing else can change, not by a rounding. The pipelines are made the first time one is drawn.

For each light:

1. **The edge of light is soft, and softest in red.** Each colour goes on a little past the point where the surface turns away, in the measure of its depth.
2. **The normal map is blurred by as much as light spreads**, for red more than for blue, by reading a smaller copy of it. The highlight keeps the sharp one.
3. **Light comes through.** The shadow map knows where light went in, so the way through the material is measured and not authored: up to 12 lookups at depths chosen so that each stands for an equal share of red. This gives both the glow of an ear and the red rim inside the edge of a shadow.

It works with the sun and with point and spot lights. A light without shadows has no map and gives only the first two. Creases darkened by an occlusion texture lose less red than blue. Toon materials keep their light.

## Cost and where it works

| Level of detail | Lookups for each light with a shadow |
|---|---|
| `Full` | 12 |
| `High` | 8 |
| `Medium`, `Low`, `Quality::Reduced` | 0: only the soft edge and the blurred normal map |

Pixels that face the light and are lit skip the lookups. There is no extra pass and no extra texture, so a phone keeps its picture in tile memory, and a scene without the material pays nothing. It uses no feature beyond what the shadows use, so it runs on WebGL2. Where there is no shadow the material is still drawn.

Measured on an Apple M4 Pro without a window, with the study head as high as a picture of 1920 by 1080 and covering about a fifth of it, graphics time in milliseconds, two runs:

| Light | `Full` without, and more | `High` | `Medium` | `Low` |
|---|---|---|---|---|
| Sun in front | 1.0, +0.35 | +0.30 | +0.09 | +0.07 |
| Sun behind | 1.0, +0.48 | +0.36 to +0.40 | +0.08 to +0.10 | +0.06 to +0.07 |
| Lamp behind | 1.5, +0.6 | +0.33 to +0.47 | +0.11 | +0.09 to +0.11 |

That is about a nanosecond for each pixel of skin, so a face that fills the whole picture would take two to three milliseconds more. No phone and no browser was measured. The checks of the shader text for WebGL2 pass.

## Turned down

- **A blur of the picture (screen space subsurface scattering).** The best look for pores up close. It needs the diffuse light in a target of its own, two more passes over the screen and a mask, which on a phone means writing tiles to memory and reading them back, and costs the same for a small face as for a large one. It smears light over edges, and ears still need the third step above. Too much for what it adds at the size of a face in a game.
- **Lighting drawn into the texture of the model and blurred there.** Each character needs its own target, and textures must not overlap or mirror.
- **Only a wrapped and tinted diffuse light with a thickness that the artist paints.** About half the cost, but an ear then glows in any light from behind, also when a wall is between, and the shadow edges stay black. This is what is left at `Medium` and below, without the glow.
- **The width of the soft edge from how curved the surface is**, as in pre-integrated skin. A pixel knows this only from its triangle, and the triangles of the head showed. It is one number now.
- **Fields of our own in `extras`.** No other tool would write them, and the two extensions mean just this.
- **A switch for the scene.** An asset that asks for it should look the same in every game, and the level of detail already trades it for speed.

## Known limits

- The mesh must be closed. Light shines in through a hole, such as the open neck of a cut-off head.
- The sun has one shadow map for the whole scene. When its texels are more than about two to four times as large as light goes deep, they cannot tell how thick a thing is, and the light that comes through fades out. In a wide outdoor scene ears do not glow in the sun. Lamps have maps of their own and do better.
- Depths are in units of the world and do not scale with a model that is drawn larger.
- Not for see-through parts, parts with a `material_override`, and meshes that a game makes while it runs.
