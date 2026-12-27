import json
import os
import sqlite3
from http.server import BaseHTTPRequestHandler, HTTPServer

PAGE = """<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Notes of the team</title>
<h1>Notes of the team</h1>
</html>
"""
TABLE = "CREATE TABLE IF NOT EXISTS entry (number INTEGER PRIMARY KEY AUTOINCREMENT, words TEXT)"

notebook = sqlite3.connect(os.environ["DATA_FILE"], isolation_level=None)
notebook.row_factory = sqlite3.Row


def entries():
    rows = notebook.execute("SELECT number AS id, words AS text FROM entry ORDER BY number")
    return 200, {"notes": list(map(dict, rows))}


def write(words):
    cursor = notebook.execute("INSERT INTO entry (words) VALUES (?)", (words,))
    return 201, {"id": cursor.lastrowid, "text": words}


def erase(number):
    erased = notebook.execute("DELETE FROM entry WHERE number = ?", (number,)).rowcount
    return (200, {"deleted": int(number)}) if erased else (404, {"error": "no note has this id"})


def count():
    [total] = notebook.execute("SELECT count(*) FROM entry").fetchone()
    return 200, {"count": total}


def absent():
    return 404, {"error": "nothing is at this address"}


READS = {"/api/notes": entries, "/api/count": count}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        status, value = READS.get(self.path, absent)()
        page = (200, PAGE, "text/html")
        self.reply(*page if self.path == "/" else (status, json.dumps(value), "application/json"))

    def do_POST(self):
        size = int(self.headers["content-length"])
        words = json.loads(self.rfile.read(size)).get("text", "").strip()
        status, value = write(words) if words else (400, {"error": "a note needs a text"})
        self.reply(status, json.dumps(value), "application/json")

    def do_DELETE(self):
        status, value = erase(self.path.rpartition("/")[2])
        self.reply(status, json.dumps(value), "application/json")

    def reply(self, status, text, kind):
        body = text.encode()
        self.send_response(status)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


notebook.execute(TABLE)
HTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler).serve_forever()
