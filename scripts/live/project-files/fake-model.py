"""A fake OpenAI API on localhost that asks for 1 shell call.

    fake-model.py <port file> <done file> <command>

It answers Codex (/responses) and pi (/completions). It writes its port to the
port file, and makes the done file when it has answered the result of the call.
"""

import http.server
import json
import pathlib
import sys

PORT_FILE, DONE_FILE = (pathlib.Path(p) for p in sys.argv[1:3])
COMMAND = sys.argv[3]
CALL_ID = "call_1"
USAGE = {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2}
CODEX_ARGUMENTS = {
    "exec_command": {"cmd": COMMAND},
    "shell_command": {"command": COMMAND},
    "shell": {"command": ["bash", "-lc", COMMAND]},
}
CODEX_ANSWER = {
    "type": "message",
    "id": "m1",
    "role": "assistant",
    "content": [{"type": "output_text", "text": "done"}],
}
PI_ANSWER = {"role": "assistant", "content": "done"}
PI_FUNCTION = {"name": "bash", "arguments": json.dumps({"command": COMMAND})}
PI_CALL = {
    "role": "assistant",
    "tool_calls": [
        {"index": 0, "id": CALL_ID, "type": "function", "function": PI_FUNCTION}
    ],
}


def tool_names(request):
    tools = request.get("tools", [])
    return [t.get("name") or t.get("function", {}).get("name") for t in tools]


def codex_call(tool):
    arguments = json.dumps(CODEX_ARGUMENTS[tool])
    call = {"type": "function_call", "id": "fc_1", "call_id": CALL_ID}
    return {**call, "name": tool, "arguments": arguments}


def codex_event(name, **fields):
    return f"event: {name}\ndata: {json.dumps({'type': name, **fields})}\n\n"


def next_codex_item(request, answered):
    offered = [tool for tool in CODEX_ARGUMENTS if tool in tool_names(request)]
    return codex_call(offered[0]) if offered and not answered else CODEX_ANSWER


def codex_events(request, answered):
    item = next_codex_item(request, answered)
    return (
        codex_event("response.created", response={"id": "r1"})
        + codex_event("response.output_item.done", output_index=0, item=item)
        + codex_event("response.completed", response={"id": "r1", "usage": USAGE})
    )


def pi_chunk(delta, reason):
    choice = {"index": 0, "delta": delta, "finish_reason": reason}
    chunk = {"id": "c1", "object": "chat.completion.chunk", "model": "m"}
    return f"data: {json.dumps({**chunk, 'choices': [choice]})}\n\n"


def pi_events(request, answered):
    calls = "bash" in tool_names(request) and not answered
    delta, reason = (PI_CALL, "tool_calls") if calls else (PI_ANSWER, "stop")
    return pi_chunk(delta, None) + pi_chunk({}, reason) + "data: [DONE]\n\n"


EVENTS = {"/v1/responses": codex_events, "/v1/chat/completions": pi_events}


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        text = self.rfile.read(int(self.headers.get("content-length", 0)))
        events = EVENTS.get(self.path.split("?")[0])
        if events is None:
            return self.send_error(404)
        return self.send_events(events, json.loads(text), CALL_ID.encode() in text)

    def send_events(self, events, request, answered):
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.wfile.write(events(request, answered).encode())
        if answered:
            DONE_FILE.touch()


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
