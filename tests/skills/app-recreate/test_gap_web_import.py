from __future__ import annotations

import base64
import gzip
import hashlib
import io
import json
import struct
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

from base import RecreateTestCase
from intakelib.recreate import authority, capture_import, cdp, protobuf_wire, state, web_observe

ORIGIN = "https://shop.example"
SECRET = "declared-secret-value-42"
GRPC_WEB = b"application/grpc-web+proto"
CART_PROTO = """
syntax = "proto3";
package cart.v1;
// a line comment
/* a block
   comment */
message Item {
  string sku = 1;
  int32 count = 2;
  Kind kind = 3;
  repeated int32 sizes = 4;
  map<string, int64> tags = 5;
  Note note = 6;
  sint32 delta = 7;
  double price = 8;
  bytes blob = 9;
  oneof choice { string gift = 10; bool rush = 11; }
  Missing lost = 12;
}
enum Kind { KIND_UNSET = 0; KIND_BOOK = 1; }
message Note { string text = 1; }
message GetRequest { string cart_id = 1; }
message GetReply { repeated Item items = 1; }
service Cart { rpc Get (GetRequest) returns (GetReply) { option deprecated = true; } }
"""


def varint(n: int) -> bytes:
    out = bytearray()
    while True:
        low, n = n & 0x7F, n >> 7
        out.append(low | (0x80 if n else 0))
        if not n:
            return bytes(out)


def field(number: int, wire: int, payload: bytes) -> bytes:
    return varint(number << 3 | wire) + payload


def length(number: int, payload: bytes) -> bytes:
    return field(number, 2, varint(len(payload)) + payload)


def item_bytes() -> bytes:
    tag = length(1, b"color") + field(2, 0, varint(7))
    return b"".join([
        length(1, b"BOOK-1"), field(2, 0, varint(2)), field(3, 0, varint(1)),
        length(4, varint(3) + varint(4)), length(5, tag), length(6, length(1, b"hello " + SECRET.encode())),
        field(7, 0, varint(5)), field(8, 1, struct.pack("<d", 1.5)), length(9, b"\xff\xfe"),
        field(11, 0, varint(1)), field(12, 0, varint(9)), field(99, 0, varint(5)),
    ])


def reply_bytes() -> bytes:
    return length(1, item_bytes())


def frame(payload: bytes, flags: int = 0) -> bytes:
    return bytes([flags]) + len(payload).to_bytes(4, "big") + payload


def tnet(value) -> bytes:
    if isinstance(value, bool):
        return tnet_raw(b"true" if value else b"false", b"!")
    if value is None:
        return b"0:~"
    if isinstance(value, int):
        return tnet_raw(str(value).encode(), b"#")
    if isinstance(value, float):
        return tnet_raw(repr(value).encode(), b"^")
    if isinstance(value, bytes):
        return tnet_raw(value, b",")
    if isinstance(value, str):
        return tnet_raw(value.encode(), b";")
    if isinstance(value, list):
        return tnet_raw(b"".join(tnet(v) for v in value), b"]")
    return tnet_raw(b"".join(tnet(k) + tnet(v) for k, v in value.items()), b"}")


def tnet_raw(payload: bytes, kind: bytes) -> bytes:
    return str(len(payload)).encode() + b":" + payload + kind


def flow(path: bytes, request: bytes | None, response: bytes | None, kind: bytes = GRPC_WEB, **extra) -> dict:
    headers = [[b"content-type", kind]]
    doc = {"version": 19, "type": "http",
           "request": {"method": b"POST", "scheme": b"https", "host": "shop.example", "port": 443, "path": path,
                       "http_version": b"HTTP/2.0", "headers": headers, "content": request},
           "response": {"status_code": 200, "reason": b"OK", "headers": headers, "content": response}}
    return {**doc, **extra}


def grpc_flow() -> dict:
    return flow(b"/cart.v1.Cart/Get", frame(length(1, b"c-1")), frame(reply_bytes()) + frame(b"grpc-status: 0\r\n", 0x80))


def raw_http(start: str, headers: dict[str, str], body: bytes = b"") -> bytes:
    lines = [start] + [f"{k}: {v}" for k, v in headers.items()]
    return ("\r\n".join(lines) + "\r\n\r\n").encode() + body


