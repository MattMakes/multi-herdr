# Rollout and change safety

The agent writes rollout plans. It does not deploy anything.

## Deploy is not release

Putting new code on servers (deploy) and letting users reach it (release)
are separate steps. Zero downtime needs:

- Changes that both the old and the new version can run against at once.
- Graceful shutdown that drains in-flight requests.
- Readiness checks that gate traffic.
- No sticky local state: every instance can handle every session.

## Strategies

- Rolling: replace instances a few at a time. Set a cap on instances that
  may be unavailable and on extra instances during the roll.
- Blue-green: bring up a second environment, smoke test it, switch traffic,
  and keep the old one running for a quick switch back.
- Canary: send about 5 percent of traffic to the new version, then 25, 50
  and 100 percent.

## Canary gates

Advance a step only after the canary has served a minimum number of
requests with the same mix as the baseline, and has run for a minimum dwell
time. Set both from the service's own traffic. Hold when that evidence is
absent. Roll back when the canary breaks an absolute SLO, even if the
baseline is just as bad.

At each step, compare the canary with the stable version:

| Signal | Limit | Action |
|---|---|---|
| Error rate | Above baseline by over 1 percentage point | Roll back automatically |
| p99 latency | Over 2 x baseline | Pause and investigate |
| Conversion rate | Drops by more than 5 percent | Roll back |

Worked example: with 5 % of traffic on the canary, its error rate is 2.4 percent and
the baseline at 1.1 percent. The difference is 1.3 points, over the 1 point
limit, so roll back automatically. The p99 at 1.5 x baseline is under its
limit, but the error gate alone decides.

## Feature flags

Use 4 kinds, told apart by how long they live and why they exist:

| Kind | Lifetime | Purpose |
|---|---|---|
| Release | Days to weeks | Hide unfinished work until it ships |
| Experiment | Weeks | A/B tests |
| Ops | Months or permanent | Kill switches and load shedding |
| Permission | Long-lived | Features for some customers or plans |

Rules: every flag has a default value, tests cover the on and the off
state, flags are never nested, and release flags are deleted once the
rollout reaches 100 percent.

## Live schema changes (expand and contract)

Ship each step as its own deployment:

1. Expand: add the new column or table as nullable or optional.
2. Dual write: every writer writes both the old and the new form. Go on
   only when no instance of an older writer still runs.
3. Backfill: copy existing rows in small batches. Each batch copies and
   writes in 1 statement, only the rows where the 2 forms differ
   (null-safe), so it corrects a stale value and a concurrent write cannot
   slip between the read and the write. Do not skip a row because its new
   form is set: during the roll of step 2 a new writer set both forms, then
   an older writer changed only the old one. The old form wins, because
   every writer still writes it. From the start of step 6 the new form
   wins, and the backfill never runs again.
4. Verify: compare every row, and count the rows where the 2 forms differ
   (null-safe). A sample is not a proof. Go on only at 0. The filter and
   the winner in step 3 and this full compare are rules of horch, not of
   the book.
5. Switch reads: read the new form, and keep writing both forms through the
   whole rollback window, so a rollback reads current old values.
6. Stop writing the old form once the rollback window has passed.
7. Contract: remove the old structure, or enforce the strict constraint.

Write the plan as a table with 1 row for each step: step, supported versions,
go on when, abort when, recovery. For step 3 the recovery is to stop the job:
a batch is safe to run again until step 6 starts. Steps 1 to 6:
each deployment runs against the schema of the step before it and after
it, and recovers by a revert to the step before it. Step 7: only versions
that never read or write the old structure are supported, and recovery is
the named recovery method below, not a revert. Before each step confirm:

- Every running version, including workers, scheduled jobs and other
  services, is a supported version for the new schema.
- Large updates run in batches.
- The change was rehearsed at production data volume.
- No step holds a long table lock.

The contract step cannot be rolled back. Before it, confirm that no client
that reads or writes the old structure still runs, and name the recovery
method, for example a restore from a tested backup or a kept copy of the
old column.

Reject any change that breaks the running code in one step, and offer the
expand-and-contract sequence instead.

Worked example: rename `customer_email` to `contact_email` on a 40 million
row table. Deployment 1 adds `contact_email`. Deployment 2 writes both
columns from every writer. Deployment 3 backfills old rows in batches, and
a check finds 0 rows that differ. Deployment 4 reads `contact_email` and
still writes both. Deployment 5 stops writing `customer_email` after the
rollback window. Deployment 6 drops `customer_email` once no old client
runs, with a tested backup as the recovery method. Deployments 1 to 5 can
each be reverted to the one before.

## Infrastructure

- Build servers from versioned images and replace them. Do not patch a
  running server.
- Define all infrastructure in code kept under version control and review.
- Rollback takes under 5 min, the on-call engineer can do it alone, and it
  has been tested.
