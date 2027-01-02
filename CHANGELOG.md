# Changelog

Linterna follows Semantic Versioning. Releases are source only for now; see the GitHub release page for each tag.

## Unreleased

- Added: `FixedPhysics3d::visit_ccd_pairs` lists candidate pairs for continuous collision detection. Larger fleets now search nearby bounds in both collision passes.
- Added: `physics3d::vehicle` provides `Vehicle3d`, `Driver3d`, `Wheel3d` and `Vehicle3dState` for four-wheel driving, braking, suspension, wheel poses and replay.
- Added: `FixedPhysics3d::visit_broadphase_pairs` visits overlaps in ID order and `Vehicle3d::poses_from_contacts` reuses suspension contacts for drawing.
- Added: `Physics3dBackend::raycast_parallel` casts a bundle of rays with one direction. The fixed backend shares the search and collider transforms across the wheels.
- Added: `spatial_check` supports `reachability_with_profile` for custom step and slope limits. An exhaustive Rust match on `SpatialRule3d` needs an arm for `ReachabilityWithProfile`.
- Added: A 3D level file can place a soft body using a `Blob` node. An exhaustive Rust match on `NodePayload` needs an arm for `Blob`.
- Added: `Session::advance` runs a tick without the hash of the new state, for a machine on which the hash costs more than the tick. A recorded session still hashes each tick.
- Added: `cargo xtask release <game> --platform snes` makes a Super NES and Super Famicom cartridge (`.sfc`) from a `no_std` game, with its sounds and saves. The `snes` crate runs such a game, and `star_knight` is the example. It shows 30 pictures a second in the emulator of the tests, and it also plays in SuperZSNES 0.400, with sound and saves. No console has run it yet.
- Added: online Pong plays its sounds, in the desktop window and in the browser, once their events are confirmed. `OnlineMatch::take_confirmed_events` and `runtime::plans::play_frame_audio` do it for another host.
- Added: shoulder buttons, `buttons::SHOULDER_L` and `buttons::SHOULDER_R`, which are U, O and the bumpers of a gamepad. An exhaustive Rust match on `Action` needs arms for `ShoulderL` and `ShoulderR`.
- Changed: characters are packed with better simpler versions. Each version of a part with bones or morphs is measured against the full mesh, also for what bent joints pull apart, and is drawn from where it is off by a pixel. 22 runners of 300,000 triangles each took 1.5 to 1.7 ms of an Apple M4 Pro's graphics chip at 1920 by 1080 in two views of a field, in place of 2.3 to 2.4, and 3.6 in place of 4.1 close up. Characters with many seams gain little. Run `cargo xtask assets <game>` to give it to a model that you packed before. `docs/dense-crowd.md` has the measurements, and the `dense_crowd` example of the `render` crate repeats them.

## 0.22.0 (preview)

- Added: light goes into skin, wax and leaves in 3D. A material in a `.glb` with both `KHR_materials_diffuse_transmission` and `KHR_materials_volume` gets a soft, warm edge of light, and thin parts such as ears glow with a light behind them that casts shadows. `cargo xtask assets` packs it. Models without both pack to the same bytes as before and are drawn as before.
- Changed: `GlbMaterialExtensions` has two new fields, `diffuse_transmission` and `volume`, and `CachedMaterial3d` in `render` has one, `inside`.

## 0.21.0 (preview)

