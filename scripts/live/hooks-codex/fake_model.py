import http.server
import json
import sys


class FakeModel(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        text = {"type": "output_text", "text": "FAKE MODEL ANSWER"}
        message = {"type": "message", "id": "m1", "role": "assistant", "content": [text]}
        usage = {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2}
        self.send_event("response.created", response={"id": "r1"})
        self.send_event("response.output_item.done", output_index=0, item=message)
        self.send_event("response.completed", response={"id": "r1", "usage": usage})

    def do_GET(self):
        self.send_response(404)
        self.end_headers()

    def send_event(self, name, **fields):
        data = json.dumps({"type": name, **fields})
        self.wfile.write(f"event: {name}\ndata: {data}\n\n".encode())

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FakeModel)
with open(sys.argv[1], "w") as port_file:
    port_file.write(f"{server.server_port}\n")
server.serve_forever()
