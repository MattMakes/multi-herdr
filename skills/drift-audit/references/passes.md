# The audit passes

Each pass reads the repository and produces candidate findings. Nothing in
a pass edits a file.

## 1. History periods

- Pull the commit log with dates (read-only `git log` queries only).
- Look for clusters: stretches with many commits close together, separated
  by quieter stretches. Keep the count low, usually 2 to 5 periods.
- Give each period a short label ("first build", "restructure", "recent
  additions") and note its dominant style: framework idioms, error
  handling, naming, file layout.
- A file that resembles a period's style is only a lead. Before you name a
  "probable origin", find the commits that wrote the lines in question
  (read-only `git log -L` or `git blame`) and confirm they fall in that
  period. Otherwise write "unknown".
- No history (a plain folder, a shallow export): skip clustering. Use file
  modification dates only when they vary in a believable way. Say in the
  report that origin claims are weaker.

## 2. Pattern drift

- Group files by role: handlers, components, jobs, repositories, tests.
- Inside each group, compare how each period wrote that role.
- A member that still uses the older style after most of the group moved
  to a newer one is a finding. Usually cosmetic, but raise it when the old
  style skips a check the new style performs.

## 3. Lookalike names and duplicate responsibilities

Lookalike names (`status`, `state`, `orderStatus`, `order_state`;
`retries`, `maxRetry`, `retry_limit`):

- Follow each name to where its value comes from.
- Same source: treat as one concept, note the naming drift as cosmetic.
- Different sources: a lead, not yet a finding. Search for code that reads
  one name where it needs the other's value. Report a finding only when you
  can name that read and the wrong result it gives.

Duplicate responsibilities (two email checks, two retry loops, two date
formatters):

| Same purpose and same kind of caller? | Result |
|---|---|
| Yes, and outputs differ for one input | Duplicate-responsibility finding |
| No, the difference is by design | Report "compared, intentionally separate", no finding |
| Cannot tell | Label "possible duplication, intent unclear" and list it as an open question in the report |

Always include each job that two or more pieces of code implement in the
report, whatever the verdict.

## 4. Fallback order and repeated transforms

Check fallback order on every field tied to money, state or identity that
a default expression fills (`a ?? b`, `a || b`, `get(key, default)`,
`COALESCE`).

1. Find every expression that fills the field.
2. For each, decide which operand is the authoritative value and which is
   the backup.
3. Compare all places. Two places with the operands swapped is a
   logic-mismatch finding.
4. Check whether a falsy default (empty string, 0, null, empty list) can
   win over a real value, for example `||` that drops a legitimate 0.
5. Report these even though no error is raised. They fail silently.

Repeated transforms:

- Trace a value through the layers it passes: input, service, storage,
  output.
- If two layers both encode, escape, convert currency, convert time zone or
  scale it, report a double-transform finding.
- Do not assume the newest layer is correct. Say which layer should own the
  transform and why.

## 5. Ordering pass (always run)

Apply these steps to each handler of events or webhooks, and to each background job:

1. List the state it reads that it did not itself create (rows, cache
   keys, files, flags).
2. For each item, name the producer.
3. Trace what the reader sees in each of these cases:
   - absent: the item does not exist yet;
   - stale: an older version of the item is visible;
   - duplicate: the same event arrives twice;
   - reversed: the reader's event comes before the producer's.
4. For each case, name the code that makes the result correct. An upsert,
   a transaction or a broker order is not enough by itself. Confirm that
   an early write cannot leave incomplete state that later code trusts,
   that the producer's later write cannot overwrite newer data, that the
   transaction makes the producer's write visible to this read, and that
   the broker orders these two events (same queue, partition or key), not
   only events in general.
5. A case with no such code: report a finding ("depends on an event
   sequence that no mechanism secures"), name both handlers, and describe
   the wrong result for that case.
6. Every case covered: list the handler as "checked, no issue" and name
   the mechanism for each case.

Every handler appears in the output, either as a finding or as checked.

## 6. Unit pass (always run)

Covers prices, order totals, weights, durations, timestamps and
percentages.

1. At the point of creation, record the unit or form: whole cents or
   decimal currency, seconds or milliseconds, UTC or local time, a 0 to 1
   fraction or 0 to 100.
2. Follow the value through every read, including copies under other
   names and values computed from it.
3. Report each read that assumes another unit or form. Name the creation
   site, its unit at that point, and the conflicting read.

## 7. Docs against code

- Sources: docs folders, readme sections, docstrings and inline comments.
- Turn each statement about behavior into a claim you can test.
- Check it against current code. Report each claim that fails.
- Restate the claim in your own words, and say what the doc should now
  describe.

## 8. Dead code and dead config

Config and environment keys:

- Search for every reader of each key.
- No reader, or readers only on dead paths: report it.

Source files:

- Search for references by module name and by path (imports, requires,
  dynamic references, registration lists).
- Call a file orphaned only when nothing refers to it.
- Label every entry "candidate, confirm before deletion", because a text
  search misses code loaded at runtime, made by the build, or run by migrations.
- Do not list a file that something imports.