- Security: Linux builds with screen reader support use `zbus` 5.19.3, which fixes RUSTSEC-2026-0752.
- Added: 3D skeletons can have more than 64 bones, up to 65,536. Packing a model cuts its meshes into parts of at most 64 bones, which is what the graphics card takes at a time. A file that claims more than 65,536 is refused before it is loaded.
- Added: `AnimState3d::set_track_bones` names the bones that an animation track moves, for skeletons of more than 64.
- Added: joint limits for 3D skeletons. `JointLimits3d` says how far elbows, knees, shoulders and necks may turn. `Pose3dEval::apply_two_bone_ik_within` reaches for a target within them, and `clamp` holds any pose to them. A cone can have two widths, and `straight_along` counts a range from a straight joint in a model that rests bent.
- Added: spring bones for hair, tails and coats. `SpringRig3d` lets bones follow the animation late, swing past it and settle, with stiffness, damping, gravity and a largest angle. `parent_drag` sets how much of the arm's movement a finger feels, and `max_twist` lets a bone turn late about its own length. `SpringState3d` saves, hashes and replays.
- Added: a model can bring its joint limits and springs. They are written into the extras of a `.glb`'s joints, packed by `cargo xtask assets`, and read with `JointRules3d::decode`, `JointLimits3d::from_rules` and `SpringRig3d::from_rules`. Models without them pack to the same bytes as before.
- Added: colliders for spring bones. `SpringCollider3d` is a ball or a capsule on a bone, and `SpringRig3d::with_colliders` and `feeling` say which springs it pushes, so a coat stays out of the legs. The whole of a bone is kept out, not only its end, which changes the poses and hashes of springs with colliders from before this version was finished. Springs do not push each other, and a collider that moves further than its own radius in a tick can pass through.
- Added: `SpringRig3d::with_soft_limits` lets the `max_angle` and joint limits of a spring give way where they would hold it in a collider. `step_in` takes a `SpringWorld3d` with the wind, the joint limits and colliders in the world, such as another character's arm from `colliders_in_world`.
- Added: wind for spring bones. `SpringRig3d::step_in_wind` takes a `Wind3d`, steady or with gusts that go by the tick, and `SpringFeel3d::wind` says how much of it a spring feels.
- Added: a model can bring those too, in the extras of its joints. `BodyRules3d` reads them, and `SpringRig3d::from_rules` takes it as well as `JointRules3d`. Models without them pack to the same bytes as before.
- Added: cloth for coats, cloaks, skirts and shrouds. `ClothRig3d` ties rows of bones into one sheet that swings, keeps the space between the rows closed, and is pushed by the colliders of springs and by colliders in the world. `ClothFeel3d::cloak` and `strip` are settings to start from, for a character of about 1.8 units. `ClothState3d` saves, hashes and replays. Cloth does not touch cloth.
- Added: a model can bring its cloth, in the extras of its joints. `cargo xtask assets` packs it and warns of rows that start inside a collider, and `ClothRules3d::decode` and `ClothRig3d::from_rules` read it. `docs/cloth-format.md` has the format. Models without cloth pack to the same bytes as before.
- Added: shadows from point and spot lights in 3D. `DrawList3d::set_lamp_shadows` with a `LampShadows3d` lets up to 8 lights with `shadows: true` cast them in each camera's view. They fade when another lamp takes their place, and maps in which nothing changed are kept. Scenes that do not ask are drawn as before. Tried in desktop Chrome with WebGL2, not on a phone yet.
- Changed: a cloud of splats can follow a skeleton of up to 256 bones.
- Changed: `Asset3dError` has two new kinds, `TooManyJoints` and `BadJointRule`, so a `match` on it that lists every kind needs two more arms.
- Changed: `Skel3dError` has two new kinds, `BadJoint` and `RulesOfAnother`, so a `match` on it that lists every kind needs two more arms.
- Changed: `GlbLinternaExtras` has three new fields, `limit`, `spring` and `cloth`, and its `collider` is now a `GlbCollider`: a word for physics, as before, or colliders for springs.
- Fixed: a `.glb` whose nodes hang in a very long row no longer overflows the stack.

## 0.20.0 (preview)

