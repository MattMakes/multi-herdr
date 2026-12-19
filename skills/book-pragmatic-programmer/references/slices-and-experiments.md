# Starting under uncertainty

## Choose the approach

Ask what the open question is.

| Open question | Approach |
| --- | --- |
| Do the parts fit together? Must stakeholders see real output? | Thin slice through every layer: production-quality, tested code, kept and grown later. |
| Does 1 part work at all? | Throwaway experiment: label it as disposable, and never ship it. |

## Delivery steps of a slice or a minimal skeleton

1. Build.
2. Automated tests.
3. Lint.
4. Release to a test or staging environment (not production).
5. Logging.
6. 1 health alert.

Production is out of scope for the slice. Going live requires a clear go-ahead from the project owner or the operator. The agent never ships to production on its own initiative. When the requester tells the agent to go live as part of the slice, get that go-ahead first.

### Example

Request: the smallest working slice, through all layers, for a new booking feature. Answer with steps 1 to 6 above, which stop at the test or staging environment. Add that going live needs the owner's approval.

## When a slice misses its goal

Run a short loop: build, demonstrate, learn, adjust, and go again. Stop when the evidence answers the open question or the agreed budget runs out.

| What was wrong | Adjustment |
| --- | --- |
| The feature | Revisit the requirement with the stakeholder. |
| The interaction | Change the interface or the workflow the user sees. |
| The structure | Rework the internal design of the slice. |
| The technology | Swap the library, framework or platform, after a quick experiment. |
| The integration | Fix the contract between the slice and the system it connects to. |
