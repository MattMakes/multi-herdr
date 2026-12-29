# ui-prop-tester runs a specification in the Node.js of the operator

`ui-prop-tester` needs a JavaScript engine to evaluate a specification. An
embedded engine brought 87 crates, more than any other dependency. The tool
now starts the `node` that is on `PATH`, version 18 or newer. The operator
approved this exception to
[ADR 0266](0266-no-third-party-program-runs-in-the-fleet-and-a-needed-tool-is-built-here.md)
on 2026-12-29. No npm package is installed or run.

## Consequences

- A machine without Node.js cannot run `ui-prop-tester`
- A specification runs in a `vm` context, which is no security boundary
- Some error texts have the wording of V8