- Security: Linux builds with screen reader support use `zbus` 5.19.2 and `zvariant` 5.15.2, which fix RUSTSEC-2026-0724, RUSTSEC-2026-0740 and RUSTSEC-2026-0741.
- Added: collision with ground that players dig. `FixedPhysics3d::add_field` gives a `Field3` to the physics world and `edit_field` digs in it. Balls, boxes, capsules, hulls and characters rest on it, fall when it is dug away, are stopped by its walls and ceilings, and come out of new soil.
- Added: `Field3::raycast`, `triangles_in`, `way_out` and `material_near`.
- Added: the `burrow` sample, a hill to dig in and walk through, for one or two players.
- Added: more shapes, `Shape3::cylinder`, `cone`, `torus` and `hills`, and `grown` and `shell` to change one.
- Added: `Shape3::to_mesh` makes a mesh of a shape, with sharp or round edges, and `MeshData3d::from_shape` makes it ready to draw. It fits a `TriMesh3` collider too. The `gatehouse` sample is made this way.
- Added: soft bodies, `Blob3` and `DrawItem3d::Blob`: up to 32 balls and capsules that melt into one skin while they move, with rays that hit it. The `slime` sample hops, splits and melts together. Not tried on a phone or in a browser yet.
- Added: `Field3::preview` and `DrawList3d::push_field_preview` show what a dig would change before it is made, over the ground and through it. The `dig` sample uses them. Not tried on a phone or in a browser yet.
- Added: clouds of splats can shine. `SplatLight3d::gloss` gives a cloud roughness and metal, and `"gloss": true` in `assets.json` keeps those of its `.ply`. Clouds without it look as they did.
- Added: meshes with a skeleton made while the game runs, `RiggedMesh3d` and `DrawItem3d::RiggedMesh`. A game can put another body on the same skeleton at any tick. `SkeletonData3d::bound_at_rest` fits a skeleton made in code to a mesh. The `eel` sample grows this way. Not tried on a phone or in a browser yet.
- Added: huge 3D models can be loaded piece by piece. `"stream": true` on a model in `assets.json` keeps a coarse mesh of its large still parts loaded, and brings finer pieces as the cameras come near, into 64 MiB of graphics memory or what `DrawList3d::set_streaming_memory` says. It saves no download in a browser. Not tried on a phone or in a browser yet.
- Added: a level file can place a packed cloud of splats with a `SplatCloud` node, and `Scene3d::draw_splats` draws them.
- Changed: `SplatLight3d` has a new field, `gloss`. Where you write all its fields, add `..SplatLight3d::default()`.
- Changed: `DrawItem3d` has two new kinds, `Blob` and `RiggedMesh`, so a `match` on it that lists every kind needs two more arms. `Skel3dError` has a new one, `FlatBone`.
- Changed: `ColliderShape3d` has a new kind, `Field`, and `NodePayload` a new kind, `SplatCloud`, so a `match` on either that lists every kind needs one more arm.
- Changed: polygon checks and repair, particle bursts, reordered 3D particle clouds, isometric draw order, reach on hex maps, and reach, sight and sound on endless tile maps take less time, with the same results.
- Fixed: a session keeps the states that a test changed with `Session::with_state` when it thins out what it can go back to, so a long `seek` no longer loses the change.

## 0.19.1 (preview)

- Added: F6 rewind and the F7 tuning panels in release builds, with the `rewind` and `tuning-tools` features of `linterna`. Both are off unless you ask for them, and the panels are for the desktop.
- Added: `linterna play <game> --record <file>` saves the run as a replay when the window closes. On a Mac, Cmd+Q ends the program before the file is written.
- Added: progress saves for games in the command line program, with `Catalog::game_with_saves`. `linterna play dig` uses it, and `dig` is one of the preview games.
- Added: `DrawList3d::set_effects` and `Effects3d` switch the built-in glow, edge smoothing and sky reflections off one by one.
- Added: `HeightField3::new_positive_z`, a collider that matches a drawn `HeightField`.
- Added: `NavMesh3d::find_path_with_endpoint_extents` and `closest_poly_with_extents`, for how far from the mesh a point may lie.
- Added: `spatial_check` has a rule `reachability_with_size`, for a character of your own height and radius. A `match` that lists every `SpatialRule3d` needs one more arm.
- Added: the MCP server offers its guide as the resource `linterna://docs/agent-interface`, and a prompt, `getting-started`.
- Changed: an agent's `load` checks the hashes and events of a replay as it plays it, and refuses one that does not match or that needs content packs.
- Changed: 2D collisions and contact solving, 3D crowds, removing 3D bodies, rays against triangle meshes, navigation mesh building and searches in 2D and 3D, tile paths and sight on hex maps, endless tile maps, triangulation, morph targets, sprite lookups for billboards, prefabs, and adding, removing and copying parts of a scene take less time, with the same results.
- Fixed: the children of a prefab keep data that is left out of its saved form when a copy overrides something else.

## 0.19.0 (preview)

