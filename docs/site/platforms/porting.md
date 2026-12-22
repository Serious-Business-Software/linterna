---
title: "Platform ports"
weight: 60
description: "The first part of platform ports: a system implements a whole-frame Renderer or a triangle Canvas, and games draw through it with no window or graphics library. There is no way to plug a port into the window loop yet."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers what exists of platform ports in %%ENGINE_VERSION%%. A builder (see [Release on every platform](releasing.md)) packages a game for a system; a port makes the engine draw and run there. **Only the drawing half is built.** There is no port trait for input, sound, storage or the game loop, and no way to make `linterna::play` use a port, so a new system cannot run a game in a window yet.

## The two drawing levels

The `port` crate has two traits. A system with a modern GPU implements `Renderer`, which takes the whole frame. A system with less implements `Canvas`, which fills tinted, textured triangles, and `CanvasRenderer` turns any `Canvas` into a `Renderer` that draws sprites, text, shapes, meshes, cameras and lights through it. `port::soft::SoftCanvas` is a software canvas that serves as the reference.

What a canvas cannot do (shadows, shaders, post effects, render targets, normal maps) falls back to a simpler picture, and the frame report says what changed. The `render_core` crate holds the parts of the renderer that need no GPU.

## Drawing a frame without a window

This is how the engine's own test draws Pong and Lantern to a picture with no window or graphics library:

```rust,fragment
let mut renderer: Box<dyn port::Renderer> =
    Box::new(port::CanvasRenderer::new(port::soft::SoftCanvas::plain()));
```

The whole program is `crates/port/tests/pong_and_lantern_need_no_graphics_library.rs`. The `port` and `render_core` crates are not part of the `linterna` facade and are not published, so depend on them by git at the release tag.
