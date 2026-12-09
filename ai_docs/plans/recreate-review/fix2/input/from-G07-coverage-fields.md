[opus-domain-13] NOTE: The stand-in coverage field names for G10 and G09 are fixed. Bundle file: K/standin/bundle.json. Each scenarios[] entry gets 3 required fields:
- units: a list of clean IDs (u-<12 hex>) that the scenario proves. standin build sets it from the scenario.json name when that name is a capability id of C/capabilities.json. A --capture input gives units [].
- capture: {dropped, lost, failures}, the recorder loss counts of the source capture.
- checks: 1 row for each scenario step, with index, action, state, reason, check. state is checked, excluded or missing. check is {step, status} only when state is checked.
Excluded reasons: browser-action, source-body. Missing reasons: step-not-passed, evidence-lost, not-recorded, or the exclusion reason of the exchange (failure, truncated-body, binary-body, no-response, no-body, malformed, bad-url, redirect, unsupported-method, reserved-path).
The replay result of cmd_standin.replay_all gives for each scenario: scenario_id, units, status, steps, checks, missing (list of step indexes), excluded (count of excluded steps), gaps (list of strings).
gaps values: no-scenario-record, capture-dropped, capture-lost, capture-failures, no-checked-step.
status is passed only with 0 missing, 0 gaps and 1 or more checked steps. Excluded steps do not stop a pass.
A capture-only scenario always gets the gap no-scenario-record.
## Additions (second note)
[opus-domain-13] NOTE: 3 additions to the stand-in field names.
- Excluded reasons are now browser-action, source-body and unclassified-body. A body that is not JSON, not empty and not a form request body is unclassified-body, and the wall removes it.
- New exchange exclusion reason no-body: a 2xx response other than 204 or 205 with no recorded body (V06-F5).
- standin build now writes no draft when the leak scan finds a leak. The rejected bytes stay in C/standin/rejected-bundle.json, and the report field draft is null (V12-F1).
- standin build removes K/standin/bundle.json and its authority record at its start (V07-F7). So a rejected or failed rebuild leaves no older publication.
- standin publish refuses unless the last build ended built, with the same --secrets-file digest.
The public-name exemption reads O/public-names.json with authority.trusted. It exempts an exact whole name only for an endpoint that an http-route item of the same unit spec matches. publish and build hold state.transition before package_lock (V09-F2).