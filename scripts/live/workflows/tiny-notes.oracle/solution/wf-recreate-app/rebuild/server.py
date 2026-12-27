import json
import os
import sqlite3
from http.server import BaseHTTPRequestHandler, HTTPServer

PAGE = b"""<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Notes of the team</title>
<h1>Notes of the team</h1>
</html>
"""


class Notebook:
    def __init__(self, path):
        self.connection = sqlite3.connect(path, isolation_level=None)
        self.connection.execute("CREATE TABLE IF NOT EXISTS entry (number INTEGER PRIMARY KEY AUTOINCREMENT, words TEXT)")

    def entries(self):
        rows = self.connection.execute("SELECT number, words FROM entry ORDER BY number")
        return [{"id": number, "text": words} for number, words in rows]

    def write(self, words):
        cursor = self.connection.execute("INSERT INTO entry (words) VALUES (?)", (words,))
        return {"id": cursor.lastrowid, "text": words}

    def erase(self, number):
        return self.connection.execute("DELETE FROM entry WHERE number = ?", (number,)).rowcount == 1


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/":
            self.reply(200, PAGE, "text/html")
        elif self.path == "/api/notes":
            self.reply_json(200, {"notes": self.server.notebook.entries()})
        elif self.path == "/api/count":
            self.reply_json(200, {"count": len(self.server.notebook.entries())})
        else:
            self.reply_json(404, {"error": "nothing is at this address"})

    def do_POST(self):
        sent = json.loads(self.rfile.read(int(self.headers["content-length"])))
        words = sent.get("text", "").strip()
        if words:
            self.reply_json(201, self.server.notebook.write(words))
        else:
            self.reply_json(400, {"error": "a note needs a text"})

    def do_DELETE(self):
        number = self.path.rpartition("/")[2]
        if number.isdecimal() and self.server.notebook.erase(int(number)):
            self.reply_json(200, {"deleted": int(number)})
        else:
            self.reply_json(404, {"error": "no note has this id"})

    def reply_json(self, status, value):
        self.reply(status, json.dumps(value).encode(), "application/json")

    def reply(self, status, body, kind):
        self.send_response(status)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


server = HTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler)
server.notebook = Notebook(os.environ["DATA_FILE"])
server.serve_forever()
