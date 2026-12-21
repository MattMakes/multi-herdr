# A language rule keeps its evidence, and a retro archives it to test that it is still needed

Each rule has an append-only JSON Lines file `evidence/<id>.jsonl` in its
store, written only by `horch rules` commands. The events are `created`,
`state`, `declined`, `reworded`, `found`, `clean` and `unmeasured`. The ledger
database holds no evidence: a migration blocks older horch binaries, and a
committed project store must carry its evidence in files. The function
`verdict` in `crates/horch-core/src/langrules/evaluate.rs` is pure. From the
evidence summary, the result of the run and the settings, it gives each rule
that matches a changed file 1 verdict: keep, reword, archive, restore or
remove. The retro task runs `horch rules evaluate --run <slug> --check` as its
ledger check, so the orchestrator cannot skip it.

A rule that is always injected never shows whether the bad pattern would come
back without it, because a clean run fits both cases. Archiving is the test.
After `archive_after_clean_runs` clean runs in a row, horch archives the rule
and stops injecting it. A later review that finds the pattern (`found`, not
injected) proves the rule is needed: it is restored, and it then needs twice
as many clean runs before the next test. If `remove_after_clean_runs` more
matching runs stay clean, or the archive is `remove_after_days` old, the rule
is proven not needed, and the retro proposes to remove it.

A verdict that a script proves from recorded evidence and that changes no rule
text is applied with no approval: archive by clean streak, archive of a project
rule that matches no tracked file, and restore of a rule that a script
archived. Each is undone by 1 command (`horch rules restore`, `horch rules
archive`), and the retro list shows it as "applied by script". `auto_apply:
false` makes them wait. A restore of a rule that the operator archived, a
reword, a removal, an archive by judgement, an archive for an unmeasured
streak, a new rule and a new text always wait for the operator: they change
what agents are told, or they delete text.

## Consequences

- The evidence format is on disk in the user's stores (door 3 of the design).
  A reader skips a line that does not parse or has a higher `v`, and counts it.
- A script that changes the store with no approval is a decision of the
  operator (door 5 of the design). The 4 numbers of the settings (5, 5, 180
  and 2) are a starting point and can change in `config.yaml`.
- An analyser that cannot run gives `unmeasured`, never `clean`, so a missing
  tool never archives a rule.
- `langrules` reads no clock and no environment. The caller passes `today` and
  `at`, so every row of the verdict table has a unit test.
