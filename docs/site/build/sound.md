---
title: "Sound"
weight: 180
description: "Play sounds and music from game events with an audio config: buses, music and stop events, looping, spatial falloff, captions, Ogg encoding and streaming."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers sound: events from the game become sounds through an audio config. Emit an event from `tick` with `ctx.emit("hit", id, value)`. Map events to sounds in an audio config and play them with `Play::sounds` (the `audio` feature, on by default):

```rust,fragment
let sounds = linterna::Sounds::new(include_str!("../audio.json"))
    .file("hit", include_bytes!("../assets/hit.wav"));
linterna::play::<MyGame>(config).seed(1).sounds(sounds).run()
```

```json
{ "sounds": { "hit": "assets/hit.wav" },
  "events": { "hit": { "sound": "hit", "bus": "sfx", "volume": 0.8 } } }
```

Each `events` entry takes `sound`, `bus` (`sfx` by default), `volume` (0 to 1, 1 by default), and optionally `pan_by_id` (world-unit offsets from the camera centre, by event id) and `falloff` (`{"inner": 200, "outer": 400}` in world units: full volume within `inner`, fading to silence at `outer`, which needs the event to carry a position, so emit it with `ctx.emit_at(kind, id, value, position)`). `crates/pong/audio.json` shows volumes and panning, and `crates/teatime/audio.json` shows falloff and captions. A config with an unknown field, a volume outside 0 to 1, or an event naming a sound missing from `sounds` is refused when the sounds load.

Music and stopping follow events too, so they stay in step with `tick` and with replays. `music_events` switch the looping music, crossfading over `fade` seconds; `stop_events` stop every playing copy of a `sound`, or fade out a whole `bus` (`music`, `sfx` or `master`; the music bus takes the music with it). An event can do both and still play its own sound, after the stop:

```json
{ "music": { "sound": "title" },
  "music_events": { "enter_caves": { "sound": "caves", "volume": 0.8, "fade": 1.5 } },
  "stop_events": { "game_over": { "bus": "music", "fade": 0.5 } } }
```

One event kind may appear in `events`, `music_events` and `stop_events` at once: the stop runs first, then the music switch, then the event's own sound. A `stop_events` entry names exactly one of `{"sound": "<name>", "fade": <seconds>}` (every playing copy of that one sound, the music too when it is that track, fades out, or stops at once without a `fade`, and nothing else on its bus is touched) or `{"bus": "<bus>", "fade": <seconds>}`. A bus fade fades what is playing at that moment; it does not lower the bus's volume, so a sound or a `music_events` track started afterwards plays at the usual level. To check the wiring in a test, make the player on a recording backend, `sounds.player(linterna::audio::NullBackend::recording())?`, hand it a tick's events with `handle_events(session.events(), 0.0, 10.0)` and read `backend().recorded()` (`crates/linterna/tests/sounds.rs` does this).

Sound captions help players who cannot hear: give an event's sound a `"caption": "footsteps"` and turn them on with `linterna::play(config).captions(true)` (off by default). When the sound plays and is in earshot, its caption shows at the bottom centre for three seconds, as `< footsteps` or `footsteps >` when it comes from that side, at most three at once, at the player's UI text scale. A caption is plain text, or a localization key: give the event's sound `"caption_key": "sound.footsteps"` instead (it wins over `"caption"`) and the runner looks the key up in the game's strings with the event, showing `[missing: <key>]` when there is none. An empty key is refused when the sounds load. For screen readers, `"announce": "polite"` or `"assertive"` on an event (it needs a `caption` or `caption_key`) speaks the caption too; see [Screen readers](screen-readers.md). Headless, `linterna::audio::captions::Captions::new(&config)` with `hear` and `lines` gives the same lines. In the browser they are off until the page calls the exported `set_captions(true)` (for example from its own accessibility toggle); `set_captions(false)` hides them again.