def chunked(data: bytes) -> bytes:
    half = len(data) // 2
    parts = [data[:half], data[half:]]
    return b"".join(f"{len(p):x}\r\n".encode() + p + b"\r\n" for p in parts) + b"0\r\n\r\n"


def saz_members() -> dict[str, bytes]:
    reply = raw_http("HTTP/1.1 200 OK", {"Content-Type": "application/json", "Transfer-Encoding": "chunked",
                                         "Content-Encoding": "gzip"}, chunked(gzip.compress(b'{"ok":true}')))
    return {
        "raw/01_c.txt": raw_http("POST https://shop.example/api/save HTTP/1.1",
                                 {"Host": "shop.example", "Content-Type": "application/json"}, b'{"a":1}'),
        "raw/01_s.txt": reply,
        "raw/02_c.txt": raw_http("CONNECT shop.example:443 HTTP/1.1", {"Host": "shop.example:443"}),
        "raw/02_s.txt": raw_http("HTTP/1.1 200 Connection Established", {}),
        "raw/03_c.txt": raw_http("GET /relative HTTP/1.1", {"Host": "shop.example"}),
        "raw/03_s.txt": raw_http("HTTP/1.1 200 OK", {}),
        "raw/04_c.txt": raw_http("GET https://shop.example/lonely HTTP/1.1", {}),
        "raw/05_c.txt": b"GET https://shop.example/broken HTTP/1.1\r\nHost: x",
        "raw/05_s.txt": raw_http("HTTP/1.1 200 OK", {}),
        "raw/06_c.txt": raw_http("GET https://shop.example/br HTTP/1.1", {}),
        "raw/06_s.txt": raw_http("HTTP/1.1 200 OK", {"Content-Encoding": "br"}, b"\x01\x02"),
    }


def zip_bytes(members: dict[str, bytes]) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in members.items():
            z.writestr(name, data)
    return buffer.getvalue()


def h3(name: str, stream: int, frame_doc: dict, raw: dict | None = None) -> dict:
    data = {"stream_id": stream, "frame": frame_doc}
    if raw is not None:
        data["raw"] = raw
    return {"time": 0, "name": name, "data": data}


def h3_headers(pairs: list[tuple[str, str]]) -> dict:
    return {"frame_type": "headers", "headers": [{"name": k, "value": v} for k, v in pairs]}


def request_headers(path: str) -> dict:
    return h3_headers([(":method", "GET"), (":scheme", "https"), (":authority", "shop.example"), (":path", path)])


def qlog_events() -> list[dict]:
    body = b'{"items":[]}'
    reply = h3_headers([(":status", "200"), ("content-type", "application/json")])
    return [
        h3("h3:frame_created", 0, request_headers("/api/items")),
        h3("h3:frame_parsed", 0, reply),
        h3("h3:frame_parsed", 0, {"frame_type": "data"}, {"length": len(body), "data": body.hex()}),
        h3("h3:frame_created", 4, request_headers("/api/large")),
        h3("h3:frame_parsed", 4, reply),
        h3("h3:frame_parsed", 4, {"frame_type": "data"}, {"length": 900}),
        h3("h3:frame_created", 8, h3_headers([(":method", "GET")])),
        h3("h3:frame_created", 12, request_headers("/api/none")),
        [0, "http", "frame_created", {}],
    ]


def qlog_doc(vantage: str = "client") -> dict:
    return {"qlog_version": "0.3", "traces": [{"vantage_point": {"type": vantage}, "events": qlog_events()}]}


def nested_message(depth: int) -> bytes:
    data = b""
    for _ in range(depth):
        data = length(1, data)
    return data


class ImportCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.t = state.create(self.state / "app-recreate")
        self.c = self.t.c

    def put(self, name: str, data: bytes | str) -> Path:
        path = self.tmp / name
        path.write_bytes(data.encode() if isinstance(data, str) else data)
        return path

    def proto(self, text: str = CART_PROTO) -> Path:
        return self.put("cart.proto", text)

    def secrets(self) -> Path:
        return self.put("secrets.json", json.dumps([SECRET]))

    def web_import(self, fmt: str, path: Path, *extra: str):
        return self.run_recreate("web-import", "--task", str(self.c), "--format", fmt, "--input", str(path),
                                 "--allow-origin", ORIGIN, *extra)

    def imported(self, fmt: str, path: Path, *extra: str) -> tuple[dict, dict, dict]:
        r = self.web_import(fmt, path, *extra)
        self.assertEqual(r.returncode, 0, r.stderr)
        report = json.loads(r.stdout)
        capture = authority.trusted(self.t, self.c / report["capture"]).doc
        record = authority.trusted(self.t, self.c / report["record"]).doc
        self.assertEqual(self.schema_errors(capture, "web-capture"), [])
        self.assertEqual(self.schema_errors(record, "web-import"), [])
        return report, capture, record

    def mitm(self, *flows: dict) -> Path:
        return self.put("flows.mitm", b"".join(tnet(f) for f in flows))

    def in_process(self, fmt: str, path: Path, schema=None) -> tuple[dict, dict]:
        out = web_observe.Output(self.t, [])
        return capture_import.import_capture(out, capture_import.Request(fmt, str(path), cdp.Allowlist([ORIGIN]),
                                                                         [ORIGIN], schema))

    def refused(self, fmt: str, path: Path, code: str, *extra: str) -> str:
        r = self.web_import(fmt, path, *extra)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(code, r.stderr)
        self.assertEqual(list(self.c.glob("runs/*/*.json")), [])
        return r.stderr


def response_row(record: dict) -> dict:
    return next(row for row in record["decoded"] if row["direction"] == "response")


