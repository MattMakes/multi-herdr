# Application recreation crosses the wall to K with exactly 2 commands

In application recreation, exactly 2 commands write to the clean side `K`
from the other sides:

- `recreate handoff` moves a sanitized unit spec from `D/drafts/<unit>/` to
  `K/handoff/<unit>/`.
- `recreate standin publish` moves the sanitized stand-in bundle from
  `D/standin/bundle.json` to `K/standin/bundle.json`.

`recreate standin build` writes the draft bundle to `D` only, and only when
the leakage scan finds no leak. A rejected bundle stays in `C`. A sanitizer
checks the draft as the reserved unit `standin`. `standin publish` refuses
when GATE 1 is not approved, when the last build did not end `built` with the
same declared secrets, when no done sanitizer claim on `standin` holds the
`draft_sha256` of the draft, or when the leakage scan finds a leak. A refusal
or a leak removes the earlier `K/standin/bundle.json` and its record in `A`.

The reason: the bundle is made from recorded traffic of the outside app. It
can hold private names and source text, the same as a draft spec. So it gets
the same 3 checks as a spec before a clean role can read it.

## Rejected option

Send the bundle through `handoff`. `handoff` works on unit specs of the schema
`app-unit-spec`. It strips `provenance`, writes 1 package item for each unit
and feeds the shared contract. The bundle has the schema `standin-bundle`,
belongs to no unit and is shared by every unit with an `http` test seam. A
new bundle would then need a new handoff of every spec.

## Consequences

- A new command that writes to `K` from `C` or `D` needs a new decision
  record.
- `scaffold` and `standin` are reserved unit ids. No capability can use them.
- ADR 0185 is about `skill-intake` and does not change.
