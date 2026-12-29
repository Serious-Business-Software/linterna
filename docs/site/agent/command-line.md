---
title: "Command line reference"
weight: 30
description: "Every linterna command and its options, as the program prints them."
engine_version: "0.19.1"
---

This page is generated from the program's own `--help` text, so it matches this version exactly.

## linterna

```text
Linterna, a game engine for AI agents

Usage: linterna <COMMAND>

Commands:
  run             Open a window and run a scenario
  capture         Simulate headlessly to a tick and write one PNG
  bench-frames    Run full screen with uncapped present for a fixed number of frames and print JSON timings
  skel-bench      Time skeletal animation on rule 33's bench character and print the figures
  play            Play a game with W/S and Space for player 1, or Up/Down and Enter for player 2
  game-run        Run a game headlessly for a number of ticks and print its hash (optionally recording a replay)
  game-capture    Run a game to a tick and write one PNG of it
  game-state      Run a game to a tick and print its state as JSON
  game-verify     Re-run a game replay and report the first tick that differs
  game-branch     Branch a replay: change config values or inputs from a tick, re-run, and print where the two futures part
  repl            Read one JSON agent command per stdin line and print one JSON answer per line, until end of input
  mcp             Serve the agent commands as MCP tools over stdin and stdout, for an MCP client to launch
  goals           Design by goals: evaluate or tune a goals file with a game's bots, reproduce a report or query its replays
  rooms           Generate levels from room templates headlessly: one seed with a preview, a sweep of seeds, or a benchmark
  pack            Build and inspect `.lpak` content packs
  online          Play a game online with rollback netplay: host a room and share its code, or join one by code
  netplay-server  Run the development lobby and relay server (plain ws://, for local play and a LAN)
  help            Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## linterna run

```text
Open a window and run a scenario

Usage: linterna run [OPTIONS] --scenario <SCENARIO>

Options:
      --scenario <SCENARIO>  
      --threads <THREADS>    [default: multi] [possible values: single, multi]
      --camera <CAMERA>      [default: arena] [possible values: arena, follow]
      --uncapped             Present without waiting for vertical sync when the display allows it
      --scripted             Ignore the keyboard and follow the scenario script
  -h, --help                 Print help
```

## linterna capture

```text
Simulate headlessly to a tick and write one PNG

Usage: linterna capture [OPTIONS] --scenario <SCENARIO> --tick <TICK> --out <OUT>

Options:
      --scenario <SCENARIO>  
      --tick <TICK>          
      --out <OUT>            
      --size <SIZE>          [default: 1920x1080]
      --camera <CAMERA>      [default: arena] [possible values: arena, follow]
      --threads <THREADS>    [default: multi] [possible values: single, multi]
  -h, --help                 Print help
```

## linterna bench-frames

```text
Run full screen with uncapped present for a fixed number of frames and print JSON timings

Usage: linterna bench-frames [OPTIONS] --scenario <SCENARIO>

Options:
      --scenario <SCENARIO>  
      --frames <FRAMES>      [default: 1200]
      --warmup <WARMUP>      [default: 240]
      --camera <CAMERA>      [default: arena] [possible values: arena, follow]
      --threads <THREADS>    [default: multi] [possible values: single, multi]
  -h, --help                 Print help
```

## linterna skel-bench

```text
Time skeletal animation on rule 33's bench character and print the figures

Usage: linterna skel-bench [OPTIONS]

Options:
      --iterations <ITERATIONS>  Ticks to time [default: 10000]
  -h, --help                     Print help
```

## linterna play

```text
Play a game with W/S and Space for player 1, or Up/Down and Enter for player 2

Usage: linterna play [OPTIONS] <GAME>

Arguments:
  <GAME>  

Options:
      --config <CONFIG>        A config file; the game's built-in default when omitted
      --set <SET>              Override one config value: `<json-pointer>=<json>`, for example `--set /p2="bot"`. The pointer must exist
      --seed <SEED>            [default: 1]
      --bindings <BINDINGS>    Optional JSON key/mouse/gamepad bindings file
      --audio <AUDIO>          Optional JSON audio config file overriding the game's built-in audio
      --mute                   Disable audio output and use the silent backend
      --shell                  Open the title and pause menus. Escape pauses play
      --save-slot <SAVE_SLOT>  Load this shell save slot if present and save to it on close
      --record <RECORD>        Save the live game's replay to this path when the window closes
      --replay <REPLAY>        Watch a recorded replay instead of playing
      --speed <SPEED>          Replay speed: ticks of the recording per real-time tick [default: 1]
  -h, --help                   Print help
```

## linterna game-run

```text
Run a game headlessly for a number of ticks and print its hash (optionally recording a replay)

Usage: linterna game-run [OPTIONS] --ticks <TICKS> <GAME>

Arguments:
  <GAME>  

Options:
      --ticks <TICKS>    
      --record <RECORD>  
      --config <CONFIG>  A config file; the game's built-in default when omitted
      --set <SET>        Override one config value: `<json-pointer>=<json>`, for example `--set /p2="bot"`. The pointer must exist
      --seed <SEED>      [default: 1]
  -h, --help             Print help
```

## linterna game-capture

```text
Run a game to a tick and write one PNG of it

Usage: linterna game-capture [OPTIONS] --tick <TICK> --out <OUT> <GAME>

Arguments:
  <GAME>  

Options:
      --tick <TICK>      
      --out <OUT>        
      --size <SIZE>      The image size; the game's screen size by default (1280x720 for a landscape game)
      --config <CONFIG>  A config file; the game's built-in default when omitted
      --set <SET>        Override one config value: `<json-pointer>=<json>`, for example `--set /p2="bot"`. The pointer must exist
      --seed <SEED>      [default: 1]
  -h, --help             Print help