class MitmproxyTest(ImportCase):
    def test_a_grpc_web_flow_decodes_with_the_schema_into_named_fields(self):
        _, capture, record = self.imported("mitmproxy", self.mitm(grpc_flow()), "--proto", str(self.proto()))
        row = response_row(record)
        self.assertEqual((row["framing"], row["type"], row["type_source"]), ("grpc-web", "cart.v1.GetReply", "rpc"))
        self.assertEqual(row["seq"], capture["http"][0]["seq"])
        item = row["messages"][0]["message"]["fields"]["items"][0]["fields"]
        expected = {"sku": "BOOK-1", "count": 2, "kind": "KIND_BOOK", "sizes": [3, 4], "tags": {"color": 7},
                    "delta": -3, "price": 1.5, "blob": {"bytes": 2, "text": None}, "rush": True}
        self.assertEqual({k: item[k] for k in expected}, expected)

    def test_a_field_number_with_no_schema_entry_is_an_unknown_row(self):
        _, _, record = self.imported("mitmproxy", self.mitm(grpc_flow()), "--proto", str(self.proto()))
        unknown = response_row(record)["messages"][0]["message"]["fields"]["items"][0]["unknown"]
        self.assertIn({"field": 99, "name": None, "wire": "varint", "value": 5, "reason": "field_unknown"}, unknown)

    def test_a_field_of_an_undeclared_type_stays_unknown_and_is_listed(self):
        _, _, record = self.imported("mitmproxy", self.mitm(grpc_flow()), "--proto", str(self.proto()))
        unknown = response_row(record)["messages"][0]["message"]["fields"]["items"][0]["unknown"]
        self.assertIn({"field": 12, "name": "lost", "wire": "varint", "value": 9, "reason": "type_unresolved"},
                      unknown)
        self.assertEqual(record["schema"]["unresolved"], ["Missing"])

    def test_the_grpc_web_trailer_frame_is_kept_as_text(self):
        _, _, record = self.imported("mitmproxy", self.mitm(grpc_flow()), "--proto", str(self.proto()))
        trailer = response_row(record)["messages"][1]
        self.assertEqual((trailer["trailer"], trailer["text"], trailer["message"]), (True, "grpc-status: 0\r\n", None))

    def test_the_request_body_decodes_with_the_input_type_of_the_rpc(self):
        _, _, record = self.imported("mitmproxy", self.mitm(grpc_flow()), "--proto", str(self.proto()))
        row = next(r for r in record["decoded"] if r["direction"] == "request")
        self.assertEqual(row["type"], "cart.v1.GetRequest")
        self.assertEqual(row["messages"][0]["message"], {"fields": {"cart_id": "c-1"}, "unknown": []})

    def test_without_a_schema_each_field_is_a_wire_row_with_no_name(self):
        _, _, record = self.imported("mitmproxy", self.mitm(grpc_flow()))
        row = response_row(record)
        self.assertEqual((row["type"], row["unknown"]), (None, "no_schema"))
        top = row["messages"][0]["message"]
        self.assertEqual(top["fields"], {})
        self.assertEqual([(u["field"], u["name"], u["wire"], u["reason"]) for u in top["unknown"]],
                         [(1, None, "len", "no_type")])

    def test_a_declared_secret_in_a_decoded_string_is_redacted(self):
        r = self.web_import("mitmproxy", self.mitm(grpc_flow()), "--proto", str(self.proto()),
                            "--secrets-file", str(self.secrets()))
        self.assertEqual(r.returncode, 0, r.stderr)
        record_text = (self.c / json.loads(r.stdout)["record"]).read_text()
        self.assertNotIn(SECRET, record_text)
        self.assertGreater(json.loads(record_text)["redaction"]["count"], 0)

    def test_other_flow_types_and_flows_without_a_response_are_skipped(self):
        lonely = {**grpc_flow(), "response": None}
        report, capture, record = self.imported("mitmproxy", self.mitm(grpc_flow(), {"type": "tcp"}, lonely))
        self.assertEqual(record["skipped"], {"flow_type": 1, "no_response": 1})
        self.assertEqual((record["exchanges"], capture["excluded"], len(capture["http"])), (3, 2, 1))
        self.assertEqual(report["skipped"], 2)

    def test_a_flow_outside_the_allowlist_gets_no_row_and_no_decoded_body(self):
        outside = {**grpc_flow(), "request": {**grpc_flow()["request"], "host": "evil.example"}}
        _, capture, record = self.imported("mitmproxy", self.mitm(outside), "--proto", str(self.proto()))
        self.assertEqual((capture["http"], record["decoded"], capture["excluded"]), ([], [], 1))

    def test_a_flow_with_a_bad_shape_is_skipped(self):
        bad = {**grpc_flow(), "request": {"method": b"GET"}}
        _, _, record = self.imported("mitmproxy", self.mitm(bad))
        self.assertEqual(record["skipped"], {"flow_invalid": 1})

    def test_websocket_messages_become_frames(self):
        ws = flow(b"/socket", None, b"", kind=b"text/plain",
                  websocket={"messages": [[1, b"hello", True, 1.0], [2, b"\x00\x01", False, 2.0]]})
        _, capture, _ = self.imported("mitmproxy", self.mitm(ws))
        frames = [(f["direction"], f["opcode"], f["data"]) for f in capture["websocket"]]
        self.assertEqual(frames, [("sent", 1, "hello"), ("received", 2, None)])

    def test_a_truncated_flow_file_is_a_caller_mistake(self):
        self.refused("mitmproxy", self.put("cut.mitm", tnet(grpc_flow())[:-9]), "input_invalid")

    def test_a_flow_file_nested_past_the_depth_limit_is_refused(self):
        deep: object = 1
        for _ in range(70):
            deep = [deep]
        self.refused("mitmproxy", self.put("deep.mitm", tnet(deep)), "input_invalid")


class SazTest(ImportCase):
    def saz(self) -> tuple[dict, dict, dict]:
        return self.imported("saz", self.put("trace.saz", zip_bytes(saz_members())))

    def test_an_absolute_request_imports_with_its_chunked_gzip_body_expanded(self):
        _, capture, _ = self.saz()
        save = next(tx for tx in capture["http"] if tx["url"] == ORIGIN + "/api/save")
        self.assertEqual((save["method"], save["status"]), ("POST", 200))
        self.assertEqual((save["request_body"]["text"], save["response_body"]["text"]), ('{"a":1}', '{"ok":true}'))

    def test_tunnels_relative_targets_lonely_and_broken_requests_are_skipped(self):
        _, capture, record = self.saz()
        self.assertEqual(record["skipped"], {"tunnel": 1, "url_relative": 1, "no_response": 1,
                                             "message_invalid": 1})
        self.assertEqual(capture["excluded"], 4)

    def test_an_unknown_content_coding_is_a_body_failure(self):
        _, capture, _ = self.saz()
        br = next(tx for tx in capture["http"] if tx["url"] == ORIGIN + "/br")
        self.assertEqual(br["failure"], {"stage": "body", "code": "encoding_unsupported"})

    def test_an_encrypted_member_refuses_the_archive(self):
        data = bytearray(zip_bytes({"raw/01_c.txt": b"x"}))
        central = data.find(b"PK\x01\x02")
        data[6] |= 0x1
        data[central + 8] |= 0x1
        self.refused("saz", self.put("locked.saz", bytes(data)), "input_invalid")

    def test_a_damaged_archive_is_a_caller_mistake(self):
        self.refused("saz", self.put("broken.saz", b"PK\x03\x04 not a zip"), "input_invalid")

    def test_a_member_over_the_size_limit_refuses_the_archive(self):
        path = self.put("big.saz", zip_bytes(saz_members()))
        with patch.object(capture_import, "MEMBER_LIMIT", 16):
            with self.assertRaises(web_observe.WebError) as caught:
                self.in_process("saz", path)
        self.assertEqual(caught.exception.code, "input_too_large")

    def test_a_gzip_body_over_the_expansion_limit_is_a_body_failure(self):
        path = self.put("bomb.saz", zip_bytes(saz_members()))
        with patch.object(capture_import, "EXPANDED_LIMIT", 4):
            capture, _ = self.in_process("saz", path)
        save = next(tx for tx in capture["http"] if tx["url"] == ORIGIN + "/api/save")
        self.assertEqual(save["failure"], {"stage": "body", "code": "body_too_large"})


