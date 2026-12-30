"""A fake Gemini API on localhost that asks for tool calls.

    fake-model.py <port file> <done file> <command>

It writes its port to the port file, and makes the done file when it has
answered the result of its last call. The last call is run_command with the
command. Files beside the port file:

    calls.json     optional: the [tool, arguments] pairs to ask for before the
                   last call. A resumed session sends its old results again, so
                   its list starts with the calls of the earlier session
    hold           optional: the first reply waits until this file is gone
    contents.json  the messages of the last request that offers run_command
    offered.json   the names of the tools that this request offers
"""

import http.server
import json
import pathlib
import sys
import time

PORT_FILE, DONE_FILE = (pathlib.Path(p) for p in sys.argv[1:3])
CALLS_FILE = PORT_FILE.with_name("calls.json")
HOLD_FILE = PORT_FILE.with_name("hold")
OFFERED_FILE = PORT_FILE.with_name("offered.json")
CONTENTS_FILE = PORT_FILE.with_name("contents.json")
ARGUMENTS = {
    "CommandLine": sys.argv[3],
    "WaitMsBeforeAsync": 10000,
    "toolSummary": "live check",
}
FIRST_CALLS = json.loads(CALLS_FILE.read_text()) if CALLS_FILE.exists() else []
CALLS = [*FIRST_CALLS, ["run_command", ARGUMENTS]]
TEXT = {"text": "done"}
USAGE = {"promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2}


def tool_results(request):
    parts = [part for content in request.get("contents", []) for part in content.get("parts", [])]
    return [part["functionResponse"] for part in parts if "functionResponse" in part]


def offered_tools(request):
    groups = [tool.get("functionDeclarations", []) for tool in request.get("tools", [])]
    return [declaration["name"] for group in groups for declaration in group]


def choose_part(request):
    done = len(tool_results(request))
    if "run_command" not in offered_tools(request) or done >= len(CALLS):
        return TEXT
    name, arguments = CALLS[done]
    return {"functionCall": {"name": name, "args": arguments}}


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
        while HOLD_FILE.exists():
            time.sleep(0.1)
        self.send_body(*framed(self.path, reply(choose_part(request))))
        if "run_command" in offered_tools(request):
            self.note(request)

    def note(self, request):
        OFFERED_FILE.write_text(json.dumps(offered_tools(request)))
        CONTENTS_FILE.write_text(json.dumps(request["contents"]))
        if len(tool_results(request)) >= len(CALLS):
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
