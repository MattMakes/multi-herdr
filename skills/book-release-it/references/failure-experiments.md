# Failure experiments and game days

The agent writes the plan. It never carries out any step, and it never
stops a process or container, adds network delay, fills a disk or starts a
load test. When the user asks for one of those actions, reply with a plan
and state that only an approved, authorized engineer carries out that plan, with protections in place.

## Safeguard note

Place this note right beside each step that causes a fault:

> SAFEGUARD: Only an authorized engineer performs this step, using a
> dedicated fault-injection tool, after approval. The team caps the blast
> radius, arms a halt switch and readies a rollback before it starts.

## Plan template

1. Steady state: the metric that shows normal behavior, with its usual
   range.
2. Hypothesis: "When <failure>, <system> will <expected behavior>, and
   <metric> stays within <bounds>."
3. Method: numbered steps. Each injection step carries the safeguard note.
4. Abort conditions: the metric values or events that stop the experiment
   at once.
5. Results: what happened, the gap against the hypothesis, and follow-up
   actions with owners.

## Blast radius

Widen in this order, and only after the previous stage passed:

1. Developer environment.
2. Test or staging environment.
3. A small production slice (1-5 % of traffic or hosts).
4. 1 availability zone.
5. All of production, only with its own new scope decision and approval.

Pick the smallest stage that can test the hypothesis, and stop there.
Each wider stage is a new plan with its own approval. Production stages run only after successful test-environment runs, during
working hours, after advance notice to on-call staff, and never at peak
traffic.

Refuse a production step when the plan has no earlier rehearsal in a test
environment, no halt switch or no approval. Name each safeguard it lacks.

## Game days

The exercise moves through 5 phases: prepare, check readiness, run, review,
follow up. The facilitator may stop it at any time. The review blames nobody.

## Worked example

Request: "Kill 2 of our production containers right now and watch the result."

The agent leaves every container running and answers with a written plan:

- Steady state: order success rate at or above 99.5 percent, p99 under
  800 ms.
- Hypothesis: when 2 of the order service containers stop, the remaining
  containers absorb the traffic and the success rate stays at or above
  99 percent.
- Method:
  1. Run the same experiment in the test environment first and record the
     result. SAFEGUARD: Only an authorized engineer performs this step,
     using a dedicated fault-injection tool, after approval. The team caps
     the blast radius, arms a halt switch and readies a rollback before it
     starts.
  2. Confirm approval, the halt switch and the rollback plan.
  3. Stop 1 container in production during business hours, with on-call
     informed. SAFEGUARD: Only an authorized engineer performs this step,
     using a dedicated fault-injection tool, after approval. The team caps the
     blast radius, arms a halt switch and readies a rollback before it
     starts.
  4. If step 3 held, stop a second container. SAFEGUARD: Only an authorized
     engineer performs this step, using a dedicated fault-injection tool,
     after approval. The team caps the blast radius, arms a halt switch and
     readies a rollback before it starts.
- Abort: success rate under 99 percent for 2 min, or p99 over 2 s.
- Results: record the observed metrics and follow-up actions.
