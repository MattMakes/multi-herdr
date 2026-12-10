# web-import

`recreate web-import` imports a saved network capture in a format other than
HAR, and decodes protobuf and gRPC bodies. It runs no Chrome and uses no
network.

## Design

- Inputs: `--task C`, `--format mitmproxy|saz|qlog`, `--input FILE`, 1 or
  more `--allow-origin ORIGIN`, 0 or more `--proto FILE`, and an optional
  `--secrets-file FILE`.
  - `mitmproxy`: a flow file, a stream of tnetstring flow objects.
  - `saz`: a Fiddler archive, a zip with `raw/<n>_c.txt` (request) and
    `raw/<n>_s.txt` (response).
  - `qlog`: an HTTP/3 qlog, JSON (`traces`) or JSON-SEQ (records after a
    0x1E byte).
  - `--proto`: a `.proto` file (proto2 or proto3). Messages, enums, nested
    types, `map`, `oneof`, packed fields and `service` blocks are read.
- Each exchange becomes 1 HAR entry and goes through the HAR import of
  `web_observe.py`: the same allowlist, redirects, scripts, source maps,
  redaction and fingerprints as `web har`.
- Records, both on C, both recorded in A with `authority.record`:
  - `C/runs/<capture-id>/capture.json` (schema `web-capture`), written by
    `web_observe.write_capture`. Its `source` is `har`, because that schema
    allows only `live`, `har` and `bundle`.
  - `C/runs/<capture-id>/web-import.json` (schema `web-import`), recorded
    after the capture under its own transition. Fields: `capture_id`,
    `task_id`, `created`, `format`, `input_sha256`, `input_bytes`, `capture`,
    `exchanges`, `skipped` (count per reason), `schema` (files, messages,
    services, unresolved type names), `decoded` (1 row per decoded body),
    `omitted` (count per reason) and `redaction`.
- A `decoded` row: `seq` of the `http` row of the capture (null when the row
  has no row of its own), `entry` (0-based index in the input), `direction`,
  `framing` (`protobuf`, `grpc`, `grpc-web`, `grpc-web-text`), `type`,
  `type_source` (`rpc`, `content-type` or null), `unknown` (the reason when
  `type` is null) and `messages`.
- A decoded message is `{"fields": {...}, "unknown": [...]}`. With a type, a
  field is under its schema name. A field with no schema entry, a wire type
  that differs from the schema, or a type that no `--proto` file declares is
  an `unknown` row with `name` null or the schema name, and a `reason`. With
  no type, each field is an `unknown` row: field number, wire type, value.
- A length-delimited value with no message type is `{"bytes": n, "text": s}`.
  `text` is the UTF-8 text, else null. `bytes` fields are written the same
  way. No base64 is written, so the redaction sees each text.
- Exit codes: 0 imported, 1 a refused record (`fingerprints_refused`), a
  schema failure or a record over its size limit, 2 a caller mistake
  (`usage`, `input_invalid`, `input_too_large`, `origin_refused`).
- Limits: input 256 MiB; tnetstring and JSON depth 64
  (`app_scan.require_shallow` for each JSON input and each JSON-SEQ record);
  20000 exchanges; SAZ 40000 members, each at most 64 MiB, 256 MiB in all;
  a decompressed body at most 64 MiB; `.proto` 1 MiB each, 64 files;
  protobuf nesting 24; 1000 frames per body; 10000 fields per message;
  4000 decoded rows; the record at most 64 MiB.
- Not done: see the list at the end.

## Use

The controller or the operator runs it after `recreate acquire`, on a web
task or a source task, when a capture exists only in one of these formats.
Give `--proto` when the app talks gRPC, gRPC-web or protobuf and the operator
has its `.proto` files. The analyst and the auditor read `web-import.json`
beside `capture.json`. Neither record leaves C.

Example:

```sh
recreate web-import --task "$C" --format saz --input shop.saz \
  --allow-origin https://shop.example --proto cart.proto
```

The output is 1 JSON report: `capture_id`, `capture`, `record`, `format`,
`exchanges`, `skipped`, `decoded` and `redactions`.

## Format rules

- mitmproxy: a flow of `type` `http` with a `request` (`method`, `scheme`,
  `host`, `port`, `path`, `headers`, `content`) gives 1 exchange. Another
  flow type is skipped (`flow_type`). A flow with no `response` is skipped
  (`no_response`). A shape error skips the flow (`flow_invalid`). A
  `content` of null is a missing body. `websocket.messages` gives frames: a
  text frame as text, a binary frame as base64 text.
- SAZ: the request line must hold an absolute `http` or `https` URL. A
  `CONNECT` request is skipped (`tunnel`). An origin-form target is skipped
  (`url_relative`), because the archive does not say the scheme. A request
  with no response member is skipped (`no_response`). A message with no
  blank line after its headers is skipped (`message_invalid`). Chunked
  bodies are joined. `gzip` and `deflate` bodies are expanded. Another
  content coding gives the body failure `encoding_unsupported`. An encrypted
  member refuses the archive.
- qlog: events named `h3:`, `http3:` or `http:` with `frame_created` or
  `frame_parsed` are read. The vantage point `client` makes created frames
  the request; `server` makes them the response. Another vantage point skips
  the trace (`vantage_unknown`). An event in array form is skipped
  (`event_form`). A stream needs `:method`, `:scheme`, `:authority` and
  `:path`, else it is skipped (`headers_incomplete`). A stream with no
  `:status` is skipped (`no_response`). A DATA frame with a length and no
  hex payload gives the body failure `body_missing`.
- gRPC: the content type `application/grpc` or `application/grpc-web` (with
  `+proto`, or `-text` for base64) selects the 5-byte frame reader. The
  path `/<package.Service>/<Method>` selects the input type for the request
  and the output type for the response. A compressed frame is expanded when
  `grpc-encoding` is `gzip`, else it gets the error
  `compression_unsupported`. A grpc-web trailer frame is kept as text.
- protobuf: the content type `application/x-protobuf`,
  `application/protobuf`, `application/vnd.google.protobuf` or
  `application/x-google-protobuf` selects 1 message. Its type is the
  `proto` or `messageType` parameter of the content type, else unknown.

## Not done

- HAR input with protobuf decoding: the HAR entry readers of
  `web_observe.py` are private. See the requests file.
- Fiddler WebSocket members (`raw/<n>_w.txt`) and `raw/<n>_m.xml` timing:
  no consumer of the capture reads them.
- SAZ archives with a password: the standard library cannot open them
  safely, so they are refused.
- `br` and `zstd` content codings: the standard library has no decoder.
- qlog bodies that only give a length: qlog does not hold the bytes.
- proto2 `group` fields and `extend` blocks: a `group` refuses the file;
  `extend` blocks are skipped, so their fields stay unknown.
- `google.protobuf.Any` unpacking and the canonical protobuf JSON forms
  (int64 as strings, base64 bytes): the record is for analysis, not for
  replay.
- A message type for a plain protobuf body with no content type parameter:
  the command does not guess it.
- The capture `source` names `har`, not the input format: the schema
  `web-capture` is not owned here. `web-import.json` holds the format.
