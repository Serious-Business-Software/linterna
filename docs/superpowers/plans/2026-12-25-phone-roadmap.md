# Phone roadmap

The owner approved all of this on 2026-12-25. Phones are a priority. Work runs in lanes; each lane follows [the process](../../PROCESS.md), and the main session reviews, gates and merges. Lanes A and B start first, and the rest follow as machines and disk allow. The owner added lanes J to P the same day, after a review of what iOS 26 and 27 offer. Lane J goes first among them.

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
| J | Resizing and iPhone Duo: the picture and controls adapt when the window changes size or the phone folds | contract, first of the iOS lanes |
| K | Game Center challenges and activities: timed score rounds between friends, and opening a game at a given level from Apple's Games app | after lane D |
| L | iCloud saves through Apple's Game Save (iOS 26 and later) | an adapter on the engine's cloud saves |
| M | Performance reports from real players: frame rate and out-of-memory closures by game state, such as "level 3" | short plan, alongside lane C |
| N | Large downloads: a small install, with levels, art and languages fetched when needed | contract, provider-neutral with Apple's Background Assets as one adapter |
| O | System accessibility settings: read the phone's own choices, such as reduced motion | short plan |
| P | On-device AI: characters or hints written on the phone with no server | contract; its output is recorded like any other input |
| Q | The face as a control: gaze, blinks and head angle | extends the phone input contract; asked for by the owner on 2026-12-25 |

Rules for every lane: a game reads only recorded inputs; nothing starts a sensor or asks for permission unless the game asks for it; a service sits behind an engine trait with adapters; `unsafe` stays in the two native crates; and the release notes say what has not been tried on a real device.

Why lane J is urgent: apps built with the iOS 27 SDK are no longer kept full screen by `UIRequiresFullScreen`, which the generated Xcode project sets today, and App Store uploads must use that SDK from April 2027. Apple also says the iPhone Duo's inner screen ignores a game's orientation lock. Sources: [the full-screen change](https://developer.apple.com/documentation/technotes/tn3192-migrating-your-app-from-the-deprecated-uirequiresfullscreen-key), [iPhone Duo](https://developer.apple.com/iphone-duo/prepare/), [upload requirements](https://developer.apple.com/app-store/submitting/).

Not planned now: location, and uses of the camera other than lane Q.
