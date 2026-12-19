# Database failover runbook

Use the layout in `runbook-authoring.md`. This file gives the procedure,
the stop condition and the rollback text. All commands use placeholders.
Replace them with the team's approved failover tooling.

## Header

Set severity to the tier the user names (for example SEV2 for a major-tier
failover). Owner: the database team.

## Prerequisites

- [ ] Database administrator access to `<OLD_PRIMARY>` and `<REPLICA>`
- [ ] Rights to run the fencing tool that the team has approved
- [ ] Access to change `<SERVICE_DNS_NAME>` in `<DNS_ZONE>`
- [ ] Incident room open, commander present to approve changes

## Procedure

### Step 1: Record the current state
Write down the current primary, the replica lag, the current target of
`<SERVICE_DNS_NAME>`, and for every application that writes to the database
its replica count and its write mode (read-write or read-only). You need
these in step 8 and in a rollback. Also record the data-loss limit the team
accepts for this failover, or "none".

### Step 2: Check replica health
Check that `<REPLICA>` is running and accepts reads. If it is unhealthy, stop
and escalate. Lag measured now cannot prove the replica will have the final
writes. Step 4 proves that.

### Step 3: Stop application writes
**PRODUCTION CHANGE: needs approval from the incident commander.**
Scale the writing applications to zero, or switch them to read-only mode:

    <scale command> --namespace <NAMESPACE> <DEPLOYMENT> --replicas 0

Then set `<OLD_PRIMARY>` to reject new commits with the team's approved
read-only setting, and end or wait out each open write transaction.

Expected result: `<OLD_PRIMARY>` shows no open write transaction and
rejects a test write.

### Step 4: Confirm the replica holds the final writes
Read the last durable write position on `<OLD_PRIMARY>`, after step 3
shows that it rejects commits. Wait until `<REPLICA>` reports that it has received and replayed up
to that same position.

Expected result: both positions are equal.

**Stop condition:** if `<OLD_PRIMARY>` cannot report its final position, or
the replica does not reach it, promotion can lose acknowledged writes. Promote
only if you can prove the gap is within the accepted data-loss limit recorded
in step 1. Otherwise do not promote. Escalate to the database owner.

### Step 5: Fence the old primary
**PRODUCTION CHANGE: needs approval from the incident commander.**
Run the fencing tool your team has approved, so that `<OLD_PRIMARY>` cannot take
writes again, even if it comes back after a restart.

Expected result: the tool confirms the fence.

**Stop condition:** if you cannot confirm the fence, do not promote. Stop and
escalate to the database owner. Two primaries that both accept writes can
lose data.

### Step 6: Promote the replica
**PRODUCTION CHANGE: needs approval from the incident commander.**

    <promote command> <REPLICA>

Expected result: within `<PROMOTION_WAIT>` (example policy: 30 seconds) the
replica reports that it is no longer in recovery mode and accepts writes.

### Step 7: Move the service DNS name to the promoted node
**PRODUCTION CHANGE: needs approval from the incident commander.**
Change `<SERVICE_DNS_NAME>` in `<DNS_ZONE>` to `<REPLICA>`. Note the time to
live so you know when clients see the change.

### Step 8: Restore application writes
**PRODUCTION CHANGE: needs approval from the incident commander.**
First wait out the time to live from step 7. From the network of the
writing applications, confirm that `<SERVICE_DNS_NAME>` resolves to
`<REPLICA>` and that a test write through it succeeds and appears on
`<REPLICA>`. Then return each writing application to the write mode and
the count recorded in step 1:

    <scale command> --namespace <NAMESPACE> <DEPLOYMENT> --replicas <RECORDED_COUNT>

### Step 9: Verify
- Applications connect to the new primary and writes succeed.
- Error rate and latency return to normal.
- `<OLD_PRIMARY>` still rejects writes.

## Rollback

Before step 6 (no promotion yet):

- If `<OLD_PRIMARY>` is not fenced, remove its step 3 read-only setting,
  then return each writing application to the write mode and count
  recorded in step 1, on `<OLD_PRIMARY>`.
- If the fence in step 5 ran, writes stay stopped. Removing the fence needs a
  plan approved by a database administrator.

From step 6 on (the replica is promoted):

- A promotion cannot be undone by restoring a backup. Restoring would lose
  the writes taken since promotion.
- Applications stay on the new primary. Return them to the recorded write
  mode and counts only after the step 8 routing check passes.
  Until then, keep them stopped or read-only.
- Bringing the old primary back as a replica, or failing back, needs a plan
  approved by a database administrator.

## Escalation

- Database owner on call: escalate after `<ESCALATION_WAIT>` (example
  policy: 15 minutes) without progress, or at once at the step 4 or step 5
  stop condition.
