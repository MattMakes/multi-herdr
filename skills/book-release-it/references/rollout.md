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

Ship each step as its own deployment that can be rolled back:

1. Expand: add the new column or table as nullable or optional.
2. Dual write: write both the old and the new form.
3. Backfill: copy existing rows in small batches.
4. Switch: all reads and writes use the new form alone.
5. Contract: remove the old structure, or enforce the strict constraint.

Before each step confirm:

- The old code runs against the new schema.
- The new code runs against the old schema.
- Large updates run in batches.
- The change was rehearsed at production data volume.
- No step holds a long table lock.

Reject any change that breaks the running code in one step, and offer the
5-step sequence instead.

Worked example: rename `customer_email` to `contact_email` on a 40 million
row table. Deployment 1 adds `contact_email`. Deployment 2 writes both
columns. Deployment 3 backfills old rows in batches. Deployment 4 reads and
writes only `contact_email`. Deployment 5 drops `customer_email`. Each
deployment can be reverted on its own.

## Infrastructure

- Build servers from versioned images and replace them. Do not patch a
  running server.
- Define all infrastructure in code kept under version control and review.
- Rollback takes under 5 min, the on-call engineer can do it alone, and it
  has been tested.
