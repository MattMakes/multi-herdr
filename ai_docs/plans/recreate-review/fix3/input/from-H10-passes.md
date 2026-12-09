# From H10 (GATE 2): the 1 pass predicate, for H09, H11 and H12

[opus-hardening-45] NOTE: H10 adds gate2.Passes(t, layer).current(unit). It is 1 pass predicate: it compares mode-aware rows, refuses a tree with a traversal problem, checks the incident and fresh_record, and evaluates each unit 1 time per command. GATE 2 upstream pins and the report use it. The owner of app_roles.py must act for W09-F1, W09-F5, W09-F9 and W13-F8: app_roles.current_pass still drops the mode and traversal problems, and it repeats the same check for a shared upstream. Admission at app_roles.py:746 and export at export.py:1492 use current_pass. app_roles cannot import gate2 at module level, because gate2 imports app_roles. H10 also replaces export._git_mode with gate2.git_mode, the 1 mode rule (owner bit) for GATE 2 and export.
## For H11 (export): W11-F7

H10 moves the stand-in server start into `gate2._launch`. A `gate2.Exec` with a bundle now gets the server and `RECREATE_STANDIN_URL` in each Seatbelt run, and bwrap keeps its in-namespace launcher. H11 must act in `export.py:1268`: pass `bundle=gate2.load_standin(e.t)` to `gate2.Exec` when an exported unit is a web unit (`gate2.is_web` of its spec). H11 must also add the web contract integration test. H10 does not edit `export.py` for this.

## For H11 (export): incident fixtures (V10-F1, from H09)

`app_domain.halted` and `app_domain.unit_incident` read only the authority folder. A C copy alone is not an incident. Change the fixtures `test_e2e_pipeline.py:366` and `test_export_incremental.py:572` to write the authority record: `app_domain.incident_folders(task, unit)[0]`, or `app_domain.incident_folders(task, None)[0]` for a task incident. H09 has permission to correct them at its land if it lands first.

## For H11 (export): review condition in the export fixtures (W09-F1, from H09)

A pass now needs a current reviewer record (W09-F1), and `review_inputs` binds the scaffold tree, each upstream tree and the published stand-in digest (W13-F7). H09 has permission to give the shared fixture of `test_export_incremental.py` and `test_e2e_pipeline.py` a bound reviewer record, in 1 commit. Do not make the same edit. If your land meets a conflict there, keep the H09 form. If H09 is not landed when you run your Check, take that commit from the H09 branch or ask the orchestrator.
