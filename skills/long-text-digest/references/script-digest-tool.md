# Script: digest_tool.py

One Python 3.10+ program, standard library only. It works in the current folder, which must be the research folder. It writes only under `digest-notes/`.

| Command | Effect |
| --- | --- |
| `obtain @digest-notes/request.txt` | Checks the settings, picks the label, retrieves the text, checks it, prints count and mode |
| `whole <label>` | Prints the full text. Mode 1 only |
| `part <label> <n>` | Prints part `n`, counted from 1. Modes 2 and 3 |
| `split <label>` | Saves each part as `digest-notes/<label>-text-<nn>.txt` for helpers. Mode 3, 40 parts or fewer |
| `check <label>` | Lists the parts that have no saved notes |
| `finish <label>` | Confirms that this run wrote `digests/<label>.md` |

The request file holds one argument per line. Accepted lines are `--source=<address or path>`, `--label=<label>`, `--replace`, `--window-size=<n>`, `--overlap=<n>`, `--tier1-threshold=<n>` and `--tier2-threshold=<n>`.

The program exits with 0 when the command worked, 1 when a problem stopped it, 2 when the arguments are malformed, and 3 when an existing run or digest holds the label.

## Program

```python
import argparse
import datetime
import http.client
import ipaddress
import json
import pathlib
import re
import shutil
import socket
import ssl
import subprocess
import sys
import threading
import unicodedata
import urllib.parse

RESULTS = pathlib.Path("digests")
NOTES = pathlib.Path("digest-notes")
DEFAULTS = {
    "window_size": 6000,
    "overlap": 500,
    "tier1_threshold": 8000,
    "tier2_threshold": 60000,
}
MAX_REDIRECTS = 5
MAX_SECONDS = 60
MAX_BYTES = 25_000_000
MAX_HELPERS = 40
README_NAMES = ("README.md", "readme.md", "README.rst", "README")
NAT64 = ipaddress.ip_network("64:ff9b::/96")
TUNNELS = [ipaddress.ip_network(n) for n in ("2002::/16", "2001::/32")]


class Stop(Exception):
    def __init__(self, message, code=1):
        super().__init__(message)
        self.code = code


class BadStatus(Stop):
    def __init__(self, status, url):
        super().__init__(f"download failed: HTTP status {status} from {url}")
        self.status = status


def flag(name):
    return "--" + name.replace("_", "-")


def read_settings(args):
    settings = {}
    for name, default in DEFAULTS.items():
        given = getattr(args, name)
        if given is None:
            settings[name] = default
            continue
        if not re.fullmatch(r"[0-9]{1,12}", given):
            raise Stop(f"{flag(name)} must be a whole number, zero or higher; got {given!r}")
        settings[name] = int(given)
        if settings[name] == 0 and name != "overlap":
            raise Stop(f"{flag(name)} must be greater than zero")
    if settings["window_size"] <= settings["overlap"]:
        raise Stop(
            f"--window-size ({settings['window_size']}) must be greater than "
            f"--overlap ({settings['overlap']})"
        )
    if settings["tier1_threshold"] >= settings["tier2_threshold"]:
        raise Stop(
            f"--tier1-threshold ({settings['tier1_threshold']}) must be less than "
            f"--tier2-threshold ({settings['tier2_threshold']})"
        )
    return settings


def is_address(source):
    return re.match(r"[A-Za-z][A-Za-z0-9+.-]*://", source) is not None


def split_address(url):
    try:
        parts = urllib.parse.urlsplit(url)
        port = parts.port or 443
        host = (parts.hostname or "").encode("idna").decode("ascii")
    except ValueError as error:
        raise Stop(f"the address is not valid: {error}")
    if parts.scheme != "https":
        raise Stop(f"address refused: only HTTPS is accepted, got {parts.scheme}")
    if not host:
        raise Stop("address refused: it names no host")
    if parts.username is not None or parts.password is not None:
        raise Stop("address refused: it contains login data")
    return parts, host, port


def make_label(source):
    if is_address(source):
        parts, host, _ = split_address(source)
        last = urllib.parse.unquote(parts.path.rstrip("/").rsplit("/", 1)[-1])
        name = pathlib.PurePosixPath(last).stem
        if not re.search(r"[A-Za-z]", name):
            name = host.removeprefix("www.")
    else:
        name = pathlib.Path(source).stem
    plain = unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode("ascii")
    words = re.findall(r"[a-z0-9]+", plain.lower())[:5]
    return "-".join(word[:30] for word in words) or "document"


def is_public(address):
    ip = ipaddress.ip_address(address)
    if ip.version == 6:
        if any(ip in network for network in TUNNELS):
            return False
        if ip in NAT64:
            ip = ipaddress.IPv4Address(int(ip) & 0xFFFFFFFF)
    return ip.is_global and not ip.is_multicast


def resolve(host, port):
    found = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
    addresses = [entry[4][0] for entry in found]
    for address in addresses:
        if not is_public(address):
            raise Stop(f"address refused: {host} leads to {address}, which is not a public host")
    return addresses


def connect(addresses, port):
    failure = OSError("no address found")
    for address in addresses:
        try:
            return socket.create_connection((address, port), timeout=MAX_SECONDS)
        except OSError as error:
            failure = error
    raise failure


def read_body(response):
    encoding = response.getheader("Content-Encoding", "identity").lower()
    if encoding != "identity":
        raise Stop(f"download failed: the server sent {encoding} data that was not requested")
    body = bytearray()
    while chunk := response.read(65536):
        body += chunk
        if len(body) > MAX_BYTES:
            raise Stop("download stopped: the size limit of 25 MB was passed")
    if response.length:
        raise Stop("download failed: the server closed the connection too early")
    return bytes(body)


def exchange(host, addresses, port, target):
    raw = connect(addresses, port)
    connection = http.client.HTTPSConnection(host, port, timeout=MAX_SECONDS)
    try:
        connection.sock = raw
        connection.sock = ssl.create_default_context().wrap_socket(raw, server_hostname=host)
        headers = {
            "User-Agent": "long-text-digest",
            "Accept-Encoding": "identity",
            "Connection": "close",
        }
        connection.request("GET", target, headers=headers)
        response = connection.getresponse()
        body = read_body(response) if response.status == 200 else b""
        return response.status, response.getheader("Location"), body
    finally:
        connection.close()


def fetch(url):
    for _ in range(MAX_REDIRECTS + 1):
        parts, host, port = split_address(url)
        target = urllib.parse.quote(parts.path or "/", safe="%/:@!$&'()*+,;=~")
        if parts.query:
            target += "?" + urllib.parse.quote(parts.query, safe="%/?:@!$&'()*+,;=~")
        status, location, body = exchange(host, resolve(host, port), port, target)
        if status == 200:
            return body
        if status not in (301, 302, 303, 307, 308) or not location:
            raise BadStatus(status, url)
        url = urllib.parse.urljoin(url, location)
    raise Stop(f"download stopped: more than {MAX_REDIRECTS} redirects")


def repository(url):
    parts, host, _ = split_address(url)
    if host not in ("github.com", "www.github.com"):
        return None
    match = re.fullmatch(r"/([A-Za-z0-9-]+)/([A-Za-z0-9._-]+)/?", parts.path)
    if not match or match[2] in (".", ".."):
        return None
    return match[1], match[2].removesuffix(".git")


def fetch_document(url):
    repo = repository(url)
    if repo is None:
        return fetch(url), url
    for branch in ("main", "master"):
        for name in README_NAMES:
            address = f"https://raw.githubusercontent.com/{repo[0]}/{repo[1]}/{branch}/{name}"
            try:
                return fetch(address), address
            except BadStatus as error:
                if error.status != 404:
                    raise
    raise Stop(
        "no readme was found on the branches main and master; "
        "ask which address holds the text"
    )


def download(url):
    outcome = {}

    def work():
        try:
            outcome["value"] = fetch_document(url)
        except Stop as error:
            outcome["error"] = error
        except (OSError, http.client.HTTPException, ValueError) as error:
            outcome["error"] = Stop(f"download failed: {error or type(error).__name__}")

    worker = threading.Thread(target=work, daemon=True)
    worker.start()
    worker.join(MAX_SECONDS)
    if not outcome:
        raise Stop(f"download stopped: the time limit of {MAX_SECONDS} seconds was passed")
    if "error" in outcome:
        raise outcome["error"]
    return outcome["value"]


def read_local(source):
    path = pathlib.Path(source).expanduser()
    if not path.is_file():
        raise Stop(f"no such file: {source}")
    try:
        return path.read_bytes(), str(path)
    except OSError as error:
        raise Stop(f"the file cannot be read: {error}")


def extract_pdf(path):
    program = shutil.which("pdftotext")
    if program is None:
        raise Stop(
            "the document is a PDF and the program pdftotext is not installed; "
            "a text version of the document can be used instead"
        )
    try:
        result = subprocess.run(
            [program, "-enc", "UTF-8", str(path.resolve()), "-"],
            capture_output=True,
            timeout=120,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise Stop(f"pdftotext failed: {error}")
    if result.returncode != 0:
        detail = result.stderr.decode("utf-8", "replace").strip()[:200]
        raise Stop(f"pdftotext failed: {detail}")
    return result.stdout


def check_content(saved_size, data):
    if saved_size < 50:
        raise Stop(f"the document is empty or was not retrieved ({saved_size} bytes)")
    loose = data.decode("utf-8", "ignore")
    readable = sum(1 for char in loose if char.isprintable() and not char.isspace())
    if saved_size > 1024 and readable < 100:
        raise Stop("the content looks binary, or its text was not extracted")
    if len(data) < 50:
        raise Stop(f"the document is empty or was not retrieved ({len(data)} bytes of text)")
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError as error:
        raise Stop(f"encoding problem: the text is not valid UTF-8 at byte {error.start}")


def ranges(count, window, overlap):
    found = []
    start = 0
    while True:
        end = min(start + window, count)
        found.append((start, end))
        if end == count:
            return found
        start += window - overlap


def pick_mode(count, lower, upper):
    if count < lower:
        return 1
    return 3 if count > upper else 2


def run_file(label):
    return NOTES / f"{label}-run.json"


def text_file(label):
    return NOTES / f"{label}-text.txt"


def notes_file(label, number):
    return NOTES / f"{label}-notes-{number:02d}.md"


def refuse_used_label(label):
    digest = RESULTS / f"{label}.md"
    if digest.exists():
        raise Stop(f"LABEL IN USE: {digest} exists; replace it, or choose another label", 3)
    if run_file(label).exists():
        raise Stop(
            f"LABEL IN USE: an unfinished run named {label} exists; "
            "continue it, replace it, or choose another label",
            3,
        )


def clear_old_parts(label):
    pattern = re.compile(re.escape(label) + r"-(notes-[0-9]+\.md|text-[0-9]+\.txt)")
    for path in NOTES.iterdir():
        if pattern.fullmatch(path.name):
            path.unlink()


def obtain(args):
    settings = read_settings(args)
    print("settings: " + ", ".join(f"{flag(k)} {v}" for k, v in settings.items()), flush=True)
    source = args.source
    if not source:
        raise Stop("the request names no --source")
    label = args.label or make_label(source)
    if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+){0,4}", label) or len(label) > 160:
        raise Stop("--label takes one to five words of a-z and 0-9, joined by hyphens")
    print(f"label: {label}", flush=True)
    if not args.replace:
        refuse_used_label(label)

    data, origin = download(source) if is_address(source) else read_local(source)
    NOTES.mkdir(exist_ok=True)
    saved_size = len(data)
    if b"%PDF-" in data[:1024]:
        pdf = NOTES / f"{label}-source.pdf"
        pdf.write_bytes(data)
        data = extract_pdf(pdf)
    text = check_content(saved_size, data)

    clear_old_parts(label)
    text_file(label).write_bytes(data)
    count = len(text)
    mode = pick_mode(count, settings["tier1_threshold"], settings["tier2_threshold"])
    parts = 1
    if mode > 1:
        parts = len(ranges(count, settings["window_size"], settings["overlap"]))
    run = {
        "label": label,
        "origin": origin,
        "date": datetime.date.today().isoformat(),
        "count": count,
        "mode": mode,
        "parts": parts,
        **settings,
    }
    run_file(label).write_text(json.dumps(run, indent=2), encoding="utf-8")
    print(f"origin: {origin}\ndate: {run['date']}\ncharacters: {count}\nmode: {mode}\nparts: {parts}")
    if mode == 3 and parts > MAX_HELPERS:
        overlap = settings["overlap"]
        larger = -(-(count - overlap) // MAX_HELPERS) + overlap
        print(f"too many parts for helpers; --window-size {larger} gives {MAX_HELPERS} or fewer")


def load(label):
    if not re.fullmatch(r"[a-z0-9-]+", label) or not run_file(label).is_file():
        raise Stop(f"no run named {label}; use obtain first")
    return json.loads(run_file(label).read_text(encoding="utf-8"))


def run_ranges(run):
    if run["mode"] == 1:
        return [(0, run["count"])]
    return ranges(run["count"], run["window_size"], run["overlap"])


def load_text(label):
    return text_file(label).read_bytes().decode("utf-8")


def show(text, heading):
    print(heading, file=sys.stderr, flush=True)
    sys.stdout.buffer.write(text.encode("utf-8"))
    sys.stdout.buffer.flush()


def whole(args):
    run = load(args.label)
    if run["mode"] != 1:
        raise Stop(f"this run is in mode {run['mode']}; read it with the part command")
    show(load_text(args.label), f"full text, {run['count']} characters")


def part(args):
    run = load(args.label)
    if run["mode"] == 1:
        raise Stop("this run is in mode 1; read it with the whole command")
    found = run_ranges(run)
    if not 1 <= args.number <= len(found):
        raise Stop(f"part {args.number} does not exist; the text has {len(found)} parts")
    start, end = found[args.number - 1]
    heading = f"part {args.number} of {len(found)}, characters {start} to {end}"
    show(load_text(args.label)[start:end], heading)


def split(args):
    run = load(args.label)
    found = run_ranges(run)
    if run["mode"] != 3 or len(found) > MAX_HELPERS:
        raise Stop(f"split is only for mode 3 with at most {MAX_HELPERS} parts")
    text = load_text(args.label)
    for number, (start, end) in enumerate(found, 1):
        path = NOTES / f"{args.label}-text-{number:02d}.txt"
        path.write_bytes(text[start:end].encode("utf-8"))
        print(f"{path} characters {start} to {end}")


def has_notes(label, number):
    path = notes_file(label, number)
    return path.is_file() and path.read_bytes().strip() != b""


def check(args):
    found = run_ranges(load(args.label))
    missing = [n for n in range(1, len(found) + 1) if not has_notes(args.label, n)]
    print(f"notes saved for {len(found) - len(missing)} of {len(found)} parts")
    for number in missing:
        start, end = found[number - 1]
        print(f"missing: part {number}, characters {start} to {end}")
    if len(missing) == len(found):
        raise Stop("no part has notes; do not write a digest")


def finish(args):
    load(args.label)
    digest = RESULTS / f"{args.label}.md"
    if not digest.is_file() or not digest.read_bytes().strip():
        raise Stop(f"FAILED: {digest} is absent or empty")
    if digest.stat().st_mtime_ns < run_file(args.label).stat().st_mtime_ns:
        raise Stop(f"FAILED: {digest} is from an earlier run; this run wrote no digest")
    print(f"digest present: {digest}")


def parse(argv):
    parser = argparse.ArgumentParser(fromfile_prefix_chars="@", allow_abbrev=False)
    commands = parser.add_subparsers(dest="command", required=True)
    first = commands.add_parser("obtain", allow_abbrev=False)
    first.add_argument("--source")
    first.add_argument("--label")
    first.add_argument("--replace", action="store_true")
    for name in DEFAULTS:
        first.add_argument(flag(name))
    first.set_defaults(action=obtain)
    for action in (whole, part, split, check, finish):
        command = commands.add_parser(action.__name__)
        command.add_argument("label")
        if action is part:
            command.add_argument("number", type=int)
        command.set_defaults(action=action)
    return parser.parse_args(argv)


def main(argv):
    args = parse(argv)
    try:
        args.action(args)
    except Stop as error:
        print(f"error: {error}", file=sys.stderr)
        return error.code
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

## Test

Save this block as `test_digest_tool.py` next to `digest_tool.py` and run it with `python3`. It needs no network.

```python
import contextlib
import io
import os
import pathlib
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

