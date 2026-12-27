"""A fake Anthropic Messages API on localhost that asks for tool calls.

    fake-model.py <port file> <done file> <command>

It writes its port to the port file, and makes the done file when it has
answered the result of its last call. The last call is Bash with the command.
Files beside the port file:

    calls.json   optional: the [tool, input] pairs to ask for before the Bash
                 call. "read the named files" asks for 1 Read for each "- <path>"
                 line of the system prompt
    results.log  the tool results that arrived
    saw-login    made when a request carries a login header
"""

import http.server
import itertools
import json
import pathlib
import sys

PORT_FILE, DONE_FILE = (pathlib.Path(p) for p in sys.argv[1:3])
CALLS_FILE, RESULTS_FILE, LOGIN_FILE = (
    PORT_FILE.with_name(name) for name in ("calls.json", "results.log", "saw-login")
)
LAST_CALL = ["Bash", {"command": sys.argv[3], "description": "live check"}]
FIRST_CALLS = json.loads(CALLS_FILE.read_text()) if CALLS_FILE.exists() else []
READ_NAMED_FILES = "read the named files"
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


def named_files(request):
    system = request.get("system", [])
    blocks = [{"text": system}] if isinstance(system, str) else system
    lines = "\n".join(block.get("text", "") for block in blocks).splitlines()
    return [line[2:] for line in lines if line.startswith("- /")]


def read_call(path):
    return ["Read", {"file_path": path}]


def calls_for(step, request):
    return map(read_call, named_files(request)) if step == READ_NAMED_FILES else [step]


def planned_calls(request):
    steps = [*FIRST_CALLS, LAST_CALL]
    return itertools.chain.from_iterable(calls_for(step, request) for step in steps)


def tool_results(request):
    contents = [message.get("content") for message in request.get("messages", [])]
    blocks = [block for content in contents if isinstance(content, list) for block in content]
    return [block for block in blocks if block.get("type") == "tool_result"]


def next_call(request):
    done = len(tool_results(request))
    return next(itertools.islice(planned_calls(request), done, None), None)


def tool_call(number, call):
    name, arguments = call
    block = {"type": "tool_use", "id": f"toolu_live_{number}", "name": name, "input": {}}
    delta = {"type": "input_json_delta", "partial_json": json.dumps(arguments)}
    return block, delta, "tool_use"


def choose_reply(request):
    tools = [tool.get("name") for tool in request.get("tools", [])]
    call = next_call(request) if "Bash" in tools else None
    return tool_call(len(tool_results(request)), call) if call else TEXT


def note_results(request):
    results = tool_results(request)
    if results:
        RESULTS_FILE.write_text(json.dumps(results))


def note_end(request):
    if next_call(request) is None:
        DONE_FILE.touch()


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
        if self.headers.get("authorization") or self.headers.get("x-api-key"):
            LOGIN_FILE.touch()
        body = self.rfile.read(int(self.headers.get("content-length", 0)))
        known = self.path.split("?")[0].endswith("/messages")
        self.answer(json.loads(body)) if known else self.send_error(404)

    def answer(self, request):
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.wfile.write(as_stream(events(request.get("model"), choose_reply(request))))
        note_results(request)
        note_end(request)


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