- Added: clouds of Gaussian splats in 3D, real places and things made from photographs. `splats` in `assets.json` packs the `.ply` files that training tools write, and `DrawItem3d::SplatCloud` draws them among everything else, with shadows from the sun. No light in the game falls on a `SplatCloud`, and colour that changes with the direction of view is left out. Not tried on a phone or in a browser yet, and only with files made by code, not with a real scan.
- Added: light and skeletons for clouds of Gaussian splats, with `DrawItem3d::LiveSplatCloud`. The sun with its shadows, the sky, and point and spot lights fall on a cloud packed with `lit`, and one packed with `skin`, the name of a skinned model, bends with that model's skeleton. The light of the photographs stays in the colours. `turn` and `move` place a cloud while it is packed. A `SplatCloud` is drawn as before. Not tried on a phone or in a browser yet, nor with a real scan.
- Added: 3D meshes made while the game runs, `GeneratedMesh3d` and `DrawItem3d::GeneratedMesh`. Give positions and triangles, and normals, colours or texture coordinates if you like. They are drawn like packed models and can change at any time. Not tried on a phone or in a browser yet.
- Added: more light in 3D, `DrawList3d::set_lighting` and `Lighting3d`. Up to 128 point and spot lights shine in each camera's view in place of 8, corners where surfaces meet get darker, and light bounces between near surfaces in their own colour. It is off unless you set it, and a scene without it is drawn as before. Only surfaces in the picture take part, and see-through things, billboards and particles get the lights alone. Not tried on a phone or in a browser yet.
- Added: large 3D models are drawn with the detail that each place needs. `cargo xtask assets <game>` cuts a still part of 20,000 triangles or more into clusters, so a ground of a million triangles can be one model. Other parts get up to four simpler versions in place of two. Models packed before look as they did; run the step again to get this. Large models become larger files. 0.18.0 can still load them, and draws them in full. Not tried on a phone or in a browser yet.
- Added: ground that players dig, `Field3` and `DrawItem3d::Field`. It starts from a formula of `Shape3`s, and a game carves, fills and paints it while it runs. It is part of the state, so it hashes, saves, replays and rewinds. The `dig` sample shows it. Nothing in the physics or navigation knows it yet. Not tried on a phone or in a browser yet.
- Added: `Game::snapshot_bytes` tells a session how heavy a state is, so that it keeps fewer to go back to, and `DrawCtx::shapes_3d` tells a game whether ground that can be dug shows on this device.
- Added: two diagnostic pictures of 3D detail, `"clusters"` and `"detail_levels"` for an agent's `capture` and `CapturePass3d::Clusters` and `DetailLevels` in Rust. One colours the pieces that a large model is drawn from, the other how much detail each thing is drawn with. A `match` on `CapturePass3d` or `CapturePassArg` that lists every kind needs two more arms.
- Added: a game can draw less on a slow device. With `Game::FRAME_COST`, `DrawCtx::cost` has the smoothed time of recent frames and of the graphics card, and F3 shows the latter. Only drawing gets it, never a tick, a save or a replay. The graphics card's time is not measured in a browser. Not tried on a phone or with a real graphics card yet. A `DrawCtx` that lists every field needs two more, `cost` and `shapes_3d`, or `..DrawCtx::plain()`.
- Added: 3D things out of a camera's view are no longer drawn. The picture is the same.
- Added: `linterna::play_shell` opens a game with the built-in title, pause and settings menus.
- Added: `cargo xtask check-determinism <path>` looks for floats, `HashMap` and `HashSet` in a game's own code.
- Added: the offline browser player tells a game when its tab is hidden and shown again, with `buttons::BACKGROUNDED` and `RESUMED`, and waits while it is hidden. A recording made in the browser has those ticks.
- Added: `NavMesh::queries` keeps an index for many searches on one 2D mesh.
- Changed: `DrawItem3d` has four new kinds, `SplatCloud`, `LiveSplatCloud`, `GeneratedMesh` and `Field`, so a `match` on it that lists every kind needs four more arms.
- Changed: a 3D scene with more things than the device can draw for one camera, 1,048,576 on most, stops with a message that has both numbers.
- Changed: ray and shape casts in 3D, sleeping bodies in 2D and 3D, long paths, repeated 2D path searches, isometric draw order, 3D scene transforms and post-processing take less time, with the same results.
- Fixed: `Billboard` nodes of a 3D scene are drawn, once the scene has an atlas.
- Fixed: an agent's `capture` draws with the game's own shaders.
- Fixed: the captions of a video no longer show over the shell's menus.

## 0.18.0 (preview)