class QlogTest(ImportCase):
    def test_a_client_trace_joins_headers_and_data_per_stream(self):
        _, capture, record = self.imported("qlog", self.put("t.qlog", json.dumps(qlog_doc())))
        items = next(tx for tx in capture["http"] if tx["url"] == ORIGIN + "/api/items")
        self.assertEqual((items["method"], items["status"], items["response_body"]["text"]),
                         ("GET", 200, '{"items":[]}'))
        self.assertEqual(record["skipped"], {"event_form": 1, "headers_incomplete": 1, "no_response": 1})

    def test_a_data_frame_with_only_a_length_is_a_missing_body(self):
        _, capture, _ = self.imported("qlog", self.put("t.qlog", json.dumps(qlog_doc())))
        large = next(tx for tx in capture["http"] if tx["url"] == ORIGIN + "/api/large")
        self.assertEqual(large["failure"], {"stage": "body", "code": "body_missing"})

    def test_a_json_seq_file_reads_like_the_json_form(self):
        header = {"qlog_format": "JSON-SEQ", "trace": {"vantage_point": {"type": "client"}}}
        records = [header] + qlog_events()[:3]
        text = "".join("\x1e" + json.dumps(r) + "\n" for r in records)
        _, capture, _ = self.imported("qlog", self.put("t.sqlog", text))
        self.assertEqual([tx["url"] for tx in capture["http"]], [ORIGIN + "/api/items"])

    def test_a_server_trace_reverses_the_sides(self):
        events = [h3("h3:frame_parsed", 0, request_headers("/api/srv")),
                  h3("h3:frame_created", 0, h3_headers([(":status", "204")]))]
        doc = {"traces": [{"vantage_point": {"type": "server"}, "events": events}]}
        _, capture, _ = self.imported("qlog", self.put("s.qlog", json.dumps(doc)))
        self.assertEqual([(tx["url"], tx["status"]) for tx in capture["http"]], [(ORIGIN + "/api/srv", 204)])

    def test_a_trace_with_an_unknown_vantage_point_is_skipped(self):
        _, capture, record = self.imported("qlog", self.put("n.qlog", json.dumps(qlog_doc("network"))))
        self.assertEqual((capture["http"], record["skipped"]), ([], {"vantage_unknown": 1}))

    def test_a_qlog_nested_past_the_json_depth_limit_is_refused(self):
        deep: object = {}
        for _ in range(70):
            deep = {"a": deep}
        self.refused("qlog", self.put("deep.qlog", json.dumps({"traces": [deep]})), "input_invalid")

    def test_a_json_seq_record_that_is_not_json_is_refused(self):
        self.refused("qlog", self.put("bad.sqlog", "\x1e{\"trace\": {}}\n\x1e{oops\n"), "input_invalid")

    def test_a_qlog_without_traces_is_refused(self):
        self.refused("qlog", self.put("empty.qlog", json.dumps({"qlog_version": "0.3"})), "input_invalid")


