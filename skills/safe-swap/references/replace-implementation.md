# Replace an implementation

Addition (not in the book). Every technique in this file is an addition. The book adds new code next to old code. It does not describe how to route all callers to a new implementation and remove the old one. These are standard engineering practices.

Choose the technique:

| Situation | Use |
|---|---|
| The old code is called through many call sites inside 1 codebase | branch by abstraction |
| The old code is a whole subsystem or service with an entry point (route, command, queue) | strangler |
| The change alters stored data, a file format or a wire protocol | expand, migrate, contract (with 1 of the above) |
| Callers outside the codebase depend on the API | the public API rules (with 1 of the above) |

## Branch by abstraction

**When:** you replace a component that many call sites inside the codebase use, and you want each step to build, pass the tests and be shippable.

**Procedure:**

1. Pin the present behavior of the component with `characterization-tests`. Check: a deliberate break of the old component fails a test.
2. Add an abstraction (trait, interface, function type) that describes what the callers use. Make the old component implement it. Check: build and tests pass. Commit as a structure commit.
3. Move the callers to the abstraction, a few at a time. Check: build and tests pass after each batch. Commit each batch as a structure commit.
4. Build the new implementation behind the abstraction with the `tdd` skill. Run the same characterization tests against it too, through the abstraction. Check: the shared contract tests pass for both implementations. Record each test that fails on the new one: it is a difference to triage (`differential-runs.md`).
5. Add 1 switch that selects the implementation (see "The switch"). The default is the old one. Check: all tests pass with the switch off and with it on.
6. Run old and new side by side and compare (`differential-runs.md`). Check: the difference triage is done.
7. Turn the switch on, in stages if the code runs in production (`cutover-and-cleanup.md`). Keep the old path as the rollback.
8. When the stop rule of the cutover is met, remove the switch and the old implementation (`cutover-and-cleanup.md`). Check: no caller of the old implementation is left.
9. If the abstraction now has 1 implementation and no test double uses it, decide if it stays. Keep it if it is a real seam for tests. Inline it if it is not.

**Why safe:** each step builds, passes the tests and can ship. The old code stays live until the evidence says the new code matches. The switch is the rollback.

**Limits:** step 3 can be large when the callers use the component in many shapes. The abstraction must cover what callers use, not what the old code exposes. An abstraction shaped after the old code makes the new code copy its faults.

**Debt:** the switch and the old implementation, until step 8. An abstraction with 1 implementation after step 9, if you keep it.

Pseudo-code:

```text
interface RateSource: rate(code) -> Rate?

OldRateFile implements RateSource      # existing code, unchanged body
NewRateService implements RateSource   # built with TDD

rate_source():
    if switch("rates.new"): return NewRateService(...)
    return OldRateFile(...)
```

Rust. A trait is the abstraction. The switch selects a `Box<dyn RateSource>` in 1 place.

```rust
pub trait RateSource {
    fn rate(&self, code: &str) -> Option<u32>;
}

pub struct OldRateFile { pub rows: Vec<(String, u32)> }
pub struct NewRateTable { pub rows: std::collections::HashMap<String, u32> }

impl RateSource for OldRateFile {
    fn rate(&self, code: &str) -> Option<u32> {
        self.rows.iter().find(|(c, _)| c == code).map(|(_, r)| *r)
    }
}

impl RateSource for NewRateTable {
    fn rate(&self, code: &str) -> Option<u32> {
        self.rows.get(code).copied()
    }
}

pub fn rate_source(use_new: bool, rows: Vec<(String, u32)>) -> Box<dyn RateSource> {
    if use_new {
        Box::new(NewRateTable { rows: rows.into_iter().collect() })
    } else {
        Box::new(OldRateFile { rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obeys_rate_contract(src: &dyn RateSource) {
        assert_eq!(src.rate("eu"), Some(20));
        assert_eq!(src.rate("xx"), None);
    }

    #[test]
    fn both_sources_obey_contract() {
        let rows = vec![("eu".to_string(), 20), ("us".to_string(), 0)];
        obeys_rate_contract(rate_source(false, rows.clone()).as_ref());
        obeys_rate_contract(rate_source(true, rows).as_ref());
    }
}
```

This example has a real difference to find: with 2 rows that have the same code, the old source returns the first and the new map keeps the last. The contract test above does not see it. A differential run on recorded data does. See `differential-runs.md`.

TypeScript:

```typescript
export interface RateSource {
  rate(code: string): number | undefined;
}

export class OldRateFile implements RateSource {
  constructor(private readonly rows: Array<[string, number]>) {}
  rate(code: string): number | undefined {
    return this.rows.find(([c]) => c === code)?.[1];
  }
}

export class NewRateTable implements RateSource {
  private readonly rows: Map<string, number>;
  constructor(rows: Array<[string, number]>) {
    this.rows = new Map(rows);
  }
  rate(code: string): number | undefined {
    return this.rows.get(code);
  }
}

export function rateSource(useNew: boolean, rows: Array<[string, number]>): RateSource {
  return useNew ? new NewRateTable(rows) : new OldRateFile(rows);
}
```