A sound effect loops when its `events` entry says `"looping": true`, for ambience such as a crowd or a machine's hum. It plays until something stops it: an event in its own `stop_on` list (`"stop_on": ["victory", "music_title"]`), a `stop_events` entry naming its sound, or the event again, which starts the loop over instead of stacking a second copy.

`AudioPlayer` also has `crossfade_music`, `stop_sound` and `fade_bus` for tools that drive it directly. When a sound is reloaded while the game runs, bytes that do not decode leave the loaded sound in place, so a half-saved file never silences it, and a successful reload stops the playing copies of the old data, the music included when it is that sound.

Sounds can be WAV or Ogg Vorbis. Ship Ogg: it is several times smaller in the binary and the browser download. In a game's crate under `crates/`, keep the WAV sources in `audio/source/<name>.wav` and run `cargo xtask audio`, which encodes each to `audio/<name>.ogg` with a pure-Rust Vorbis encoder and records what each file was made from in `audio/encoded.json`; `cargo xtask audio --check` fails if any file is stale. Then point the config and `.file(..)` at the `.ogg` files.

Long sounds stream: an Ogg sound longer than 10 seconds keeps only its compressed bytes and is decoded a packet at a time as it plays, on the desktop and in the browser, so a long track never sits in memory decoded, and looping music starts over without a gap. The 10 second threshold is the default of `longer_than`. Pick other sounds to stream, or change the length, with a `stream` section (every name in `sounds` must be a sound the config defines):

```json
"stream": { "sounds": ["theme"], "longer_than": 4 }
```

`AudioPlayer::is_streamed` says which sounds stream. Short effects are better decoded at load, which is what happens to every other sound (and to WAV files always). Streaming changes only how a sound is decoded: what plays and when is still decided by your events. Stops, fades and crossfades work the same on streamed sounds.

## Music that follows the game

Use a `score` in place of the starting `music` track. Set `bpm` to a positive whole number of beats per minute. This example starts a bass loop, brings in a pulse as danger rises and plays a bridge into a chase. Load the named files with `Sounds::file` as above. To try it without any files or speakers, run `cargo run -p audio --example score -- target/patrol.wav` with a fresh output path. The example synthesizes every sound and writes twelve seconds of stereo audio.

```json
{
  "sounds": { "bass": "bass.wav", "pulse": "pulse.wav", "rise": "rise.wav", "chase": "chase.wav", "hit": "hit.wav" },
  "score": {
    "bpm": 120, "beats_per_bar": 4, "start": "patrol",
    "intensity": "danger", "fade_seconds": 0.5,
    "sections": {
      "patrol": { "bars": 1, "layers": [
        { "sound": "bass" }, { "sound": "pulse", "gain": [0, 1] }
      ] },
      "turn": { "bars": 1, "layers": [{ "sound": "rise" }] },
      "pursuit": { "bars": 1, "layers": [{ "sound": "chase" }, { "sound": "pulse" }] }
    },
    "cues": {
      "spotted": { "section": "pursuit", "when": "bar", "bridge": "turn", "stinger": "hit" },
      "safe": { "section": "patrol", "when": "end" }
    }
  }
}
```

Emit `ctx.emit("danger", 0, 75)` to move three quarters of the way between each layer's two gains. Values clamp to 0 through 100. A layer defaults to full gain at both ends. The mix ramps from its current value over `fade_seconds` (default 0.25). Repeating the target leaves the ramp alone. Silent layers keep their place.

Emit `ctx.emit("spotted", 0, 0)` to play the hit on the next beat. On the next bar the bridge plays once, then pursuit loops. In the demo the alarm arrives at 3.25 seconds, the hit at 3.5, the bridge at 4 and pursuit at 6. A `safe` event returns to patrol at the end of the current loop. On each switch, including both ends of a bridge, the incoming section starts on the boundary and blends with the outgoing section for six milliseconds. This short fade is independent of `fade_seconds` and does not change stinger timing. A section cue accepts `beat` (default), `bar` or `end` for `when`. The latest section request wins. Repeating a request for the current section or the destination of a running bridge keeps playback moving and cancels a pending switch elsewhere. A stinger can still play on each request. A cue can contain just a stinger. Up to eight stingers can overlap, with the oldest dropped first.

