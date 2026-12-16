# Staging check and acceptance

## Before you start

- The user or their tooling runs each step below. You describe the steps
  and collect the evidence the user authorizes.
- Use only a staging environment the user has authorized for this test.
- If none exists, do not test in production. Mark every item below as
  "not done" and list the gap in the report.
- Agree a test destination for alerts with the user (a test channel or a
  test receiver), so real responders are not paged.

## Steps

1. Errors: trigger a known error in staging. Search the logs for the
   request id the response returned. Confirm the error event, its level and
   its fields.
2. Metrics: send a small burst of test traffic. Look at each new series.
   Confirm the label values are from the expected small set and that no
   personal or open-ended value appears.
3. Traces: follow 1 request from the edge through each service it calls,
   including any queue hop. Confirm there are no orphan spans and no gap
   where the context was lost.
4. Alerts: lower a threshold temporarily or inject the symptom, so each new
   alert fires once to the test destination. Confirm the runbook link
   works. Then restore every threshold you changed.
5. Redaction: send a test secret and a test email in each recorded field
   that could carry them, in the same events as a benign marker value. For
   each sink (logs, spans, metric series), first find the marker: no
   marker means the telemetry did not arrive and the check is not done.
   Then search the sink for the test values and expect 0 hits.

## Acceptance checklist

Copy this into the report and fill each line with what you saw.

```text
on-call questions written:             yes / no   (list them)
every signal maps to a question:       yes / no
error found by request id:             pass / fail / not done   evidence:
request id echoed in response header:  pass / fail / not done   evidence:
new metric series and labels bounded:  pass / fail / not done   evidence:
1 request traced end to end:           pass / fail / not done   evidence:
each new alert fired once to test:     pass / fail / not done   evidence:
thresholds restored:                   yes / no / n.a.
marker found, no canary in logs:       pass / fail / not done   evidence:
marker found, no canary in spans:      pass / fail / not done   evidence:
marker found, no canary in series:     pass / fail / not done   evidence:
boundaries not tested:                 (list every one)
```

Call the work done only when every in-scope line is `pass` (or `yes`) with
evidence. A `fail` or `not done` line keeps the work incomplete: report it
as incomplete and name each such line. Code that compiles is not a passed
check.
