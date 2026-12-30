# Milestones of a PRD

Read this when the PRD exists before your session: the operator's, or your own
from an earlier session. 1 brief covers 1 milestone, unless the operator chose
more.

1. Search the briefs in `ai_docs/plans/*/brief.md` for the path of the PRD from
   the project root, for example `docs/export-prd.md`. This text is also a part
   of the absolute path and of the `(copy of ...)` note, so the search finds each
   form. For a PRD outside the project, search for its absolute path.
2. Each brief that you find names its milestone. Its decisions stay settled:
   copy the ones that apply to the new brief. Read the `decisions.md` in the
   folder of each brief too.
3. Take the milestone the operator names, else the first one that no spec, spec
   task or other ledger task covers. With no milestone table, the MVP is
   milestone 1.
4. Say in your first message which milestone you took.
5. The first brief of a PRD uses the plain `<slug>`. A later one, for milestone
   `<n>`, uses `<slug>-m<n>` as the `<slug>` of its folder, spec and tasks, and
   links the same PRD.
