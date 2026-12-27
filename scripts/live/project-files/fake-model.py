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


def tool_names(request):
    tools = request.get("tools", [])
    return [t.get("name") or t.get("function", {}).get("name") for t in tools]


def codex_item(request, answered):
    tool = next((t for t in CODEX_ARGUMENTS if t in tool_names(request)), None)
    if answered or tool is None:
        content = [{"type": "output_text", "text": "done"}]
        return {"type": "message", "id": "m1", "role": "assistant", "content": content}
    arguments = json.dumps(CODEX_ARGUMENTS[tool])
    return {"type": "function_call", "id": "fc_1", "call_id": CALL_ID, "name": tool, "arguments": arguments}


def codex_events(request, answered):
    item = codex_item(request, answered)
    events = {
        "response.created": {"response": {"id": "r1"}},
        "response.output_item.done": {"output_index": 0, "item": item},
        "response.completed": {"response": {"id": "r1", "usage": USAGE}},
    }
    return "".join(
        f"event: {name}\ndata: {json.dumps({'type': name, **fields})}\n\n" for name, fields in events.items()
    )


def pi_events(request, answered):
    if answered or "bash" not in tool_names(request):
        delta, reason = {"content": "done"}, "stop"
    else:
        function = {"name": "bash", "arguments": json.dumps({"command": COMMAND})}
        delta, reason = {"tool_calls": [{"index": 0, "id": CALL_ID, "type": "function", "function": function}]}, "tool_calls"
    chunks = [({"role": "assistant", **delta}, None), ({}, reason)]
    lines = [
        json.dumps({
            "id": "c1", "object": "chat.completion.chunk", "model": "m",
            "choices": [{"index": 0, "delta": part, "finish_reason": why}],
        })
        for part, why in chunks
    ]
    return "".join(f"data: {line}\n\n" for line in [*lines, "[DONE]"])


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        text = self.rfile.read(int(self.headers.get("content-length", 0)))
        events = {"/v1/responses": codex_events, "/v1/chat/completions": pi_events}.get(self.path.split("?")[0])
        if events is None:
            self.send_error(404)
            return
        answered = CALL_ID.encode() in text
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.wfile.write(events(json.loads(text), answered).encode())
        if answered:
            DONE_FILE.touch()


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
PORT_FILE.write_text(str(server.server_port))
server.serve_forever()
