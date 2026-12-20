# Logging

## Event shape

Write each log record as one JSON object on one line. The object has:

- `event`: a fixed snake_case name that does not change between releases,
  for example `avatar_upload_rejected`. Dashboards and searches key on it.
- `level`: one of `error`, `warn`, `info`, `debug`.
- `ts`: a UTC timestamp in ISO 8601.
- `request_id`: the correlation id of the current request, in request
  scope. Startup and scheduled work have no request: use a `job_id` where
  the work has one.
- one field per value: `size_bytes`, `content_type`, `reason`, and so on.

Reject a log call that builds a sentence out of values, such as
`"user 42 failed upload of 3MB file"`. A query cannot filter on a value
buried in prose. Rewrite it as an event name plus fields.

Illustration (Python standard library, the same shape applies in any
language):

```python
import json, logging, sys, time

ALLOWED = {"avatar_upload_rejected": {"request_id", "size_bytes", "content_type", "reason"}}
RESERVED = {"ts", "level", "event"}

def level_name(levelno):
    if levelno >= logging.ERROR:
        return "error"
    if levelno >= logging.WARNING:
        return "warn"
    if levelno >= logging.INFO:
        return "info"
    return "debug"

class JsonFormatter(logging.Formatter):
    def format(self, record):
        event = record.getMessage()
        allowed = ALLOWED.get(event, set()) - RESERVED
        body = {k: v for k, v in getattr(record, "fields", {}).items() if k in allowed}
        body.update({
            "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(record.created)),
            "level": level_name(record.levelno),
            "event": event,
        })
        return json.dumps(body, separators=(",", ":"))

handler = logging.StreamHandler(sys.stdout)
handler.setFormatter(JsonFormatter())
log = logging.getLogger("photo")
log.addHandler(handler)
log.setLevel(logging.INFO)

log.warning("avatar_upload_rejected", extra={"fields": {
    "request_id": "3f0c2a9e-7d4b-4c1e-9a55-0b6f2d8e1c77",
    "size_bytes": 7340032,
    "content_type": "image/tiff",
    "reason": "unsupported_type",
}})
```

The formatter keeps only the fields on the event's allowlist, and writes
`ts`, `level` and `event` last so no field can overwrite them. Levels map by
range, so `CRITICAL` becomes `error`.

## Levels

| Level | Use it when |
| --- | --- |
| error | A promise the service makes was broken and a person may need to act. |
| warn | Something went wrong but the service recovered, for example a retry that succeeded or a fallback that was used. |
| info | A business event worth counting or finding later, for example an order placed. |
| debug | Extra diagnostic detail. Off in production unless someone enables it for a while. |

Do not use error for an expected client mistake, such as a 400 caused by bad
input. That is info or warn, depending on whether it hints at a problem.

## Request id

A caller that sets the id controls the correlation: it can reuse another
request's id or put sensitive text into telemetry. So the id is internal.

1. At the public edge (the first service that receives client traffic),
   generate a new random UUID (version 4) for each request. Do not adopt an
   `x-request-id` value from the public client.
2. Accept an inbound `x-request-id` only from authenticated infrastructure
   inside the boundary (for example the service's own gateway, which
   removes the client's header), and only if it matches
   `^[A-Za-z0-9_-]{1,64}$`. Otherwise generate a new UUID.
3. Bind the id to the request-scoped logger so every line in the request
   has it.
4. Set it as an attribute on the active span.
5. Forward it in the `x-request-id` header only on calls to services inside
   the approved boundary.
6. Return it in the `x-request-id` response header.

Illustration:

```python
import re, uuid

_ID_OK = re.compile(r"[A-Za-z0-9_-]{1,64}")

def pick_request_id(header_value, from_trusted_hop):
    if from_trusted_hop and header_value is not None and _ID_OK.fullmatch(header_value):
        return header_value
    return str(uuid.uuid4())
```

`from_trusted_hop` is true only for a caller that authenticated as internal
infrastructure. Use `fullmatch`, not a search, so a value with a valid
prefix and junk after it is still rejected. Never log the rejected raw
value: it is untrusted input and can carry injected text.

## What may be recorded

Keep an explicit allowlist of fields per event. Anything not on the list is
dropped, not logged by default.

Never record:

- secrets, API keys, tokens, session cookies, passwords,
- full personal data such as complete email addresses, names with
  addresses, payment numbers,
- whole request or response bodies.

Check the hidden places too:

- error objects: a nested `cause` or a database error can quote the input
  row; log the error type and a safe message, not the full object,
- URL paths and query strings: `/reset/<token>` or `?email=` leak data;
  log the route template (`/reset/{token}`) instead,
- span attributes and metric labels: the same allowlist applies there.

When a value is needed for correlation, log a redacted or hashed form, for
example the domain part of an email or a keyed hash of a user id.

If the logs go to a backend outside the user's control and could carry
private data, stop and ask the orchestrator for authorization first.
