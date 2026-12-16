# Example procedures for runbooks

These are examples for the user to adapt and run with their own access. You
write and explain them. You do not run them against the user's systems.
Every network probe in them has a time limit.

## Service health check

Full script and test: `script-health-check.md`.

- Takes a list of health URLs.
- Probes each URL once, with a 5 second limit.
- Only a 2xx first answer from the probed URL counts as healthy. A redirect
  is a failure. A refused connection or a timeout is a failure that has no
  status code.
- Prints 1 line per URL: `OK` or `FAIL`, the status (or `---`), the URL.
- Exits with a non-zero code when any URL failed.

Example: 3 health URLs, 1 service does not answer. The output has 2 `OK`
lines, 1 `FAIL ---` line, and the exit code is 1.

## Log collection for an incident

Full script and test: `script-collect-logs.md`.

- Checks the incident id first. Letters, digits, `-` and `_` only. An id with
  a slash, a `..` step, a space or any other character stops the script with
  a non-zero code, and nothing is written.
- Needs the approved cluster context, namespace, label selector, database
  host and database name of the incident set explicitly. It uses no default
  target.
- Creates a fresh temporary folder that only its user can open.
- Collects the last 30 minutes of app and platform logs, a snapshot of
  resource use, and a list of active database connections.
- The session summary asks only for the columns a responder needs (state,
  start time, wait state, duration). The SQL statement text stays out, as it
  may contain secrets or personal data. When a user needs the statements,
  they must redact them first.
- Packs everything into 1 archive and prints where it is.
- Prints a warning: the archive holds restricted data and stays private.
- Reports `complete`, `partial` or `failed` with its own exit code, so a
  collection with failed collectors never looks like a success.

## Certificate expiry check

Full script and test: `script-cert-expiry.md`.

- Input: host names, plus a warning window that defaults to 30 days.
- Gets the verified certificate of each host from a TLS reader the user adds,
  with a 5 second limit.
- Expiry inside the window, compared in exact seconds, gives `WARN` with the
  remaining days.
- An expired, unverified or unreadable certificate, or one that does not
  name the host, gives `FAIL`.
- Exits with a non-zero code when any host warned or failed.

## Disk space: inventory only

This procedure looks and reports. It deletes nothing.

```sh
df -h
du -sh <JOURNAL_DIR>
docker system df --verbose
find <LOG_DIR> -type f -name '*.gz' -mtime +7 -ls
```

What each line shows:

1. Use of each mounted file system.
2. Space that the system journal takes.
3. Space that container images, containers and volumes take.
4. Every `.gz` log file last changed over 7 days ago, and its size.

Rules for the cleanup that follows:

- Real cleanup follows the retention policy that each service owner has
  approved, on exact paths that someone has reviewed.
- Never prune container volumes as a quick fix. Volumes can hold data and
  backups.
- Never empty shared temporary folders. They can hold incident evidence or
  files that other processes still use.
- A deletion on a production host is a production change. Mark it as needing
  owner approval, as `runbook-authoring.md` says.
