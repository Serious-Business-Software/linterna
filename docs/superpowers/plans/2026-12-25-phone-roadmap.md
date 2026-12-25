# Phone roadmap

The owner approved all of this on 2026-12-25. Phones are a priority. Work runs in lanes; each lane follows [the process](../../PROCESS.md), and the main session reviews, gates and merges. Lanes A and B start first, and the rest follow as machines and disk allow.

| Lane | What | Before building |
| --- | --- | --- |
| A | Motion, up to five fingers, and named haptics: the [phone input contract](../specs/2026-12-25-phone-input-contract.md) | approved |
| B | Touch controls a player can move, resize, fade and swap for left-handed play, and the same controls in a phone's browser | short plan |
| C | Phone speed: measure 3D on a real phone, lower quality when the phone is hot or saving power, 120 Hz screens | measure first |
| D | Leaderboards, achievements and friends through Game Center and Google Play Games, and buying through Google Play | adapters on the engine's provider-neutral services |
| E | Sharing a picture, a clip or a "beat my run" link from the share sheet | short plan |
| F | Reminders, off until the player turns them on, and home screen widgets | contract |
| G | Nearby play: two phones in a room with no server | contract, on top of the netplay transport |
| H | Microphone as a control, recorded like motion | extends the phone input contract |
| I | Apple Pencil pressure and tilt | extends the phone input contract, after lane A |

Rules for every lane: a game reads only recorded inputs; nothing starts a sensor or asks for permission unless the game asks for it; a service sits behind an engine trait with adapters; `unsafe` stays in the two native crates; and the release notes say what has not been tried on a real device.

Not planned now: camera, augmented reality and location.
