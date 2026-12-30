"""A fake OpenAI chat API on localhost that asks pi for tool calls.

    fake-model.py <port file> <done file> <command>

It writes its port to the port file, and makes the done file when it has
answered the result of its last call. The last call is bash with the command.
Files beside the port file:

    calls.json   optional: the [tool, input] pairs to ask for before the bash call
    results.log  1 line for each request, with its messages after the first call
"""

import http.server
import json
import pathlib
import sys

PORT_FILE, DONE_FILE = (pathlib.Path(p) for p in sys.argv[1:3])
CALLS_FILE = PORT_FILE.with_name("calls.json")
RESULTS_LOG = PORT_FILE.with_name("results.log").open("w")
FIRST_CALLS = json.loads(CALLS_FILE.read_text()) if CALLS_FILE.exists() else []
CALLS = [*FIRST_CALLS, ["bash", {"command": sys.argv[3]}]]
ANSWER = {"role": "assistant", "content": "done"}


def tool_call(number):
    name, arguments = CALLS[number]
    function = {"name": name, "arguments": json.dumps(arguments)}
    call = {"index": 0, "id": f"call_live_{number}", "type": "function", "function": function}
    return {"role": "assistant", "tool_calls": [call]}


def messages_after_the_first_call(request):
    messages = request.get("messages", [])
    calls = (n for n, message in enumerate(messages) if message.get("tool_calls"))
    return messages[next(calls, len(messages)) :]


def chunk(delta, reason):
    choice = {"index": 0, "delta": delta, "finish_reason": reason}
    head = {"id": "c1", "object": "chat.completion.chunk", "created": 1, "model": "m"}
    return f"data: {json.dumps({**head, 'choices': [choice]})}\n\n"


def reply(results):
    delta, reason = (tool_call(results), "tool_calls") if results < len(CALLS) else (ANSWER, "stop")
    return chunk(delta, None) + chunk({}, reason) + "data: [DONE]\n\n"


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        size = int(self.headers.get("content-length", 0))
        self.answer(messages_after_the_first_call(json.loads(self.rfile.read(size))))

    def answer(self, messages):
        results = sum(message.get("role") == "tool" for message in messages)
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.wfile.write(reply(results).encode())
        print(json.dumps(messages), file=RESULTS_LOG, flush=True)
        if results >= len(CALLS):
            DONE_FILE.touch()


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
