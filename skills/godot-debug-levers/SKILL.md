---
name: godot-debug-levers
description: "Use when a Godot 4 game needs debug levers: start flags and a debug boot that jump a tester, a playtest or a capture to any point of progression in seconds. Load it at the start of a game goal, before the first playtest task, and when a ticket or the operator says debug levers, debug boot, cheat flags, jump to a level or wave, skip ahead, skip the intro, god mode, unlock all, give currency, fixed seed, or \"it takes too long to reach the late game, the boss or the ending\". Also use it to write a ticket that names a lever. Not for automated balance bots (godot-bot-balance-loop)."
---

# Godot Debug Levers

Debug levers put a tester or a capture at any point of the game in seconds. A
boot scene reads flags, calls the functions of the game, and opens the game.

The templates ran on Godot 4.7.2 in a fixture project: all levers, the refusals,
an export pack with and without the exclude filter, and the refusal in a debug export.

## When to add levers

- Add them at the start of a game project, before the first playtest task.
- In an old project, add them before the next playtest, capture or review of a
  point that takes more than 2 minutes of play to reach.
- Add the lever of a new system in the ticket that adds the system.

## The 4 rules

1. **1 source of truth.** A lever calls the function that the game itself calls.
   It holds no price, table, unlock rule or formula. A lever that writes a
   number into state makes a point that real play cannot reach.
2. **Not shipped.** The levers live in `tools/debug/`. Every export preset
   excludes that folder. No file of the game names it.
3. **Never in an export build.** The boot refuses to run outside the editor
   binary (`OS.has_feature("editor")`). `OS.is_debug_build()` is not enough: it
   is true in a debug export.
4. **Never the player save.** Every run uses a save slot that starts with
   `debug`, and the slot lever runs first.

## The levers

| Flag | What it does | Game function it calls |
| --- | --- | --- |
| `--save-slot=<name>` | Save-slot guard. Default `debug`. A name without the prefix `debug` is refused | The function that selects the save slot |
| `--skip-intro` | No intro, logo or tutorial | The skip that the player can press |
| `--seed=<n>` | Fixed seed | The seed setter of the game random source |
| `--unlock-all` | Every unlock | A loop on the award function of the unlocks |
| `--grant=<currency>:<amount>` | Currency | The award function of the wallet |
| `--level=<n>` | Opens level `n` | The level loader |
| `--wave=<n>` | Starts at wave `n` | The wave start of the wave director |
| `--god-mode` | The player takes no damage | The invulnerability setter of the player |
| `--speed=<x>` | Time scale, 0.1 to 16 | `Engine.time_scale` |

The levers of `ORDER` in the template run in that order: the save slot first,
the level before the wave and god mode. `--speed` is not in `ORDER` or `ROUTES`:
`apply()` sets `Engine.time_scale` itself, after the `ORDER` loop, so the speed
never changes the time of a lever that runs before it.

- Leave out a lever that the game has no system for: delete its row from `FLAGS`,
  `ORDER` and `ROUTES` (for `--speed`, delete its row from `FLAGS` and its block
  at the end of `apply()`).
- Add a named point (an ending, a shop, a results screen) as a new flag that
  calls the function that opens that screen in play.
- `--god-mode` and `--speed` change how the game plays. Do not use them for
  evidence of balance, damage or pacing.
- `--grant` and `--unlock-all` make a point for a look at a screen. For evidence
  of progression, replay real clears through the completion event of the game.

## How a lever is passed

- **Command line:** user arguments after `--`:
  `godot --path . res://tools/debug/DebugBoot.tscn -- --level=3 --wave=5 --seed=7`
- **Headless runs and captures:** the environment variable `DEBUG_LEVERS` holds
  the same flags. `godot-run.sh` is a script of the **godot-build-verify** skill,
  not of the project. Get its path with
  `horch skills path godot-build-verify --script scripts/godot-run.sh`, and check
  that the printed file exists before the run. Without horch, use the
  `scripts/godot-run.sh` file in the folder of the installed `godot-build-verify` skill.
  `DEBUG_LEVERS="--level=3 --seed=7" bash "$RUN" --path . --quit-after 900 res://tools/debug/DebugBoot.tscn`,
  where `RUN` holds that path.
- A flag on the command line wins over the same flag in the variable.
- `-- --help` prints the flags.
- Good: `DEBUG_BOOT ready scene=<path>`. Bad: `DEBUG_BOOT ERROR <reason>` and
  exit code 1. An unknown flag is an error.

## Read a boot error

Each `DEBUG_BOOT ERROR` line names its cause. Fix the cause, then run the same
flags again:

