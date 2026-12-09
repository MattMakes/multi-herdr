# From H11 (export) for H12: text for references/export-and-compare.md

[opus-hardening-46] NOTE: export-and-compare.md needs text changes; I do not own it (W11-F12 and new H11 refusals). Lines for its owner:
- A stale pass removes only that unit and its dependents; independent units still export.
- unverified also means: the committed tree holds a submodule or another entry that the check cannot copy; integration.excluded names it.
- The record rows must have a path outside .git and .recreate, the mode 100644 or 100755, and owners that are clean unit ids, @scaffold or @generated. Record paths pass the leakage scan. Other content stops the export with exit 2.
- Asset rows must have typed values: kind equal to the slot prefix, integer width and height, status needed, used_by of clean ids.
- A file of the committed tree that the export does not write, with the bytes of an outside file, stops the export with exit 5.
- A changed scaffold file stops the export with exit 2 while units of earlier exports stay.
- Under the task transition, before it publishes, the export checks GATE 1, the task incidents, the current passes and the GATE 2 records again. A change stops it.
- Under the index lock, the export checks that HEAD and .git are the ones it checked, and that each file it writes or removes is unchanged. A change stops it, and the export restores the files.
- The manifest note of a failed check names the command and exit code only. The output goes to stderr.