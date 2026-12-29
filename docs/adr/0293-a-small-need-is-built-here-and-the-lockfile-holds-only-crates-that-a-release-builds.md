# A small need is built here, and the lockfile holds only crates that a release builds

Each crate in `Cargo.lock` is code that a scanner reports on, also when no
release compiles it. The alerts came too often, so the operator decided on
2026-12-29 that a small need is built in this repository. horch has its own
UTC time, random ids, archive reader, base64 decoder, WebSocket client, HTML
and XML reader and error types. A crate stays when it is maintained and an own
version would be larger or less safe, such as `serde`, `clap`, `rusqlite` and
`flate2`. A crate turns on only the features that the code uses.

`scripts/check-deps.sh` fails when `Cargo.lock` holds a package that no release
target of `.github/workflows/release.yml` builds.

## Consequences

- An own version covers only the surface that horch uses. The HTML reader is
  not a general parser, and the time module knows only UTC and the local zone
- A dependency with a weak or a target-gated feature can add a package that no
  release builds. The change then removes the feature or the dependency
- Dependabot proposes updates once a quarter, so an update is rare work. The CI
  job `deny` still reports a vulnerability at once
