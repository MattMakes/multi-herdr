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
`<SERVICE_DNS_NAME>`, and the replica count of every application that writes
to the database. You need these counts in step 7 and in a rollback.

### Step 2: Check replica health and replication lag
Check that `<REPLICA>` is running, accepts reads and has replication lag at or
near zero. If the replica is behind or unhealthy, stop and escalate.

### Step 3: Stop application writes
**PRODUCTION CHANGE: needs approval from the incident commander.**
Scale the writing applications to zero, or switch them to read-only mode:

    <scale command> --namespace <NAMESPACE> <DEPLOYMENT> --replicas 0

Expected result: no new write connections on `<OLD_PRIMARY>`.

### Step 4: Fence the old primary
**PRODUCTION CHANGE: needs approval from the incident commander.**
Run the fencing tool your team has approved, so that `<OLD_PRIMARY>` cannot take
writes again, even if it comes back after a restart.

Expected result: the tool confirms the fence.

**Stop condition:** if you cannot confirm the fence, do not promote. Stop and
escalate to the database owner. Two primaries that both accept writes can
lose data.

### Step 5: Promote the replica
**PRODUCTION CHANGE: needs approval from the incident commander.**

    <promote command> <REPLICA>

Expected result: within about 30 seconds the replica reports that it is no
longer in recovery mode and accepts writes.

### Step 6: Move the service DNS name to the promoted node
**PRODUCTION CHANGE: needs approval from the incident commander.**
Change `<SERVICE_DNS_NAME>` in `<DNS_ZONE>` to `<REPLICA>`. Note the time to
live so you know when clients see the change.

### Step 7: Restore application capacity
**PRODUCTION CHANGE: needs approval from the incident commander.**
Scale each writing application back to the count recorded in step 1:

    <scale command> --namespace <NAMESPACE> <DEPLOYMENT> --replicas <RECORDED_COUNT>

### Step 8: Verify
- Applications connect to the new primary and writes succeed.
- Error rate and latency return to normal.
- `<OLD_PRIMARY>` still rejects writes.

## Rollback

- A promotion cannot be undone by restoring a backup. Restoring would lose
  the writes taken since promotion.
- Bringing the old primary back as a replica, or failing back, needs a plan
  approved by a database administrator.
- Until then, applications stay on the new primary. If step 3 or step 7 went
  wrong, scale the applications to the counts recorded in step 1.

## Escalation

- Database owner on call: escalate after 15 minutes without progress, or at
  once at the step 4 stop condition.
