# Alerting

## Symptoms page, causes go to dashboards

Page a person on what users experience:

- error rate above the objective,
- tail latency (p99 or p95) above the objective,
- age of the oldest message in a queue above an agreed limit,
- failed jobs per minute above a limit.

Show causes on dashboards or route them as tickets: CPU, memory, disk use,
garbage collection time, pod restarts. A high cause value often does no
harm, and paging on it trains people to ignore pages.

A cause-based alert is acceptable only when it predicts a failure that is
close and that someone can prevent, for example a disk that will be full
within 4 hours at the current rate.

## Checklist for each new alert

- [ ] It names the action a responder takes.
- [ ] It links to a short runbook.
- [ ] Its threshold and its window are derived from the objective or from
      historical behavior, not from a guess.
- [ ] Its severity is `page` or `ticket`, nothing else.
- [ ] It answers one of the on-call questions.

Severities:

- `page`: users are hurt now and it is urgent.
- `ticket`: slow degradation that someone fixes in working hours.

If the only honest response to an alert is to ignore it, recommend removing
it. If a proposed alert has no clear action, recommend not adding it.

## Example values

These numbers are illustrations. Replace them with the user's objective or
history.

- page: 5xx share above 2 % for 10 minutes on the checkout route,
- page: p99 latency above 1.5 s for 15 minutes with at least 200 requests,
- page: oldest job in the queue older than 5 minutes for 10 minutes,
- ticket: p95 latency above 600 ms for 1 hour.
