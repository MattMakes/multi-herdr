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
ARGUMENTS = {
    "CommandLine": sys.argv[3],
    "WaitMsBeforeAsync": 3000,
    "toolSummary": "live check",
}
TOOL_CALL = {"functionCall": {"name": "run_command", "args": ARGUMENTS}}
TEXT = {"text": "done"}
USAGE = {"promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2}


def has_call_result(request):
    return "functionResponse" in json.dumps(request.get("contents", []))


def offers_run_command(request):
    return '"name": "run_command"' in json.dumps(request.get("tools", []))


def choose_part(request):
    wanted = offers_run_command(request) and not has_call_result(request)
    return TOOL_CALL if wanted else TEXT


def reply(part):
    content = {"role": "model", "parts": [part]}
    candidate = {"content": content, "finishReason": "STOP", "index": 0}
    return json.dumps({"candidates": [candidate], "usageMetadata": USAGE})


def framed(path, body):
    stream = "text/event-stream", f"data: {body}\n\n"
    return stream if "stream" in path else ("application/json", body)


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        size = int(self.headers.get("content-length", 0))
        request = json.loads(self.rfile.read(size) or b"{}")
        body = reply(choose_part(request))
        self.send_body(*framed(self.path, body))
        if has_call_result(request):
            DONE_FILE.touch()

    def send_body(self, kind, text):
        body = text.encode()
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
