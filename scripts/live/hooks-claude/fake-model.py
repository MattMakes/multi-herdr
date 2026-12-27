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


def reply_events(request):
    tools = [tool.get("name") for tool in request.get("tools", [])]
    asked = CALL_ID in json.dumps(request.get("messages", []))
    if "Bash" in tools and not asked:
        block = {"type": "tool_use", "id": CALL_ID, "name": "Bash", "input": {}}
        call = json.dumps({"command": COMMAND, "description": "live check"})
        delta = {"type": "input_json_delta", "partial_json": call}
        reason = "tool_use"
    else:
        block = {"type": "text", "text": ""}
        delta = {"type": "text_delta", "text": "done"}
        reason = "end_turn"
    message = {
        "id": "msg_live",
        "type": "message",
        "role": "assistant",
        "model": request.get("model"),
        "content": [],
        "stop_reason": None,
        "stop_sequence": None,
        "usage": {"input_tokens": 1, "output_tokens": 1},
    }
    stop = {"stop_reason": reason, "stop_sequence": None}
    return asked, [
        ("message_start", {"message": message}),
        ("content_block_start", {"index": 0, "content_block": block}),
        ("content_block_delta", {"index": 0, "delta": delta}),
        ("content_block_stop", {"index": 0}),
        ("message_delta", {"delta": stop, "usage": {"output_tokens": 1}}),
        ("message_stop", {}),
    ]


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("content-length", 0)))
        if not self.path.split("?")[0].endswith("/messages"):
            self.send_error(404)
            return
        last, events = reply_events(json.loads(body))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for name, data in events:
            line = json.dumps({"type": name, **data})
            self.wfile.write(f"event: {name}\ndata: {line}\n\n".encode())
        if last:
            DONE_FILE.touch()


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
