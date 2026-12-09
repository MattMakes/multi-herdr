[opus-hardening-29] NOTE: 3 cross-unit items from T-117.
1. Field fixed for G11: each files row of C/units/<unit>/verify.json gets the required field mode, value "100644" or "100755". GATE 2 sets it from the K file it read into the snapshot.
2. Side effect for the app_roles owner: app_roles.upstream_passed compares record["files"] with clean_rows(t, unit), which has only path and sha256. After my change that comparison is always false. Change: compare only path and sha256 of each row, or add mode to clean_rows. Finding: V10-F6.
3. Results protocol (R10-F3). Text lines for the reviewer and writer role files (G12):
- GATE 2 runs each test command with the variable RECREATE_RESULTS. It names a new, empty file.
- The test command appends 1 JSON line for each behavior_id and each scenario_id of the handed-off spec: {"id": "<id>", "result": "pass"} or {"id": "<id>", "result": "fail"}.
- For the scaffold unit, the test command appends 1 line with the id scaffold.
- GATE 2 does not pass the unit for 0 lines, a line that is not JSON, an unknown id, 2 different results for 1 id, a missing id, or a file over 1 MiB.
- When RECREATE_RESULTS is not set, the test command writes no result file.
4. test_e2e_pipeline.py (not my file) runs a real verify. Its test commands must write these result lines, or its all-stage test fails outside the pane sandbox. Please tell its owner.