- Added: goal bots turn the crank of a handheld, with `Intent::crank` and `CrankIntent`: turn, point at an angle, or fold away. An `Intent` that lists every field needs one more, or `..Intent::default()`.
- Added: debug lines in 3D, `DrawList3d::push_debug_line` and `DebugLine3d`: lines one pixel wide for colliders, paths and rays, hidden by solid things or seen through them. They move with the item whose draw id they have. Not tried on a phone or in a browser yet.
- Added: `DrawList3d::set_shadow_radius_texels` softens the edges of the sun's shadows in 3D. It is off unless you set it, and costs more on the GPU.
- Added: `DrawList3d::set_linear_model_factors` reads the base and emissive colours of a packed `.glb` model's materials as linear light, as the file means them. It is off unless you set it. Without it those colours are drawn too dark.
- Changed: textured 3D models packed for the web are a smaller download. A pack stores each texture at full size only, and the smaller sizes are made when the model loads. Run `cargo xtask assets <game>` to pack a game's models again. Models packed before still load, but 0.17.0 cannot load models packed by this version.

## 0.17.0 (preview)

- Added: particles in 3D, `Emitter3d` and `Emitter3dConfig`: ready fire, embers, smoke, sparks, magic, dust, rain, snow and explosions or your own, thousands drawn as one item, in the state so that they save and replay. Fewer are drawn at lower levels of 3D detail. The `particles_3d` preview shows them all. An iPhone 17 Pro held 60 frames a second with 60,000 particles, in one short test.
- Added: 3D models are packed much smaller, in a new format, `L3D2`. A part of 500 triangles or more gets up to two simpler versions, drawn when it is small on the screen, and `lods` and `max_texture_size` in `assets.json` control the packing. Files packed by an earlier version still load. Run `cargo xtask assets <game>` to repack.
- Added: a release for iPhone, Android, the Mac, Linux and Windows packs 3D textures in the form that platform's graphics hardware reads directly.
- Added: `L3dSimBundle` and `SkeletonData3d::from_sim` read a model's rig, clips and colliders without its triangles and textures.
- Changed: `DrawItem3d` has a new kind, `Particles`, so a `match` on it that lists every kind needs one more arm.
- Fixed: `cargo xtask assets` keeps each part of a still `.glb` scene where the scene puts it. Before, two copies of one mesh were packed on top of each other at the origin. Repack those models.
- Fixed: `HttpStore` shows its "Pay in your browser" sheet before the page opens rather than just after, so a player whose browser is slow to open can see it and cancel.

## 0.16.0 (preview)

- Added: `cargo xtask release` builds for Linux (`.tar.gz`, `.deb`, AppImage, a Flatpak project) and Windows (`.zip`, an installer, icon, signing), from a Mac or Linux. The Windows program has not been run on Windows, and the packages, the installer and signing have not been tried with the real tools.
- Added: web releases as a `.zip` for itch.io, Poki or CrazyGames, with compressed files, and `Game::in_play`. Neither Poki nor CrazyGames has been tried with a real upload.
- Added: games follow a window that changes size and an iPhone that folds. `DrawCtx::window_view` has the window, its safe part and the fold. Tried on the iPhone Duo simulator only.
- Added: four levels of 3D detail, lowered with the frame rate when a phone is hot or saving power, `Game::drawing`, `FrameRate::Fastest` for up to 120 frames a second, and `Play::speed_test`. 60 and 120 held on an iPhone 17 Pro.
- Added: leaderboards, achievements and friends through Game Center and Google Play Games, with `Game::SOCIAL` and `cargo xtask social <game>`. Nobody has signed in with either yet.
- Added: selling through Google Play, and `store_http` for a server of your own. No purchase has been made with either.
- Added: `Game::FACE` and `Inputs::face`, the player's gaze, blinks and head, with `GazeAim` and `Blinks`, on iPhone and iPad. Tried on one iPhone 17 Pro.
- Added: games for a black and white handheld with a crank (`Game::ONE_BIT`, `Game::CRANK`, `Inputs::crank`, the `handheld` and `render_mono` crates, the `dropline` sample), made and played on a computer. A release for the Playdate needs a project that is not public yet, and nothing has run on a device.
- Added: text fields take typing in the browser, left and right step a focused tab bar, `push_material_flashed`, `Screenshots::set_ui`, `Game::KEEP_AWAKE` and `ScreenFit::Whole`.
- Changed: widgets at `Place::safe` keep clear of an iPhone's home indicator and camera, so the bottom of a landscape HUD sits about 38 of 720 pixels higher.
- Changed: a newly generated iPad project can be resized, and turns with the iPad whatever `Game::ORIENTATION` says. Generate Xcode and Android projects again for the new phone features.
- Changed: an Android debug build no longer opens the pretend store.
- Changed: a game's clips, store screenshots and bug reports use its own theme and strings.
- Changed: an older engine refuses a recording that has a face or a crank.
- Fixed: the press that closes a menu no longer reaches the game, a tap on a menu button in a phone app with touch controls presses that button, and the touch controls are not drawn over a menu or dialog.
- Fixed: the browser gives Escape to a game that sets `Game::ESCAPE` to `EscapeKey::Back`.
- Fixed: watching a run again no longer enters its score a second time.

