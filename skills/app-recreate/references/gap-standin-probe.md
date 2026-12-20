# Stand-in probe

A stand-in agrees with the recording that built it by construction. `recreate
standin-probe` measures it against other recordings of the live app: probes.

## Design

- Inputs: `--task C`, 1 or more probes (`--probe-capture FILE`,
  `--probe-scenario FILE`), and the exact inputs of the last `standin build`
  (`--built-capture FILE`, `--built-scenario FILE`), in the same order.
- The command reads every file through its record in A (`retry=False`):
  `K/standin/bundle.json`, each capture and each scenario. A capture must be
  redacted, valid and of this task, as for `standin build`.
- The build inputs give the map from each real origin to its bundle label
  (`origin-N`). Their endpoints must be the endpoints of the bundle, with the
  same ids. Else the command refuses.
- A probe whose `capture_id` is a build input is refused.
- For each probe: reset the stand-in (`POST /__standin/reset`, no scenario),
  then send each usable exchange of the probe in `seq` order to the stand-in
  server of `cmd_standin.make_server`, in this process, on `127.0.0.1`.
- Ids: when a probe answer and the stand-in answer hold records, the command
  pairs them: 1 object with 1 object, a list by a natural key (a field that is
  not an id or a clock value, is in each record and is unique on each side).
  Each id field of a pair maps the live id to the stand-in id. A later request
  gets the mapped id in its path segments, query values and JSON id fields.
- Compare: status, media type with charset, then the body. A JSON body is
  compared by field; else the text must be equal. An id field agrees through
  the map. A clock value (an ISO 8601 date or date-time string) agrees when
  both have the same format: the same text with each digit as `9`.
- Each exchange is `agrees`, `differs` (with field paths) or `not-served`
  (reason `not-recorded`, `unmodeled`, `error` or `unknown-origin`).

Record: `C/standin/probe.json` (schema `standin-probe`), recorded in A. 1 run
replaces it. Fields: `format`, `task_id`, `created`, `bundle_sha256`, `status`
(`agrees`, `differs` or `empty`), `counts`, `probes` (input, capture id,
replayed count, skipped counts by reason), `endpoints` (endpoint id or null,
origin label or null, method, template, bundle mode or null, `status`
`agrees`, `differs`, `not-served` or `partial`, counts, up to 50 `paths`,
`paths_omitted`, `reasons`), `unprobed` (bundle endpoint ids that no probe
sent) and `unknowns`.

Exit codes: 0 the record is written and each replayed exchange agrees. 1 the
record is written, and an exchange differs or is not served, or no exchange
was replayed. 2 refused: a caller mistake, a missing or changed record, a
probe that is a build input, build inputs that do not give the bundle, or a
limit.

Limits: at most 16 probes and 256 build inputs, 64 MiB for each capture, the
bundle limit of `standin`, at most 2000 replayed exchanges, at most 10000
mapped ids, 50 paths per endpoint, 256 characters per path. JSON nests at most
64 levels (`app_scan.require_shallow`).

The command never contacts the network. Its only socket is the loopback
server in its own process. It writes nothing to D or K. No text of the record
crosses the wall: it stays on C.

## Use

The controller or the operator runs it after `standin publish`. Record 1 or
more probes first with `recreate web capture` or `recreate web scenario`: the
same flows with other data, or flows that the build did not see. Do not give a
probe to `standin build`. Then run, with the exact inputs of the last
`standin build`:

```
recreate standin-probe --task C \
  --probe-capture C/runs/w-00000000000000b2/capture.json \
  --built-capture C/runs/w-00000000000000a1/capture.json
```

stdout is the record and its path. stderr has 1 summary line, for example
`recreate standin-probe: differs: 6 exchanges, 4 agree, 1 differ, 1 not
served, 0 skipped, 1 endpoints unprobed`.

Read the record by endpoint. `differs` with the path `$.ok` means the
stand-in answers that field with another value. `not-served` with
`not-recorded` means the bundle has no answer for the request. Capture that
flow again and build again. `partial` means some requests of the endpoint
were served and agreed, and others were not served. An endpoint in `unprobed`
has no measurement. Exit 1 does not stop a later step by itself. GATE 2 reads
a current record: an endpoint of a web unit that is `differs`, `not-served`
or `partial` makes the `standin-replay` check `unverified`, and the note names
the endpoint. No record, or a stale or changed one, gives the note `fidelity:
not measured` and changes no verdict.

## Not done

- `next` does not offer the command. Reason: no record names the inputs of
  the last `standin build`, so `next` cannot give the `--built-*` inputs.
- An `empty` record or an endpoint of the unit in `unprobed` measures nothing.
  GATE 2 does not require a probe. Reason: a run without a probe keeps its
  current steps.
- A numeric clock value (epoch seconds) compares by value, so it differs.
  Reason: a number does not show that it is a clock. Only an ISO 8601 string
  compares by format.
- Ids map only in records at the top of an answer, in a list or in an
  envelope with 1 list of records. A record nested in a record does not map
  its ids. Reason: the stand-in models only these shapes.
- A path segment or a query value that equals a mapped live id is replaced,
  also when it is not an id. Reason: a probe has no route schema. Both values
  are server ids of the same probe, so a false replacement is rare.
- A list compares item by item in its order. Reason: the stand-in keeps the
  order of its records, and an API list order is part of its answer.
- WebSocket frames are not replayed. Reason: the stand-in serves HTTP only.
  They count as `skipped` with the reason `websocket`.
- The stand-in starts each probe from the initial records of all its
  scenarios. A probe of a live app with other data then differs. Reason: the
  live state at probe time is unknown, and no other state is closer.