Give each section 1 to 32 layers. Export each layer as a whole loop lasting `bars * beats_per_bar * 60 / bpm` seconds. The mixer fits the entire file to that duration, so a mismatched length changes pitch. Stingers play at their own rate. Score files, including long Ogg files, decode in full at load so the mixer can read every layer at the same musical position. Keep loops short to limit memory. Reloading a score file restarts the score.

Desktop and browser players use the music bus and its effects. After startup, `AudioPlayer::score_mode()` returns `Some(ScoreMode::Synchronized)` or `Some(ScoreMode::Crossfade)`. If the backend cannot start a synchronized score, each change of destination immediately crossfades over `fade_seconds` to the first layer with a positive low-intensity gain. If all low gains are zero, it uses the first positive high gain. A section with all gains zero stays silent. Put a usable standalone loop first. If the browser cannot create the software mixer, native Web Audio can still crossfade without bus effects. This path skips bridges, intensity changes and stingers. Stopping music or switching to a regular track leaves score mode and cancels pending cues. Stopping an individual layer silences it until the next explicit section entry. Call `start_score()` to restart and get a loading error if any asset is missing.

The audio clock counts rendered frames. Send events from the simulation and keep gameplay independent of playback, device availability and audio timing. For headless checks use `linterna::audio::RenderBackend::new(48000)` and pull interleaved stereo through `player.backend_mut().render_stereo(&mut samples)`.

## Audio effects

Each bus (`Bus::Music`, `Bus::Sfx` and `Bus::Master`) holds an effect chain of up to `MAX_BUS_EFFECTS` (4) effects; entries past that passed to `set_effects` are ignored. The `Music` and `Sfx` chains process their own bus before the two mixes meet on `Master`, where `Master`'s chain runs last. An empty chain bypasses processing with bit-identical output. `set_effects` allocates any delay lines up front and resets that bus's effect state, so rendering never allocates. `effects(bus)` reads the chain back.

```rust,fragment
use linterna::audio::{Bus, Effect};

// Muffle music while underwater and add a cavern echo plus reverb to sound effects.
player.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 600.0 }]);
player.set_effects(
    Bus::Sfx,
    &[
        Effect::Echo { delay_ms: 140.0, feedback: 0.45, mix: 0.35 },
        Effect::Reverb { room: 0.7, damping: 0.3, mix: 0.4 },
    ],
);
// Clear a bus's effects when returning to normal play.
player.set_effects(Bus::Music, &[]);
```

The four effects:

- `Effect::LowPass { cutoff_hz }` and `Effect::HighPass { cutoff_hz }` are second-order filters, with the cutoff clamped to 10 Hz up to 0.45 times the sample rate.
- `Effect::Echo { delay_ms, feedback, mix }` clamps `delay_ms` to 1 to 2000, `feedback` to 0 to 0.95 and `mix` to 0 to 1. An impulse plays dry at `1 - mix`, repeats first at `delay_ms` with amplitude `mix`, and each following repeat is scaled by `feedback`.
- `Effect::Reverb { room, damping, mix }` is a small stereo reverb, with all three clamped to 0 to 1.

A parameter that is not a finite number turns that effect into a bypass, so rendering never produces NaN or infinity. Bus volumes and `AudioPlayer::silence_music` apply after each bus's effects, so muting a bus silences an echo or reverb tail too. In the browser, sounds playing or started while a bus has effects go through the software mixer, so live changes behave the same as on the desktop. `Mixer::set_effects` takes the same arguments when you render into buffers yourself. Effects are output, set by your own code from the game's state, and never part of a state, hash or replay.
