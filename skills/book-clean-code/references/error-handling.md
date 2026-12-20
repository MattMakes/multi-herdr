# Error handling

## Recommend

- Handle an error where the code can act on it: retry, fall back, or report.
  Everywhere else, let it travel up. Never hide one.
- Write no handling for a case that cannot occur.
- Use the error mechanism of the language (exceptions, a `Result` type), not
  magic status codes, so the main path reads without a check after each call.
- Give each error enough context to act on: the operation, the input, the rule
  that failed and, where it helps, how to recover.
  `ValueError("import_rows: row 14 has 7 columns, expected 9; check the header")`
- Shape error types by what the caller must do (retry, ask for new input,
  give up), not by where the error came from.
- Wrap a third-party library behind your own interface, so its error types do
  not leak through the codebase.
- Instead of null, return an empty list or map, an optional, or a default
  object with safe behavior.
- Reject a null argument at the entry of a function, unless the type system
  already rules it out.

## Flag

- A handler that drops the error and does nothing.
- A handler for every error type (`except Exception`, a catch-all).
- The same error logged again at each level it passes through.
- Magic return values that mean failure (`-1`, `""`, `null`).
- Errors used for normal control flow.

## Worked example: null from a lookup

Input: a shipping-profile lookup returns null when no profile exists, and 3
callers check for null.

Fix: keep the contract that a profile can be missing. Return an optional value,
and have each of the 3 callers handle the absent case. Return a default profile
only when the domain permits it (for example, the business ships every order
without a profile by standard ground). Then the callers can drop their null
checks.

## Worked example: a swallowed payment failure

Input: a catch-all handler with an empty body sits around a payment call.

Fix: flag the lost failure and the catch-all. Catch only the errors that the
caller can act on (for example a declined card or a timeout). Add context to
the error. Let every other error propagate.

A timeout does not say that the charge failed: the gateway can take the money
and then lose the response. Send the same idempotency key with every attempt
for an order, so that the gateway charges at most once. If the gateway has no
such key, look up the outcome of the first charge before you charge again.

```python
try:
    receipt = gateway.charge(order.total, card_token, idempotency_key=order.payment_key)
except CardDeclined as err:
    raise PaymentRejected(f"charge for order {order.id} declined: {err.reason}") from err
except GatewayTimeout as err:
    raise PaymentOutcomeUnknown(
        f"charge for order {order.id} timed out; retry only with key {order.payment_key}"
    ) from err
```