| Reason in the line | Cause | What to do |
| --- | --- | --- |
| `levers run only from source, never in an export` | The run used an export binary or an export template | Run the editor binary on the project folder (`--path .`) |
| `<flag>: unknown lever`, `needs a value`, `takes no value`, `needs a whole number` | A wrong flag | Fix the flag; `-- --help` lists them |
| `--save-slot: the name must start with 'debug'` | The slot is not a debug slot | Use a slot name that starts with `debug` |
| `<flag>: no route in ROUTES` | The flag is in `ORDER` but has no row in `ROUTES` | Add the route, or delete the flag |
| `<flag>: <node> has no method <method>` | The autoload path is wrong, the method name is wrong, or no node joined the group in 600 frames (the group wait of `WAIT_FRAMES`) | Check the autoload name in `project.godot`, the method name, and that the scene that adds the node to the group is open |
| `<flag>: the game refused <value>` | The game function returned `false` | Read that function; the value is out of range or the state does not allow it |
| `the game did not open a scene` | The levers ran, but no new scene became current in 600 frames | Check that `application/run/main_scene` is set, or that the `--level` route calls a function that changes the scene, not one that only stores the level number |
- A windowed run writes to the real `user://`. Set a private home for it:
  `HOME="$PWD/.godot/horch-home" godot --path . ...` on macOS. On Linux, set
  `XDG_DATA_HOME` to that path.

## Build the levers

1. **Copy the templates.** Copy `references/DebugLevers.gd` and
   `references/DebugBoot.gd` to `tools/debug/` of the project.
   Check: `ls tools/debug` shows the 2 files.

2. **Write the boot scene** `tools/debug/DebugBoot.tscn`:

   ```
   [gd_scene load_steps=2 format=3]

   [ext_resource type="Script" path="res://tools/debug/DebugBoot.gd" id="1_boot"]

   [node name="DebugBoot" type="Node"]
   script = ExtResource("1_boot")
   ```

   Check: the project import prints no `ERROR:` line for it.

3. **Fill `ROUTES`.** Each row is a node and a method. The node is a path of an
   autoload (`/root/Wallet`) or a group (`group:player`). A group waits until a
   node joins it, at most 600 frames. The routes in the template are examples.
   If the game has no function for a lever, send `QUESTION:` with the smallest
   function to expose. Do not write the state in the lever.
   A method can be a coroutine. A method that returns `false` stops the boot.
   Check: `grep -n '"/root/\|"group:' tools/debug/DebugLevers.gd` shows only
   names that the game has.

4. **Guard the save.** An autoload can load or write a save before the boot
   scene starts. Read the `_ready` of each autoload. If one writes a save, use
   the private home for every lever run.
   Check: the checksum of the player save is the same before and after a run.

5. **Exclude the folder.** Add `tools/debug/*` to `exclude_filter` of every
   preset in `export_presets.cfg`.
   Check: the 2 counts of this command are equal:
   `grep -c '^exclude_filter=' export_presets.cfg; grep -c '^exclude_filter=.*tools/debug/\*' export_presets.cfg`

6. **Search the game files for the folder name**, after your last edit of them:
   `grep -rn "tools/debug" --include='*.gd' --include='*.tscn' --include='*.tres' --include='project.godot' . --exclude-dir=tools --exclude-dir=.godot`
   Check: it prints nothing. A test file may name the folder.

7. **Prove the export.**
   `bash "$RUN" --path . --export-pack '<preset>' /tmp/levers.zip`, with `RUN` set
   as in "How a lever is passed".
   Check: `unzip -l /tmp/levers.zip | grep -i debug` shows no lever file.

8. **Run each lever 1 time**, then 1 run with a bad flag.
   Check: each good run prints `DEBUG_BOOT ready`, no `SCRIPT ERROR`. The bad
   run prints `DEBUG_BOOT ERROR` and exits 1. For any other error, use
   "Read a boot error".

9. **Parse-check the scripts** with the checker of step 5 of the
   **godot-build-verify** workflow ("Run the parse check"): it writes the
   checker of its `references/parse-check.md` to `.godot/horch-home/parse_check.gd`.
   `--check-only` exits 0 on a parse error: do not gate on it alone.
   Check: `PARSE_CHECK checked=<n> failed=0`.

10. **Commit** `tools/debug/` and the change to `export_presets.cfg` in 1 commit.
    Check: `git status --short tools/debug export_presets.cfg` prints nothing.

11. **Report the levers** in your last message with this table and these 2 lines:

    | Flag | Game function it calls | Effect in the game |
    | --- | --- | --- |

    `Left out: <each flag of "The levers" that the project does not have, and why>`
    `Missing game functions: <the smallest function to expose for each, or none>`

    Check: the table has 1 row for each row of `ROUTES`, with its node and method.

## How a ticket names a lever

- A playtest, capture or review ticket gives the full flags, not a description:
  `**Start:** DEBUG_LEVERS="--level=12 --wave=8 --seed=7 --grant=gold:500"`
- It names the expected line: `DEBUG_BOOT ready scene=res://levels/12.tscn`.
- A ticket that needs a point that no flag reaches blocks on a ticket that adds
  the lever. The ticket that adds it names the flag and the game function.
- A worker reports each lever run with its flags and its last `DEBUG_BOOT` line.
