---
title: "Make a 3D game"
weight: 35
description: "Everything for a 3D or 2.5D game: a complete first game, drawing, particles, Gaussian splats, meshes made in code, ground that players dig, models, slimes, animation, physics, scenes, navigation, and how an agent checks what a 3D scene looks like."
engine_version: "%%ENGINE_VERSION%%"
---

Everything for a 3D or 2.5D game. A 3D game is an ordinary Linterna game with one more draw method, so sessions, replays, saves, menus, sound and the agent commands all work as they do in 2D.

- [Your first 3D game](first-3d-game.md): A complete 3D game in one file: the features to turn on, the state in fixed point, a camera, a sun with shadows, lit shapes, a HUD, a headless test and a picture without a window.
- [Draw in 3D](drawing.md): The whole 3D drawing API: units and axes, cameras, shapes, materials, lights, sky, fog, tone mapping, terrain, billboards, transparency, post effects, how motion is smoothed, and the limits.
- [More light in 3D](lighting.md): Up to 128 point and spot lights in a 3D scene, shadows from those lights, darker corners where surfaces meet, and light that bounces between near surfaces in their own colour: how to turn it on, what takes part, what it costs and its limits.
- [Particles in 3D](particles.md): Fire, smoke, sparks, magic, dust, rain, snow and explosions in a 3D game: ready effects, how to write your own, how they are drawn, and what they cost.
- [Gaussian splats](splats.md): Bring a real place or thing into a 3D game from photographs: pack a .ply file of Gaussian splats, draw it among everything else, light it, bend it with a skeleton, and what it costs.
- [Meshes made while the game runs](generated-meshes.md): Build a 3D shape in code from positions, triangles and colours, draw it like a packed model, change it at any time, bend it with a skeleton, and what it costs.
- [Ground that players dig](digging.md): Ground made of shapes that a game can dig, fill and paint while it runs: a cave in one file, what digging gives back, how to show a dig before it is made, characters and crates that stand in it, colours, saves and replays, what it costs, and its limits.
- [Models and animation](models-and-animation.md): Bring in .glb models with cargo xtask assets, draw them, play and blend skeletal clips, use inverse kinematics, joint limits, spring bones, cloth, morphs, equipment and sockets.
- [Slimes and other soft bodies](blobs.md): Balls and capsules that melt into one skin while they move: a slime in a few lines, how to shoot at it, how it splits and melts together, what it costs, and its limits.
- [Physics and characters](physics.md): Deterministic 3D rigid bodies in your game state: bodies, colliders, joints, sensors, ray and shape casts, and a character controller for slopes, steps and moving platforms.
- [Scenes and levels](scenes.md): Keep a level as JSON with named nodes, prefabs, landmarks and models, or block one out in code from rooms, corridors, stairs and ramps, then draw it and describe it to agents.
- [Find a way in 3D](navigation.md): Build a 3D navigation mesh from your level, find paths over several floors, add jumps and ladders as links, and steer agents and crowds along them.
- [Check a 3D game without looking](checking.md): How an agent or a test sees a 3D scene: headless pictures from any camera, depth, normal, id, collider and navmesh passes, pixel picks, occlusion, and checks for floating, overlapping, badly framed or unreachable things.
