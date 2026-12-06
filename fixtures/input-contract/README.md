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

## Registering an implementation

The integration targets in `crates/runtime/tests` register the scripted
reference implementations. A new target can import the matching
`input_*_cases` module and call its existing case functions. Build a
`Fixture` with the coordinator and resolver under test using
`Fixture::with_live`. The named-binding cases accept a resolver directly,
and the ordered-batch cases accept any preloaded `InputBackend`. Feed each
adapter the equivalent native or browser fixture trace before running the
batch case. The touch, text, settings and rumble cases accept test drivers
for sending reports, supplying settings bytes or inspecting output.

Run the cases supported by the implementation and register the unsupported
rumble case when the host offers no actuator. The JSON traces are the
expected recorded tick values and can be used across adapter registrations.