## 0.15.0 (preview)

- Added: `Game::MOTION` and `Inputs::motion`, a phone's tilt, turning and push, with `Tilt` and `Shake`, on iPhone, iPad, Android and in the browser.
- Added: `ctx.haptic` plays one of nine named taps.
- Added: `TouchMode::Fingers` gives a game up to five fingers in `Inputs::fingers`.
- Added: players can move, resize, fade and mirror the touch controls by holding Start or Pause for two seconds. A game that draws its own controls opts in with `Game::TOUCH_ADJUST` and `DrawCtx::touch_controls`.
- Added: the touch controls work in the browser.
- Added: `samples::phone`, an app to check a phone with.
- Changed: `ctx.rumble` now works in the browser, on pads and on phones that can vibrate, so games that already use it will rumble there.
- Changed: a finger on a browser game no longer scrolls the page, in every touch mode.
- Changed: code that matches every `TouchMode` needs an arm for `Fingers`. Android projects made by an earlier engine must be generated again for motion and named haptics. An older engine refuses a recording that has motion or fingers.
- Fixed: an Android project builds when `CARGO_TARGET_DIR` names another folder.
- Motion, haptics and five fingers have been tried on one iPhone 17 Pro. They have not been tried on Android, and the screen that adjusts the touch controls has not been tried on a phone.

## 0.14.0 (preview)

- Added: `TouchMode::PointerAndPinch`. One finger is the mouse pointer, and two fingers moving apart or together turn the mouse wheel, on iPhone, iPad, Android and in the browser. It has not been tried on a phone.
- Added: a trackpad pinch on a Mac turns the mouse wheel.
- Changed: code that matches every `TouchMode` needs an arm for the new mode. `TouchMode::is_pointer` is true for both pointer modes.

## 0.13.0 (preview)

- Added: smooth edges in 3D, and a glow of a few pixels around colours brighter than the screen can show. `Tonemap3d::None` has neither.
- Added: `Pbr` materials reflect the sky, sharper the smoother they are. `ambient_intensity` sets how strongly.
- Added: model textures have smaller versions for far surfaces, so fine patterns no longer shimmer.
- Changed: 3D scenes with `Pbr` materials look a little brighter, most of all in shadow. Look at your scene again, and lower `ambient_intensity` if it is too light.

## 0.12.0 (preview)

- Added: 3D and 2.5D games, off by default behind the `linterna` features `d3`, `skel3d`, `physics3d` and `nav3d`. `Game::draw_3d` draws shapes, `.glb` models, terrain, billboards and lights with a shadow-casting sun, a gradient sky, fog and tone mapping, and the 2D draw list, menus and post passes go over it. It has not been measured on a phone or on Android.
- Added: `cargo xtask assets` packs `.glb` models listed under `models` in `assets.json`, with their materials, skins, clips, morphs, sockets and colliders.
- Added: 3D skeletal animation (`skel3d`) with layers, crossfades, events, two-bone and look-at inverse kinematics, morphs and equipment.
- Added: deterministic 3D physics (`physics3d`) with joints, sensors, ray and shape casts and a character controller, and 3D navigation meshes (`nav3d`) with links, paths over several floors and crowd steering.
- Added: `scene3d`, 3D levels as JSON with prefabs, landmarks and camera bookmarks, or blocked out in code.
- Added: `ctx.emit_at_3d` for sounds heard from the 3D camera.
- Added: the agent commands `inspect_3d` and `spatial_check`, and `camera_3d` and `pass` for `capture`. `arena_3d` and `tactics_25d` are preview games.
- Added: on-demand tools. F7 in a debug desktop build opens a panel that changes the game's config while it runs, and Done writes the config file. An agent makes and opens one with the `tool` command. The `platformer` sample has one for its jump. A game that uses F7 itself sets `Game::TOOLS_KEY` to false.
- Added: `Game::ACHIEVEMENT_TOASTS`. A game that shows its achievements in its own way turns the engine's small toast off.
- Added: a group of documentation pages on 3D, with a complete first game.
- Fixed: the browser build that `cargo xtask release` writes has the 3D renderer when the game takes `linterna` with a 3D feature.

