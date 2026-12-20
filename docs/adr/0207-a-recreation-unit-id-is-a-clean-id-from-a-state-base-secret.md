# A recreation unit id is a clean id made from a secret of the state base

A capability id comes from a folder name of the outside source. So a unit does
not use it. The unit id is the clean id of the capability: `u-` and 12 hex
digits of an HMAC of the capability id. The key is 1 random secret for each
state base, at `<base>/authority/clean-id-secret`. The map from clean id to
capability id stays in `A`.

The reason: no name of a source folder crosses the wall, and the same
capability gets the same id in a later task, so an export finds its earlier
files.

## Consequences

- No file on `D` or `K` and no exported file holds the capability id.
- The GATE 1 decision, the report and the analyst brief on `C` still name the
  capability id.
- A state base on another machine has another secret. Its export to the same
  internal repository does not match the earlier owners. The operator copies
  the secret file to keep the ids.
- `scaffold` and `standin` stay reserved unit ids.
