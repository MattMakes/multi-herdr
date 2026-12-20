# Bot balance loop: more artifacts

This file is part of `godot-bot-balance-loop`. `SKILL.md` lists the core artifacts. These artifacts serve the
shared pipeline, wall triage, the full-run bot and telegraph parity.

- **Shared skill draw**: 1 seeded module that adds misses, used by every tool.
- **Tool generator**: copies peer tools and applies shared patches by asserted exact-match replacement.
- **Row setter**: edits 1 data row by unique text, asserts 1 match, re-exports, and restores on exit with a `trap`.
- **Wall finder**: replays a snapshot as a baseline, then with +1 level per upgrade, and ranks the probes.
- **Full-run bot and segment driver**: real-input play with snapshots, a state file, resume and stop flags.
- **Findings format**: kind (GAMEPLAY, BALANCE, PERF, BUG, POLISH), evidence, 2 or 3 options, a recommendation.
- **Proposal file**: before and after tables per row, the lever, the seeds and the log tags.
- **Telegraph parity test**: per attack, record telegraph and hit, and assert kind, centre and size agree.

## Build the shared skill draw

1. Write 1 GDScript module that every fight tool loads by path at run time. Do not give it a `class_name` that a
   tool names at compile time.
2. Seed it from the fight seed and the steering name only, with its own `RandomNumberGenerator`. Never use the
   global random functions, which other game code also draws from.
3. Give it 1 call per decision that can miss, for example "does the bot dodge this telegraph", with a miss rate per
   steering. The tight line misses least; the wide line misses most.
4. Check: run 1 steering on 20 seeds and count distinct outcomes. A count near 20 is the goal; a count of 1 to 5
   means the draw does not reach the decisions that matter. Run the same seed twice and compare the logs: they
   must be equal.

## Build the tool generator

1. List each peer tool and the shared patch: the skill draw, the case seams and a guard that the right encounter
   rises.
2. For each patch, write the old text and the new text. Before each replacement, assert that the old text occurs
   exactly 1 time in the copy. Stop with an error on 0 or 2 or more matches; never patch the first match.
3. Write each patched copy to its own file with its own role name and save tag. Never edit the peer tool in place.
4. Check: each generated tool parses, and a smoke run of 1 seed prints 1 valid JSON line per try with every field.

## Build the row setter

1. Run it from the repository root only. A run from another folder edits a copy, and the fights use the old row.
2. Take the data file, the unique old row text and the new row text. Assert that the old text occurs exactly 1 time.
3. Copy the file to a backup, set a `trap` on exit that restores the backup, then write the new row and run the
   export that the game reads.
4. Print the row as the game reads it after the export, and log that value in each fight row.
5. Check: after the batch ends, or after it is cut, `git diff` on the data file is empty.
