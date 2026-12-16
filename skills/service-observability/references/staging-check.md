# Staging check and acceptance

## Before you start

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
5. Redaction: search the collected logs, spans and series for a test secret
   and a test email you sent. Expect 0 hits.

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
no secret or personal data found:      pass / fail / not done   evidence:
boundaries not tested:                 (list every one)
```

Do not call the work done until each line has a value and the untested
boundaries are listed. Code that compiles is not a passed check.
