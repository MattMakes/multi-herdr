# Units of the skill graph are shaped by mutation testing

Mutation testing shapes the code of `skill_graph`, not only its tests. A
mutant of a unit must change 1 visible result, and 1 test must name it.

- **1 rule, 1 owner.** Rarity, saturation, length normalization, field
  weighting, the phrase bonus, word folding, synonym expansion, the
  eligibility class, the confident match and findability are separate named
  units. No rule is written in 2 places, because a mutant in 1 copy survives
  behind the other. `search/` is split along these units, and each file is
  small enough for a whole-file run of `cargo mutants`.
- **A unit reads values.** Its inputs and outputs are values. It reads no
  file, no clock and no environment. The loaders in `skill_graph` read files,
  and they are outside the units.
- **No quiet default.** A missing or broken input is an error or a named
  variant of the result. A teammate file that does not parse is reported as a
  warning, a failed search fails the confident match with its reason, and the
  mapping from edge types to weights names every type.
- **No catch-all arm** on an enum of the skill graph, so a new variant does
  not compile until its behaviour is decided.
- **A surviving mutant is answered by delete, split or test,** in that order.
  Delete: the code changes nothing that anyone can see. Split: the unit does
  2 things and a test of 1 hides the other. Test: the behaviour is real and no
  test states it.
- **A named parameter is read in 1 place,** and a parameter whose removal
  changes no golden query and no test is deleted.

A test that agrees with the code only because the code produced its
expectation proves nothing. A surviving mutant shows such a test, or code
that nothing needs, before the merge.

## Consequences

- **`.cargo/mutants.toml` lists every file of `skill_graph` and its 2
  telemetry files,** and
  `just mutants` runs 1 pass per file, outside the gate and CI.
- **Each `mut_NN_*` test has a row in `docs/specs/mutation-tests.md` or in a
  file of `docs/specs/mutation-tests/`.** The row names the mutation that made
  it fail.
- **A file whose run takes over 45 minutes is split,** not limited to named
  functions.