class BodyTest(ImportCase):
    def plain(self, kind: bytes, payload: bytes) -> tuple[dict, dict]:
        return self.imported("mitmproxy", self.mitm(flow(b"/api/note", None, payload, kind=kind)),
                             "--proto", str(self.proto()))[1:]

    def test_a_protobuf_body_takes_its_type_from_the_content_type(self):
        _, record = self.plain(b"application/x-protobuf; messageType=\"cart.v1.Note\"", length(1, b"hi"))
        row = response_row(record)
        self.assertEqual((row["framing"], row["type"], row["type_source"]), ("protobuf", "cart.v1.Note",
                                                                            "content-type"))
        self.assertEqual(row["messages"][0]["message"]["fields"], {"text": "hi"})

    def test_a_protobuf_body_with_no_type_parameter_is_wire_only(self):
        _, record = self.plain(b"application/x-protobuf", length(1, b"hi"))
        row = response_row(record)
        self.assertEqual((row["type"], row["unknown"]), (None, "type_unknown"))

    def test_a_type_that_the_schema_lacks_is_wire_only(self):
        _, record = self.plain(b"application/protobuf; proto=cart.v1.Gone", length(1, b"hi"))
        self.assertEqual(response_row(record)["unknown"], "type_not_in_schema")

    def test_a_truncated_message_is_an_error_row_and_the_import_continues(self):
        _, record = self.plain(b"application/x-protobuf; messageType=cart.v1.Note", b"\x0a\x09hi")
        message = response_row(record)["messages"][0]
        self.assertEqual((message["message"], message["error"]), (None, "wire_invalid"))

    def test_a_grpc_web_text_body_is_base64_frames(self):
        text = base64.b64encode(frame(reply_bytes())) + base64.b64encode(frame(b"grpc-status: 0", 0x80))
        flows = flow(b"/cart.v1.Cart/Get", None, text, kind=b"application/grpc-web-text")
        _, _, record = self.imported("mitmproxy", self.mitm(flows), "--proto", str(self.proto()))
        row = response_row(record)
        self.assertEqual(row["framing"], "grpc-web-text")
        self.assertEqual([m["trailer"] for m in row["messages"]], [False, True])

    def test_a_gzip_grpc_frame_expands_and_another_coding_is_an_error(self):
        packed = frame(gzip.compress(length(1, b"hi")), 0x01)
        for coding, error in ((b"gzip", None), (b"snappy", "compression_unsupported")):
            with self.subTest(coding=coding):
                self.assertEqual(protobuf_wire.read_frames(packed, coding.decode())[0].error, error)

    def test_a_short_frame_is_a_truncated_frame_error(self):
        frames = protobuf_wire.read_frames(frame(b"abcdef")[:-2], "identity")
        self.assertEqual(frames[-1].error, "frame_truncated")

    def test_frames_past_the_frame_limit_are_cut_with_an_error(self):
        with patch.object(protobuf_wire, "MAX_FRAMES", 2):
            frames = protobuf_wire.read_frames(frame(b"a") * 3, "identity")
        self.assertEqual([f.error for f in frames], [None, None, "frame_limit"])

    def test_nesting_past_the_depth_limit_is_a_wire_error(self):
        schema = protobuf_wire.parse_proto([("n.proto", "message N { N n = 1; }")])
        with self.assertRaises(protobuf_wire.WireError) as caught:
            protobuf_wire.decode(nested_message(protobuf_wire.MAX_NESTING + 2), schema, "N")
        self.assertEqual(caught.exception.code, "too_deep")

    def test_a_message_over_the_field_limit_is_a_wire_error(self):
        with patch.object(protobuf_wire, "MAX_FIELDS", 2):
            with self.assertRaises(protobuf_wire.WireError) as caught:
                protobuf_wire.decode(field(1, 0, b"\x01") * 3, None, None)
        self.assertEqual(caught.exception.code, "too_many_fields")

    def test_a_group_wire_type_is_a_wire_error(self):
        with self.assertRaises(protobuf_wire.WireError) as caught:
            protobuf_wire.decode(field(1, 3, b""), None, None)
        self.assertEqual(caught.exception.code, "group_unsupported")

    def test_a_float_that_json_cannot_hold_is_written_as_text(self):
        schema = protobuf_wire.parse_proto([("f.proto", "message F { float f = 1; }")])
        decoded = protobuf_wire.decode(field(1, 5, struct.pack("<f", float("inf"))), schema, "F")
        self.assertEqual(decoded["fields"], {"f": "Infinity"})

    def test_decoded_rows_past_the_row_limit_are_counted_as_omitted(self):
        path = self.mitm(grpc_flow(), grpc_flow(), grpc_flow())
        with patch.object(capture_import, "MAX_DECODED", 2):
            _, record = self.in_process("mitmproxy", path)
        self.assertEqual((len(record["decoded"]), record["omitted"]), (2, {"decoded_limit": 4}))


