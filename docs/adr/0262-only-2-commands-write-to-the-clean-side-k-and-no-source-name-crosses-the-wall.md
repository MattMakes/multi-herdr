# Only 2 commands write to the clean side K, and no source name crosses the wall

In application recreation, exactly 2 commands write to the clean side `K`
from the other sides. `recreate handoff` moves a sanitized unit spec from
`D` to `K`. `recreate standin publish` moves the sanitized stand-in bundle
from `D` to `K`. The bundle is made from recorded traffic of the outside
app. It can hold private names and source text, the same as a draft spec.
So it gets the same checks as a spec before a clean role can read it:
`standin publish` refuses when GATE 1 is not approved, when no finished
sanitizer claim holds the digest of the draft, or when the leakage scan
finds a leak. A refusal or a leak removes the bundle that was published
before.

The bundle does not go through `handoff`. `handoff` works on unit specs,
strips their provenance, writes 1 package item for each unit and feeds the
shared contract. The bundle has another schema, belongs to no unit and is
shared by every unit with an `http` test seam. A new bundle would then need
a new handoff of every spec.

A name is also a way across the wall. A capability id comes from a folder
name of the outside source, so a unit does not use it. The unit id is a
clean id: an HMAC of the capability id, keyed by 1 random secret for each
state base. No name of a source folder crosses the wall, and the same
capability gets the same id in a later task, so an export finds its
earlier files. The map from clean id to capability id stays in the
authority root `A`
([ADR 0206](0206-recreation-gates-trust-only-records-outside-the-judged-roles.md)).

## Consequences

- A new command that writes to `K` from `C` or `D` needs a new decision
  record.
- `scaffold` and `standin` are reserved unit ids. No capability can use
  them. A sanitizer checks the draft bundle as the unit `standin`.
- No file on `D` or `K` and no exported file holds the capability id. The
  GATE 1 decision, the report and the analyst brief on `C` still name it.
- A state base on another machine has another secret. Its export to the
  same internal repository does not match the earlier owners. The operator
  copies the secret file to keep the ids.
