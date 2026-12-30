"""A fake Responses API on localhost for all worlds of 1 run.

    fake_model.py <port file>

The first part of the request path names the world, a folder beside the port
file. Files of a world:

    calls.json    optional: the shell commands to ask for, 1 in each reply
    requests.log  1 line for each request, with its tool results and hook texts

After the last command it answers with the text "FAKE MODEL ANSWER".
"""

import http.server
import json
import pathlib
import sys

PORT_FILE = pathlib.Path(sys.argv[1])
ANSWER = {
    "type": "message",
    "id": "m1",
    "role": "assistant",
    "content": [{"type": "output_text", "text": "FAKE MODEL ANSWER"}],
}
USAGE = {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2}


def shell_call(number, command):
    return {
        "type": "function_call",
        "id": f"fc_{number}",
        "call_id": f"call_{number}",
        "name": "exec_command",
        "arguments": json.dumps({"cmd": command}),
    }


def tool_results(request):
    return [item["output"] for item in request["input"] if item["type"] == "function_call_output"]


def hook_texts(request):
    contents = [item["content"] for item in request["input"] if item["type"] == "message"]
    texts = [part.get("text", "") for content in contents for part in content]
    return [text for text in texts if text.startswith("<hook_prompt")]


def choose_reply(world, request):
    results = tool_results(request)
    with (world / "requests.log").open("a") as log:
        print(json.dumps({"results": results, "hooks": hook_texts(request)}), file=log)
    calls_file = world / "calls.json"
    calls = json.loads(calls_file.read_text()) if calls_file.exists() else []
    done = len(results)
    return shell_call(done, calls[done]) if done < len(calls) else ANSWER


class FakeModel(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))))
        reply = choose_reply(PORT_FILE.parent / self.path.split("/")[1], request)
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.send_event("response.created", response={"id": "r1"})
        self.send_event("response.output_item.done", output_index=0, item=reply)
        self.send_event("response.completed", response={"id": "r1", "usage": USAGE})

    def do_GET(self):
        self.send_response(404)
        self.end_headers()

    def send_event(self, name, **fields):
        data = json.dumps({"type": name, **fields})
        self.wfile.write(f"event: {name}\ndata: {data}\n\n".encode())

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FakeModel)
PORT_FILE.write_text(f"{server.server_port}\n")
server.serve_forever()