class ProtoFileTest(ImportCase):
    def test_a_proto_file_with_a_syntax_error_is_a_caller_mistake(self):
        self.refused("mitmproxy", self.mitm(grpc_flow()), "input_invalid", "--proto",
                     str(self.put("bad.proto", "message A { string a = ; }")))

    def test_a_group_field_refuses_the_proto_file(self):
        text = 'syntax = "proto2"; message A { optional group G = 1 { optional int32 x = 2; } }'
        with self.assertRaises(protobuf_wire.ProtoError):
            protobuf_wire.parse_proto([("g.proto", text)])

    def test_a_proto_file_over_the_size_limit_is_refused(self):
        with patch.object(protobuf_wire, "PROTO_LIMIT", 8):
            with self.assertRaises(protobuf_wire.ProtoError):
                protobuf_wire.parse_proto([("big.proto", CART_PROTO)])

    def test_nested_types_resolve_from_the_inner_scope(self):
        text = "package p; message Outer { message Inner { int32 v = 1; } Inner inner = 1; }"
        schema = protobuf_wire.parse_proto([("o.proto", text)])
        decoded = protobuf_wire.decode(length(1, field(1, 0, varint(3))), schema, "p.Outer")
        self.assertEqual(decoded["fields"], {"inner": {"fields": {"v": 3}, "unknown": []}})

    def test_extend_blocks_are_skipped(self):
        text = 'syntax = "proto2"; message A { optional int32 a = 1; extensions 100 to 200; }\n' \
               "extend A { optional int32 b = 100; }"
        schema = protobuf_wire.parse_proto([("e.proto", text)])
        self.assertEqual(protobuf_wire.decode(field(1, 0, varint(4)), schema, "A")["fields"], {"a": 4})


class RecordTest(ImportCase):
    def test_a_record_changed_after_its_authority_entry_is_refused(self):
        report, _, _ = self.imported("mitmproxy", self.mitm(grpc_flow()))
        path = self.c / report["record"]
        path.write_text(path.read_text().replace('"mitmproxy"', '"saz"'))
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(self.t, path)

    def test_a_changed_fingerprint_record_refuses_the_import_and_writes_no_record(self):
        authority.record(self.t, self.c / "fingerprints.json", {"identifiers": [], "shingles": []})
        (self.c / "fingerprints.json").write_text('{"identifiers": [], "shingles": [], "x": 1}')
        r = self.web_import("mitmproxy", self.mitm(grpc_flow()))
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("fingerprints_refused", r.stderr)
        self.assertEqual(list(self.c.glob("runs/*/web-import.json")), [])

    def test_an_input_over_the_size_limit_is_refused(self):
        with patch.object(capture_import, "INPUT_LIMIT", 8):
            with self.assertRaises(web_observe.WebError) as caught:
                self.in_process("mitmproxy", self.mitm(grpc_flow()))
        self.assertEqual(caught.exception.code, "input_too_large")

    def test_an_origin_that_is_not_an_origin_is_a_caller_mistake(self):
        r = self.run_recreate("web-import", "--task", str(self.c), "--format", "saz", "--input",
                              str(self.put("x.saz", zip_bytes({}))), "--allow-origin", "not an origin")
        self.assertEqual(r.returncode, 2, r.stderr)

    def test_the_record_holds_the_digest_of_the_input_and_nothing_crosses_to_d_or_k(self):
        path = self.mitm(grpc_flow())
        _, _, record = self.imported("mitmproxy", path)
        self.assertEqual(record["input_sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
        outside = [p for side in (self.t.d, self.t.k) for p in side.rglob("*") if p.is_file()]
        self.assertEqual(outside, [])


if __name__ == "__main__":
    unittest.main()