## Strangler

**When:** you replace a whole subsystem or service that callers reach through an entry point: an HTTP route, a CLI command, a queue consumer, a public module function.

**Procedure:**

1. List the entry points of the old subsystem. Check: a search of routes, commands and consumers gives the full list, and each is in the impact map.
2. Put a router in front of the entry points that sends every call to the old subsystem. Check: all tests pass. The router changes no behavior.
3. Pick 1 entry point (the smallest, or the one with the best tests). Build its new handler with the `tdd` skill.
4. Compare the new handler with the old one on the same inputs (`differential-runs.md`). Check: the triage is done.
5. Route that entry point to the new handler behind a switch. Keep the old route as the rollback.
6. Repeat step 3 to 5 for each entry point.
7. When no entry point reaches the old subsystem, remove it and the router branches (`cutover-and-cleanup.md`). Check: the router has no branch to the old subsystem, and a search finds no reference to it.

**Why safe:** each entry point moves alone, with its own comparison and rollback. The old subsystem keeps serving every entry point not yet moved.

**Limits:** shared state is the hard part. If old and new handlers write the same data, both must write it in a format the other can read until the end (see "Stored data and wire formats"). A long strangler leaves 2 systems to keep for a long time.

**Debt:** the router and the old subsystem, until step 7.

## The switch

**When:** branch by abstraction or strangler needs to select old or new at run time.

**Procedure:**

1. Read the switch in 1 place only: 1 function or 1 factory. Check: a text search for the switch name finds 1 read site, plus tests and config.
2. Make the default the old path.
3. Test both positions: run the characterization tests with the switch off and with it on.
4. Give the switch an owner and a removal condition in the output artifact: "remove when 100% on for N days with no rollback".
5. Remove the switch as soon as the condition is met (`cutover-and-cleanup.md`).

**Why safe:** 1 read site means 1 place to flip and 1 place to delete. Both positions have tests.

**Limits:** a switch read in many places drifts: some sites flip and some do not. A switch that never goes is permanent complexity.

**Debt:** the switch itself, until step 5.

Use the switch tool the project has (config value, environment variable, feature-flag service). Do not add a new flag system for 1 swap.

## Stored data and wire formats

**When:** the new implementation writes or reads data that outlives the process (a file, a database row, a cache entry) or that another program reads (a protocol, an event, a public file format).

**Procedure (expand, migrate, contract):**

1. **Expand.** Change the reader so it accepts both the old and the new format. Do not write the new format yet. Check: tests read a stored sample of the old format and a sample of the new format, and both give the same value.
2. Ship the reader everywhere it runs. Check: every running reader is the expanded version. For a protocol, every peer is.
3. **Migrate.** Write the new format. Convert stored old data with a migration, or convert it on read. Check: a migration test runs on a copy of real data (with private fields scrubbed) and the read-back values match.
4. Keep a rollback: the old code must still read data written in the new format, or the migration must have a reverse. Check: a test reads new-format data with the old reader, or runs the reverse migration.
5. **Contract.** When no old-format data remains and no old reader runs, remove the old-format support from the reader. Check: a query or a scan shows no old-format data. A search shows no old reader.

**Why safe:** at each step, every reader can read every format that exists. A rollback at any step leaves readable data.

**Limits:** data you cannot see (backups, client caches, messages in a queue, files users keep) can still hold the old format. Keep the old-format reader until their retention time ends.

**Debt:** 2 formats in the reader, until step 5.

Add a version field to a format that has none before you change it. Without one, a reader cannot tell the formats apart.

## Public API

**When:** callers outside the codebase depend on the API that the swap changes: a published library, a public HTTP API, a CLI that scripts call, a plugin interface.

**Procedure:**

1. List what external callers can observe: names, signatures, types, error kinds and messages, output format, exit codes, defaults. Check: the list is in the output artifact.
2. If the swap keeps every item of the list, it is a patch or minor change. Done.
3. If it changes an item, add the new form next to the old one. Mark the old one deprecated in the way the ecosystem shows it (`#[deprecated]` in Rust, `@deprecated` in a TypeScript doc block, a warning on stderr for a CLI, a `Deprecation` header for HTTP). Check: a caller of the old form gets the deprecation notice.
4. Write the change and the replacement in the changelog or release notes.
5. Remove the old form only in a major version, after the deprecation period the project uses.

**Why safe:** external callers get a release with both forms and a notice before anything breaks.

**Limits:** you cannot run external callers' tests. Hyrum's observation applies: some caller depends on every observable behavior, documented or not.

**Debt:** the deprecated form, until the major version.

Wrap method form 1 and client-specific interfaces change what callers see. Inside 1 codebase, the compiler finds the callers. Across a published boundary, it does not: apply this section.
