# Runbook authoring, review and testing

## Runbook layout

Keep these sections in this order.

```markdown
# Runbook: <task name>

| Field | Value |
|---|---|
| Owner | <team or person> |
| Review date | <YYYY-MM-DD> |
| Doc version | <x.y> |
| Tier when the service is unavailable | SEV<N> |

## Overview
When to use this runbook, and why it exists.

## Prerequisites
- [ ] Access: <roles, accounts>
- [ ] Tools: <command line tools and versions>
- [ ] Network: <VPN, bastion, allowed source>
- [ ] Communication: <incident room or team channel is open>

## Procedure
### Step 1: <name>
Reason: <purpose of the step, and why it runs at this point>
    <command with placeholders>
Expected result: <what the operator should see>

## Verification
- <check that proves the task worked>

## Rollback
1. <preconditions that must hold, then the step that returns to the recorded state>
2. <for a change that cannot be reversed: the forward recovery and who to escalate to>

## Troubleshooting
| Symptom | Likely cause | Fix |
|---|---|---|

## Escalation
| Contact | How | Escalate after |
|---|---|---|
| <team> | <method> | <minutes> |

## Related runbooks
- <link>

## Change log
| Date | Version | Author | Change |
|---|---|---|---|
```

In the real document each command sits in its own fenced block under the
step.

## Steps that change production

Any step that modifies live state is a production change. Examples: a scale
of a service to 0 replicas, a replica promotion, a DNS record edit, a
snapshot restore of a database, a data deletion, an access rule change.

For each such step:

1. Put a marker at the top of the step:
   `**PRODUCTION CHANGE: needs approval from <authorized owner> before it runs.**`
2. Use placeholders, never ready-to-paste live values:
   `<NAMESPACE>`, `<DEPLOYMENT>`, `<DB_HOST>`, `<DNS_ZONE>`, `<REPLICA_COUNT>`.
3. Add a step just before it that records the original state (current
   replica counts, current DNS target, current primary) in the incident log,
   so that the change can be reversed.
4. In the rollback section, give each reversible change its reversal and
   the preconditions to verify before it runs. For a change that cannot be
   reversed (a promotion, a deletion), give a forward recovery and the
   escalation contact instead.

## Review checklist

Content:

- [ ] Every section of the layout is present and in order
- [ ] Each step has a reason, a command and an expected result
- [ ] Production changes are marked and use placeholders
- [ ] Original state is recorded before each production change
- [ ] Each reversal names its preconditions; each irreversible change has a
      forward recovery and an escalation contact
- [ ] Verification is complete
- [ ] No secrets, tokens or live host names in the text

Usability:

- [ ] Someone new to the team completes it with no outside help
- [ ] Commands work when copied, after placeholders are filled
- [ ] Steps are short, one action each
- [ ] Escalation contacts and time limits are current

Maintenance:

- [ ] Owner and last review date are set
- [ ] The change log lists the latest edit
- [ ] Each link to another runbook opens
- [ ] Review date is within the team's review interval (example policy: 6 months)

## Test plan

The cadences and counts below are **example policy**. Label them so, or use
the team's own.

| Test | When | Who |
|---|---|---|
| Dry run in staging | Each substantial edit | Author |
| Peer run, following only the text | Each edit | Another engineer |
| 5 runbooks picked at random, run in staging | Once per quarter | Owner on rotation |
| Accuracy check | After each real incident in which the runbook was used | Incident technical lead |
| Static lint of shell scripts in the runbook (for example with a shell linter) | Each pull request, in continuous integration | CI |

## More material

- Database failover: `runbook-failover.md`.
- Health check, log collection, certificate check and disk inventory:
  `runbook-examples.md`.
