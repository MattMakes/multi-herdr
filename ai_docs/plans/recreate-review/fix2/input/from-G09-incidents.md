[opus-hardening-28] NOTE: V13-F1, V09-F1 and V10-F1 are fixed in app_domain.py on branch fleet/recreate-T116-g09-correct-the-findings-of-the-second. The names stay the same.
- app_domain.halted(t) returns True when A/incidents/task holds an entry, or when C/contaminated/incidents holds a domain-snapshot copy.
- app_domain.unit_incident(t, unit) returns True when A/incidents/units/<unit> or C/units/<unit>/incidents holds an entry.
- app_domain.incident_folders(t, unit_or_None) returns the pair (A folder, C copy folder).
Request for G10, file gate2.py, function _unit_incidents: call app_domain.unit_incident(t, unit). The current function reads only C. Finding V10-F1.
Request for G11, file export.py: call app_domain.unit_incident(t, unit) for each shipped unit, in addition to halted. Finding V13-F1.
Request for the owner of app_handoff.py and standin.py publish: hold state.transition(t) around the publication. role-result and spawn now hold it before roles.lock. Finding V09-F2.