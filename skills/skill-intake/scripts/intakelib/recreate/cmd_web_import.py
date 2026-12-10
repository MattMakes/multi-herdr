from __future__ import annotations

import json
import sys

from . import capture_import, cdp, protobuf_wire, redact, state, web_observe

HELP = "import a mitmproxy, Fiddler SAZ or HTTP/3 qlog capture and decode its protobuf and gRPC bodies"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task folder (C) that recreate acquire printed")
    p.add_argument("--format", required=True, choices=capture_import.FORMATS, help="the format of the input")
    p.add_argument("--input", required=True, help="the capture file to read")
    p.add_argument("--allow-origin", action="append", required=True, metavar="ORIGIN",
                   help="scheme://host[:port]; repeat for each allowed origin")
    p.add_argument("--proto", action="append", default=[], metavar="FILE",
                   help="a .proto file that types the protobuf and gRPC bodies; repeat for each file")
    p.add_argument("--secrets-file", help="declared secrets: a JSON list of strings, or 1 per line")


def _proto_text(path: str) -> tuple[str, str]:
    try:
        return path, web_observe.read_input(path, protobuf_wire.PROTO_LIMIT).decode("utf-8")
    except UnicodeDecodeError:
        raise web_observe.WebError("input_invalid", f"{path} is not UTF-8 text") from None


def _schema(paths: list[str]) -> protobuf_wire.Schema | None:
    if not paths:
        return None
    if len(paths) > protobuf_wire.MAX_PROTO_FILES:
        raise web_observe.WebError("usage", f"give at most {protobuf_wire.MAX_PROTO_FILES} --proto files")
    try:
        return protobuf_wire.parse_proto([_proto_text(p) for p in paths])
    except protobuf_wire.ProtoError as e:
        raise web_observe.WebError("input_invalid", f"a .proto file is not readable: {e}") from None


def _report(capture: dict, record: dict) -> dict:
    return {"capture_id": capture["capture_id"], "capture": record["capture"],
            "record": record["capture"].replace("capture.json", capture_import.RECORD), "format": record["format"],
            "exchanges": record["exchanges"], "http": len(capture["http"]), "excluded": capture["excluded"],
            "skipped": sum(record["skipped"].values()), "decoded": len(record["decoded"]),
            "redactions": capture["redaction"]["count"] + record["redaction"]["count"]}


def _import(args) -> dict:
    allow = cdp.Allowlist(args.allow_origin)
    schema = _schema(args.proto)
    out = web_observe.Output(state.load(args.task), redact.load_secrets_file(args.secrets_file))
    req = capture_import.Request(args.format, args.input, allow, list(args.allow_origin), schema)
    return _report(*capture_import.import_capture(out, req))


def run(args) -> int:
    try:
        report = _import(args)
    except (cdp.CdpError, web_observe.WebError, state.SchemaFailure) as e:
        print(f"recreate web-import: {e}", file=sys.stderr)
        return 2 if getattr(e, "caller_mistake", False) else 1
    print(json.dumps(report, indent=2, sort_keys=True))
    print(f"{report['format']} import {report['capture_id']}: {report['http']} exchange(s), "
          f"{report['skipped']} skipped, {report['decoded']} decoded body(ies)", file=sys.stderr)
    return 0
