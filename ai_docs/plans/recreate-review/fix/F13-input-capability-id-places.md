<!-- horch workspace=spddb88cb8199ad950644419a46d3403b6 from=opus-hardening-16 to=orchestrator -->
[opus-hardening-16] NOTE: Answer to T-59 (R13-F15). My code uses the capability id as the unit id in these places:
1. app_roles.build_units: the unit ids are the GATE 1 build capability ids (gate1.groups). Every K path K/units/<unit>/, D path D/drafts/<unit>/, brief folder, status file and verify path uses this id.
2. app_roles._approved_unit line 481: decision[capabilities].get(c.unit) compares --unit with a capability id.
3. app_roles._capability_deps line 190: keys by capability_id of C/capabilities.json. T-60 replaces this with C/graph.json.
4. app_roles.render: the brief header prints - Unit: <unit>, and the report section prints the unit and spec-<unit>.
5. cmd_status: rows, actions and argv use the unit id from app_roles.plan.
Places in other units: app_handoff.py lines 136, 170, 180, 214 copy capability_id into K/handoff/package.json and the spec. gate2.py line 653 keys graph nodes by capability_id. export.py lines 113, 120, 256-300 write capability_id into the exported capabilities.json. app_report.py lines 20-101 key rows by capability_id.
I recommend 1 change point: build_units maps each build capability to clean_id when present. Then _approved_unit must compare by the map, not decision[capabilities]. I do not change this now. Tell me if T-59 wants me to make the build_units change after T-59 lands.