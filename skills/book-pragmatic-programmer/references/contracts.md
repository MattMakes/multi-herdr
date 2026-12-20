# Contracts, assertions and errors

## Contract of a routine

Name 3 things:

- Preconditions: what the caller must ensure before the call.
- Postconditions: what the routine promises when it returns.
- Invariants: what stays true from one call to the next.

Check preconditions at the top, before any side effect. Make each failure message name the field, the rule and its bounds. Include a value only when it is safe to log, and redact credentials and personal data. Never repair bad input silently.

## Assert or handle?

| Source of the condition | Response |
| --- | --- |
| Ordinary use, or something external such as a remote service, a disk or the network | Error handling: recover (for example retry) or report a clear message. |
| Only a programming mistake, or an internal invariant that no longer holds | An assertion that halts the program immediately. |

Both are better than the alternatives: hiding the failure, or inventing a default value to carry on.

### Example

One routine polls a distant sensor for the current temperature, and that call can exceed its time limit. Elsewhere, the size of an internal queue drops below zero.

- Sensor time limit: something external causes it. Handle it with a retry, or fail with a clear message.
- Queue size below zero: only a programming mistake can cause it. Assert, and halt.

## Removing assertions in production

- Keep every assertion that protects data integrity, or a check that gives the same protection.
- Measure the cost of any other check before you remove it.
- Replace a check with a cheaper, approximate one only when it is an optional diagnostic check.
