# Input contract fixtures

The Pong and Lantern replay and Shell save files were recorded using the
pre-cutover source at `ab1df57`, seed 19, and each game's default configuration.
The seven ticks are Start, movement with a mouse report, idle, Back, idle,
Start, and movement with a mouse report. The two short replay variants remove
only trailing idle player slots. The original writer always emits four slots.

| Game | Final replay hash | Shell save hash |
| --- | --- | --- |
| Pong | `36c22fa30c3a0518` | `c87991358d0e0472` |
| Lantern | `1c9293ff0315e9d4` | `5703cf48951190ec` |

The longer headless baselines are Pong bot versus bot at tick 3600
(`125a5681757a3348`) and Lantern with the bot at tick 600 (`e8aecd14507a9b7f`).