```

## linterna game-state

```text
Run a game to a tick and print its state as JSON

Usage: linterna game-state [OPTIONS] --tick <TICK> <GAME>

Arguments:
  <GAME>  

Options:
      --tick <TICK>      
      --config <CONFIG>  A config file; the game's built-in default when omitted
      --set <SET>        Override one config value: `<json-pointer>=<json>`, for example `--set /p2="bot"`. The pointer must exist
      --seed <SEED>      [default: 1]
  -h, --help             Print help
```

## linterna game-verify

```text
Re-run a game replay and report the first tick that differs

Usage: linterna game-verify <REPLAY>

Arguments:
  <REPLAY>  

Options:
  -h, --help  Print help
```

## linterna game-branch

```text
Branch a replay: change config values or inputs from a tick, re-run, and print where the two futures part

Usage: linterna game-branch [OPTIONS] <REPLAY>

Arguments:
  <REPLAY>  The replay to branch, inside the current directory

Options:
      --at <AT>            The tick the change starts at [default: 0]
      --set <SET>          A config override `/pointer=json`, applied from tick 0; repeatable
      --inputs <INPUTS>    A JSON file holding the replacement `inputs` (one object, or one per tick)
      --ticks <TICKS>      How many ticks the replacement inputs cover
      --until <UNTIL>      The last tick compared (the replay's length by default)
      --diff-at <DIFF_AT>  A tick to diff the two states at; repeatable
      --watch <WATCH>      A JSON pointer to compare; repeatable. Any of watch, ignore or ignore-initial compares states, not hashes
      --ignore <IGNORE>    A JSON pointer left out of the comparison; repeatable
      --ignore-initial     Ignore every pointer that already differs at tick 0, so a config change is judged by its effects
  -h, --help               Print help
```

## linterna repl

```text
Read one JSON agent command per stdin line and print one JSON answer per line, until end of input

Usage: linterna repl [OPTIONS]

Options:
      --root <ROOT>  Command paths resolve against this directory, and files outside it are refused. Captures default to `<root>/.linterna/captures` [default: .]
      --previews     Include in-development game previews in agent sessions
  -h, --help         Print help
```

## linterna mcp

```text
Serve the agent commands as MCP tools over stdin and stdout, for an MCP client to launch

Usage: linterna mcp [OPTIONS]

Options:
      --root <ROOT>  Command paths resolve against this directory, and files outside it are refused. Captures default to `<root>/.linterna/captures` [default: .]
      --previews     Include in-development game previews in agent sessions
  -h, --help         Print help
```

## linterna goals

```text
Design by goals: evaluate or tune a goals file with a game's bots, reproduce a report or query its replays

Usage: linterna goals [OPTIONS] <COMMAND>

Commands:
  evaluate   Evaluate the base config of a goals file and write a report; prints the report's path last
  reproduce  Re-run a report's evaluations and check their records and digests
  tune       Tune a goals file's parameters toward its goals and write a report; prints the report's path last
  query      Run a condition over a report's kept replays: per replay, the first tick it holds and how many ticks it holds
  worker     Run one shard of goal runs for a coordinator: the shard on stdin, `LGW1` lines on stdout (rule 21)
  help       Print this message or the help of the given subcommand(s)

Options:
      --bench            With `evaluate`: time the evaluation on one job and on `--jobs`, and print runs and ticks per second and the parallel efficiency
      --remote <REMOTE>  With `evaluate` or `tune`: run on the hosts this file lists (rule 21), each at this checkout's commit
  -h, --help             Print help
```

## linterna rooms

```text
Generate levels from room templates headlessly: one seed with a preview, a sweep of seeds, or a benchmark

Usage: linterna rooms <COMMAND>

Commands:
  generate  Generate one level and print its JSON summary; exits 1 with the error when there is none
  sweep     Generate every seed in `a..b` and print a report of successes, failures and statistics
  bench     Time generation per seed and print the figures
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## linterna pack

```text
Build and inspect `.lpak` content packs

Usage: linterna pack <COMMAND>

Commands:
  build    Build a `.lpak` file from a pack folder and print a JSON summary
  inspect  Inspect a pack folder or `.lpak` file and print a JSON summary
  help     Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## linterna online

```text
Play a game online with rollback netplay: host a room and share its code, or join one by code

Usage: linterna online [OPTIONS] --relay <RELAY> <GAME>

Arguments:
  <GAME>  

Options:
      --relay <RELAY>    The relay's base URL: `ws://127.0.0.1:9300` for `linterna netplay-server`, or a deployed `wss://` relay
      --host             Create a room and print its code; the match starts when the other player joins
      --join <JOIN>      Join the room with this code (case, spaces and dashes do not matter)
      --name <NAME>      The name the room shows [default: Player]
      --headless         Play without a window, with scripted inputs, and print JSON lines: the code (host), then the confirmed hash
      --ticks <TICKS>    With `--headless`: stop once this many ticks are confirmed [default: 600]
      --script <SCRIPT>  With `--headless`: the input script's seed [default: 1]
      --seed <SEED>      The match seed (the host's is used); random when omitted
      --record <RECORD>  With `--headless`: write the confirmed replay here (and `desync.json` beside it after a desync)
  -h, --help             Print help
```

## linterna netplay-server

```text
Run the development lobby and relay server (plain ws://, for local play and a LAN)

Usage: linterna netplay-server [OPTIONS]

Options:
      --bind <BIND>  The address to listen on; `0.0.0.0` serves the LAN [default: 127.0.0.1]
      --port <PORT>  [default: 9300]
  -h, --help         Print help
```
