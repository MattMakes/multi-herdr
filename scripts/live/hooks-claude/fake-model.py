"""A fake Anthropic Messages API on localhost that asks for 1 Bash call.

    fake-model.py <port file> <done file> <command>

It writes its port to the port file, and makes the done file when it has
answered the result of the Bash call.
"""

import http.server
import json
import pathlib
import sys

PORT_FILE, DONE_FILE = (pathlib.Path(p) for p in sys.argv[1:3])
COMMAND = sys.argv[3]
CALL_ID = "toolu_live"
TOOL_CALL = (
    {"type": "tool_use", "id": CALL_ID, "name": "Bash", "input": {}},
    {
        "type": "input_json_delta",
        "partial_json": json.dumps({"command": COMMAND, "description": "live check"}),
    },
    "tool_use",
)
TEXT = ({"type": "text", "text": ""}, {"type": "text_delta", "text": "done"}, "end_turn")


def message_start(model):
    return {
        "id": "msg_live",
        "type": "message",
        "role": "assistant",
        "model": model,
        "content": [],
        "stop_reason": None,
        "stop_sequence": None,
        "usage": {"input_tokens": 1, "output_tokens": 1},
    }


def events(model, reply):
    block, delta, reason = reply
    stop = {"stop_reason": reason, "stop_sequence": None}
    return {
        "message_start": {"message": message_start(model)},
        "content_block_start": {"index": 0, "content_block": block},
        "content_block_delta": {"index": 0, "delta": delta},
        "content_block_stop": {"index": 0},
        "message_delta": {"delta": stop, "usage": {"output_tokens": 1}},
        "message_stop": {},
    }


def has_call_result(request):
    return CALL_ID in json.dumps(request.get("messages", []))


def choose_reply(request):
    tools = [tool.get("name") for tool in request.get("tools", [])]
    return TOOL_CALL if "Bash" in tools and not has_call_result(request) else TEXT


def as_stream(named):
    return "".join(
        f"event: {name}\ndata: {json.dumps({'type': name, **data})}\n\n"
        for name, data in named.items()
    ).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("content-length", 0)))
        known = self.path.split("?")[0].endswith("/messages")
        self.answer(json.loads(body)) if known else self.send_error(404)

    def answer(self, request):
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.wfile.write(as_stream(events(request.get("model"), choose_reply(request))))
        if has_call_result(request):
            DONE_FILE.touch()


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
