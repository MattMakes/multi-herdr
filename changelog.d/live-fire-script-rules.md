- A live workflow fire (`scripts/live/workflow.sh`) now ends after 600 minutes
  by default and shows its limit. It answers the opening questions of the
  orchestrator, costs about 1% of a CPU core instead of 15 to 20% while it
  waits, and no longer waits on a blocked worker or an `npm` helper. Rule 5
  fails on a gate released with no answer of the operator. Rule 2 accepts 1
  waived Important or Minor finding with a reason. `--score` names the old
  verdict and each rule whose result changed.
