"""A fake Gemini API on localhost that asks for 1 run_command call.

    fake-model.py <port file> <done file> <command>

It writes its port to the port file, and makes the done file when it has
answered the result of the run_command call.
"""

import http.server
import json
import pathlib
import sys

PORT_FILE, DONE_FILE = (pathlib.Path(p) for p in sys.argv[1:3])
COMMAND = sys.argv[3]


def reply(request):
    names = [
        declared["name"]
        for tool in request.get("tools", [])
        for declared in tool.get("functionDeclarations", [])
    ]
    answered = "functionResponse" in json.dumps(request.get("contents", []))
    part = {"text": "done"}
    if "run_command" in names and not answered:
        arguments = {
            "CommandLine": COMMAND,
            "WaitMsBeforeAsync": 3000,
            "toolSummary": "live check",
        }
        part = {"functionCall": {"name": "run_command", "args": arguments}}
    return answered, {
        "candidates": [
            {
                "content": {"role": "model", "parts": [part]},
                "finishReason": "STOP",
                "index": 0,
            }
        ],
        "usageMetadata": {
            "promptTokenCount": 1,
            "candidatesTokenCount": 1,
            "totalTokenCount": 2,
        },
    }


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        size = int(self.headers.get("content-length", 0))
        last, answer = reply(json.loads(self.rfile.read(size) or b"{}"))
        body = json.dumps(answer).encode()
        kind = "application/json"
        if "stream" in self.path:
            body = b"data: " + body + b"\n\n"
            kind = "text/event-stream"
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        if last:
            DONE_FILE.touch()


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