import digest_tool as tool

SCRIPT = pathlib.Path(tool.__file__).resolve()
PUBLIC = [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("93.184.215.14", 443))]
REAL_LOOKUP = socket.getaddrinfo


def lookup(host, port, **kwargs):
    if host[0].isdigit():
        return REAL_LOOKUP(host, port, **kwargs)
    return PUBLIC


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(folder.name)
        os.mkdir("digest-notes")

    def request(self, *lines):
        path = pathlib.Path("digest-notes/request.txt")
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")

    def cli(self, *argv):
        return subprocess.run([sys.executable, str(SCRIPT), *argv], capture_output=True)

    def obtain_file(self, name, text, *lines):
        pathlib.Path(name).write_bytes(text.encode("utf-8"))
        self.request(f"--source={name}", *lines)
        return self.cli("obtain", "@digest-notes/request.txt")

    def obtain_web(self, url, answers, *lines):
        self.request(f"--source={url}", *lines)
        seen = []

        def exchange(host, addresses, port, target):
            seen.append((host, target))
            answer = answers(host, target) if callable(answers) else answers.pop(0)
            return answer

        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(tool, "exchange", exchange), mock.patch.object(
            tool.socket, "getaddrinfo", lookup
        ), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = tool.main(["obtain", "@digest-notes/request.txt"])
        return code, out.getvalue() + err.getvalue(), seen

    def saved(self):
        return sorted(p.name for p in pathlib.Path("digest-notes").iterdir())

    def test_t1_short_text_is_mode_1(self):
        text = "tidal pool " * 290 + "0123456789"
        result = self.obtain_file("Tidal Pools.txt", text)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"characters: 3200\nmode: 1", result.stdout)
        self.assertIn(b"label: tidal-pools\n", result.stdout)
        self.assertEqual(self.cli("whole", "tidal-pools").stdout.decode(), text)
        self.assertEqual(self.cli("part", "tidal-pools", "1").returncode, 1)
        self.assertEqual(pathlib.Path("Tidal Pools.txt").read_text(), text)

    def test_t2_medium_text_has_overlapping_parts(self):
        text = "".join(chr(97 + i * 7 % 26) for i in range(20000))
        self.assertIn(b"mode: 2\nparts: 4", self.obtain_file("bridge.txt", text).stdout)
        for number, start in enumerate((0, 5500, 11000, 16500), 1):
            shown = self.cli("part", "bridge", str(number))
            self.assertEqual(shown.stdout.decode(), text[start : start + 6000])
            self.assertIn(f"characters {start} to".encode(), shown.stderr)
        self.assertEqual(self.cli("whole", "bridge").returncode, 1)
        self.assertEqual(self.cli("part", "bridge", "5").returncode, 1)

    def test_t3_counts_at_and_beside_the_limits(self):
        for count, mode in ((7999, 1), (8000, 2), (60000, 2), (60001, 3)):
            result = self.obtain_file(f"n{count}.txt", "a" * count)
            self.assertIn(f"mode: {mode}\n".encode(), result.stdout)

    def test_t4_multibyte_text(self):
        result = self.obtain_file("euro.txt", "\u20ac" * 9000)
        self.assertIn(b"characters: 9000\nmode: 2\nparts: 2", result.stdout)
        sizes = [len(self.cli("part", "euro", n).stdout.decode()) for n in "12"]
        self.assertEqual(sizes, [6000, 3500])

    def test_t5_t8_long_text_splits_and_reports_a_missing_part(self):
        result = self.obtain_file("thesis.txt", "g" * 100000)
        self.assertIn(b"mode: 3\nparts: 19", result.stdout)
        self.assertEqual(len(self.cli("split", "thesis").stdout.splitlines()), 19)
        self.assertEqual(self.cli("check", "thesis").returncode, 1)
        for number in range(1, 20):
            notes = "" if number == 7 else "claim"
            pathlib.Path(f"digest-notes/thesis-notes-{number:02d}.md").write_text(notes)
        checked = self.cli("check", "thesis")
        self.assertEqual(checked.returncode, 0)
        self.assertIn(b"18 of 19", checked.stdout)
        self.assertIn(b"missing: part 7, characters 33000 to 39000", checked.stdout)

    def test_t6_very_long_text_gets_a_larger_part_length(self):
        text = "b" * 300000
        result = self.obtain_file("book.txt", text)
        self.assertIn(b"parts: 55", result.stdout)
        self.assertIn(b"--window-size 7988", result.stdout)
        self.assertEqual(self.cli("split", "book").returncode, 1)
        again = self.obtain_file("book.txt", text, "--window-size=7988", "--replace")
        self.assertIn(b"parts: 40", again.stdout)
        self.assertEqual(len(self.cli("split", "book").stdout.splitlines()), 40)

    def test_a_text_of_more_than_20_parts_splits_for_helpers(self):
        result = self.obtain_file("atlas.txt", "h" * 130000)
        self.assertIn(b"mode: 3\nparts: 24", result.stdout)
        self.assertNotIn(b"too many parts", result.stdout)
        self.assertEqual(len(self.cli("split", "atlas").stdout.splitlines()), 24)

    def test_t9_settings_are_checked_before_any_download(self):
        cases = [
            (("--window-size=400", "--overlap=500"), ("--window-size", "--overlap")),
            (("--window-size=500",), ("--window-size", "--overlap")),
            (("--tier1-threshold=60000",), ("--tier1-threshold", "--tier2-threshold")),
            (("--overlap=-1",), ("--overlap",)),
            (("--window-size=0",), ("--window-size",)),
            (("--tier2-threshold=9.5",), ("--tier2-threshold",)),
        ]
        for lines, names in cases:
            code, output, seen = self.obtain_web("https://example.org/a", [], *lines)
            self.assertEqual((code, seen), (1, []))
            for name in names:
                self.assertIn(name, output)
        self.assertEqual(self.saved(), ["request.txt"])

    def test_t10_shell_characters_stay_data(self):
        url = "https://example.org/?a=1;b&c=$(touch pwned)`touch pwned`"
        code, output, seen = self.obtain_web(url, [(200, None, b"word " * 40)])
        self.assertEqual(code, 0, output)
        self.assertEqual(
            seen, [("example.org", "/?a=1;b&c=$(touch%20pwned)%60touch%20pwned%60")]
        )
        self.assertIn("label: example-org\n", output)
        self.assertFalse(pathlib.Path("pwned").exists())

    def test_t11_internal_hosts_are_refused(self):
        redirect = [(302, "https://127.0.0.1/admin", b"")]
        code, output, seen = self.obtain_web("https://example.org/a", redirect)
        self.assertEqual((code, len(seen)), (1, 1))
        self.assertIn("127.0.0.1, which is not a public host", output)
        for address in ("10.0.0.1", "169.254.1.1", "::1", "fe80::1", "64:ff9b::7f00:1",
                        "::ffff:127.0.0.1", "2002:7f00:1::", "224.0.0.1"):
            self.assertFalse(tool.is_public(address), address)
        self.assertTrue(tool.is_public("93.184.215.14"))

    def test_only_https_even_after_a_redirect(self):
        self.assertEqual(self.obtain_web("http://example.org/a", [])[0], 1)
        code, output, _ = self.obtain_web(
            "https://example.org/a", [(301, "http://example.org/b", b"")]
        )
        self.assertEqual(code, 1)
        self.assertIn("only HTTPS", output)

    def test_redirect_limit(self):
        hop = (302, "/next", b"")
        good = (200, None, b"word " * 40)
        self.assertEqual(self.obtain_web("https://example.org/ok", [hop] * 5 + [good])[0], 0)
        code, output, _ = self.obtain_web("https://example.org/no", [hop] * 6)
        self.assertEqual(code, 1)
        self.assertIn("more than 5 redirects", output)

    def test_time_limit(self):
        def slow(host, target):
            time.sleep(1)
            return 200, None, b"word " * 40

        with mock.patch.object(tool, "MAX_SECONDS", 0.1):
            code, output, _ = self.obtain_web("https://example.org/a", slow)
        self.assertEqual(code, 1)
        self.assertIn("time limit", output)

    def test_size_limit(self):
        response = mock.Mock(length=None)
        response.getheader.return_value = "identity"
        response.read.side_effect = io.BytesIO(b"x" * 200).read
        with mock.patch.object(tool, "MAX_BYTES", 100):
            with self.assertRaisesRegex(tool.Stop, "size limit"):
                tool.read_body(response)

    def test_t13_an_earlier_digest_is_kept(self):
        self.obtain_file("tidal.txt", "tidal " * 500)
        os.mkdir("digests")
        digest = pathlib.Path("digests/tidal.md")
        self.assertEqual(self.cli("finish", "tidal").returncode, 1)
        digest.write_text("first")
        self.assertEqual(self.cli("finish", "tidal").returncode, 0)
        again = self.obtain_file("tidal.txt", "tidal " * 500)
        self.assertEqual(again.returncode, 3)
        self.assertEqual(digest.read_text(), "first")
        other = self.obtain_file("tidal.txt", "tidal " * 500, "--label=tidal-two")
        self.assertEqual(other.returncode, 0)
        os.utime(digest, (1, 1))
        self.assertEqual(self.obtain_file("tidal.txt", "new " * 500, "--replace").returncode, 0)
        self.assertIn(b"earlier run", self.cli("finish", "tidal").stderr)

    def test_replace_drops_stale_notes(self):
        self.obtain_file("bridge.txt", "a" * 20000)
        pathlib.Path("digest-notes/bridge-notes-01.md").write_text("old")
        self.assertEqual(self.obtain_file("bridge.txt", "a" * 20000).returncode, 3)
        self.obtain_file("bridge.txt", "a" * 20000, "--replace")
        self.assertIn(b"0 of 4", self.cli("check", "bridge").stdout)

    def test_t14_bad_content_is_refused(self):
        cases = [
            (b"twelve bytes", "empty or was not retrieved"),
            (b"\x00" * 2000, "looks binary"),
            (b"caf\xe9 " * 100, "encoding problem"),
        ]
        for body, reason in cases:
            code, output, _ = self.obtain_web("https://example.org/a", [(200, None, body)])
            self.assertEqual(code, 1)
            self.assertIn(reason, output)
        self.assertEqual(self.saved(), ["request.txt"])

    def test_t15_repository_front_page(self):
        def answers(host, target):
            if target == "/example-owner/example-tool/master/README.md":
                return 200, None, b"readme " * 40
            return 404, None, b""

        url = "https://github.com/example-owner/example-tool"
        code, output, seen = self.obtain_web(url, answers)
        self.assertEqual(code, 0, output)
        self.assertEqual({host for host, _ in seen}, {"raw.githubusercontent.com"})
        self.assertIn("/main/", seen[0][1])
        self.assertIn("label: example-tool\n", output)
        code, output, _ = self.obtain_web(url + "-2", lambda h, t: (404, None, b""))
        self.assertEqual(code, 1)
        self.assertIn("which address", output)
        self.assertIsNone(tool.repository(url + "/blob/main/docs.md"))

    def test_pdf_uses_the_extractor(self):
        pathlib.Path("paper.pdf").write_bytes(b"%PDF-1.4\n" + b"\x00" * 2000)
        self.request("--source=paper.pdf")
        with mock.patch.object(tool.shutil, "which", return_value=None):
            with self.assertRaisesRegex(tool.Stop, "pdftotext is not installed"):
                tool.extract_pdf(pathlib.Path("paper.pdf"))
        for text, code in ((b"finding " * 1250, 0), (b"\x0c\x0c", 1)):
            done = subprocess.CompletedProcess([], 0, text, b"")
            out, err = io.StringIO(), io.StringIO()
            with mock.patch.object(tool.shutil, "which", return_value="pdftotext"), \
                    mock.patch.object(tool.subprocess, "run", return_value=done), \
                    contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                args = tool.parse(["obtain", "@digest-notes/request.txt", "--replace"])
                result = tool.main(["obtain", "@digest-notes/request.txt", "--replace"])
            self.assertTrue(args.replace)
            self.assertEqual(result, code)
            expected = "characters: 10000" if code == 0 else "not extracted"
            self.assertIn(expected, out.getvalue() + err.getvalue())

    def test_labels(self):
        cases = {
            "https://www.example.org/": "example-org",
            "https://example.org/papers/Deep%20Sea_Life.pdf": "deep-sea-life",
            "https://example.org/abs/2301.00001": "example-org",
            "One two THREE four five six.txt": "one-two-three-four-five",
            "\u6d77.txt": "document",
        }
        for source, label in cases.items():
            self.assertEqual(tool.make_label(source), label)


if __name__ == "__main__":
    unittest.main()
```