## 0.11.0 (preview)

- Added: video playback (preview). A game lists Ogg Theora clips in `assets.json`, plays them from its update with `VideoCmd`, and draws them in the world or on screen, with their sound and captions, without affecting determinism. Desktop and the web (`cargo xtask web video_demo`) play them, and builds for macOS, the web, iOS and Android package them. Only the desktop demo has been watched and heard; the web, iOS and Android builds have not. See the guide's Video section and the `video_demo` sample.
- Added: selling through the App Store on iPhone, iPad and Mac. A game puts `services = ["store"]` under `[package.metadata.linterna]`, `cargo xtask ios <game> --xcode` or `cargo xtask release` adds the Swift framework, and `cargo xtask store <game>` writes `Products.storekit` and lists what is left to enter in App Store Connect. So far it is tested only against Xcode's test store in the iOS simulator: nothing on a device, in the Apple sandbox or in a launched Mac app. Google Play and web payments come later.

## 0.10.0 (preview)

- Added: selling things. A game lists its products (`Game::products`), keeps a `linterna::store::Purchases` in its state, and `play(..).store(..)` sells unlocks, consumables and subscriptions, with restore, refunds, offline ownership and one delivery per purchase. `linterna::store::ui::panel` is a ready-made shop. Only a pretend store exists so far; the App Store, Google Play and web payments come later.
- Added: host services. A game asks with `ctx.ask("ask.<service>...")` and hears answers in `Inputs::signal`, which recordings hold, so replays never talk to a service. `play(..).service(..)` adds any `linterna::services::Service`.
- Added: the `garden` sample, a small game with a shop, also in the browser (`cargo xtask web garden --test-store`).
- Added: `cargo xtask release <game>` builds a game for the web, iOS, Mac and Android at one version and one build number, all or nothing, and writes any platform project the game lacks. It uploads nothing and refuses a build with the pretend store. See `docs/release.md`.
- Added: platform builders are plug-ins. A crate that implements `builders::Builder` adds a system, from any repository.
- Added: the first part of platform ports. A system that can fill textured, see-through triangles can draw a game through `port::Canvas`, with no graphics library; Pong and Lantern are the proof. The shipped platforms are unchanged.
- Added: staggered isometric Tiled maps.
- Added: a browser game sets its UI theme with `web::GameEntry::ui_theme`.
- Added: `linterna pack build` and `linterna pack inspect` for content packs.
- Added: the agent's `step` takes `max_events` and `save` takes `compact`; `tactics` is a preview game with UI widgets.
- Added: `cargo xtask bundle` packs every Mac and browser game.
- Added: the generated iOS project has a privacy manifest.
- Changed: HTTP cloud saves connect directly and ignore proxy environment variables.
- Changed: HTTP cloud saves refuse a weak link code from the server.
- Fixed: a cloud sign-in that fails partway leaves no device behind, one oversized answer fails only its slot, and a delete from another device keeps a conflict copy (at most three are kept).
- Fixed: the generated starter gives its score and clock different draw ids.
- Fixed: a shipped desktop or sandboxed Mac game whose config file it cannot find or read starts on its built-in config.

## 0.9.0 (preview)

- Added: debug a run. `linterna::game::trace` records a run per tick (state hash, watched JSON-pointer fields, events) and `diff_runs` reports the first tick two runs differ and which fields. `compare_runs` runs two sessions in lockstep and stops at the first difference. `session_with` builds a session after patching the game's config JSON, so an A/B run needs no source edit. Any closure from state to inputs is a bot.
- Added: `cargo xtask new` games now carry `AGENTS.md` and a README that point an agent at the session API and the "Debug a run" recipe in the guide.
- Fixed: a cancelled or interrupted touch leaves the screen pointer before it releases.

## 0.8.1 (preview)

- Fixed: `cargo xtask new <name>` made a game whose tests were never found, so `cargo test -p <name>` failed on a fresh game. The generated manifest now lets cargo find `tests/<name>.rs`, both in this workspace and with `--path`.

## 0.8.0 (first public preview)

First public release. Deterministic simulation with replay, seek, fork and verify; an agent interface (`linterna mcp`, `linterna repl`); goals and tuning; rollback netcode with a relay; rendering, audio, UI, localization, physics and accessibility; developer tools. macOS, Linux and web are supported; iOS and Android are previews; Windows is untested.
