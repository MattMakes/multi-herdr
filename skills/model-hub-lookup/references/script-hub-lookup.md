# Script: hub lookup

The only code block here is the program. `SKILL.md` shows how to run it
straight from this file.

```python
import argparse
import http.client
import json
import math
import os
import queue
import re
import secrets
import sys
import threading
import time
import unicodedata
import urllib.error
import urllib.parse
import urllib.request

HOST = "huggingface.co"
BASE = "https://" + HOST
CLIENT_NAME = "hub-lookup/1.0"
KINDS = {
    "dataset": ("datasets", "datasets/"),
    "model": ("models", ""),
    "space": ("spaces", "spaces/"),
}
ATTEMPT_SECONDS = 25
DEFAULT_PAUSE = 1.5
LONGEST_PAUSE = 5.0
MOST_REDIRECTS = 4
FILE_CAP = 1024 * 1024
RECORD_CAP = 32 * 1024 * 1024
CHUNK = 64 * 1024
LIST_DEFAULT, LIST_MOST = 200, 1000
TEXT_DEFAULT, TEXT_MOST = 20000, 60000
HEAVY = (
    ".bin", ".pt", ".pth", ".ckpt", ".h5", ".ot", ".onnx", ".gguf",
    ".safetensors", ".npz", ".npy", ".pkl", ".pickle", ".joblib", ".parquet",
    ".arrow", ".gz", ".tgz", ".tar", ".zip", ".7z",
)
TEXT_APPLICATION = re.compile(
    r"application/(json|jsonl|jsonlines|x-jsonlines|ndjson|x-ndjson|xml|yaml"
    r"|x-yaml|toml|javascript|x-javascript|sql|x-sh|x-python|x-tex"
    r"|[\w.-]+\+(json|xml|yaml))"
)
MEDIA_TYPE = re.compile(r"[\w.+-]+/[\w.+-]+", re.ASCII)
NAME_PART = re.compile(r"[A-Za-z0-9._-]+")
TOKEN = re.compile(r"[A-Za-z0-9._-]+")
TOKEN_SETTINGS = ("HF_TOKEN", "HUGGING_FACE_HUB_TOKEN", "HUGGINGFACE_HUB_TOKEN")
WINDOW_END = re.compile(r";\s*t=(\d+)")
HIDDEN_CONTROLS = {
    code: 0xFFFD
    for code in [*range(32), *range(127, 160)]
    if code not in (9, 10, 13)
}


class Refusal(Exception):
    pass


class KeepRedirect(urllib.request.HTTPRedirectHandler):
    def http_error_302(self, *_):
        return None

    http_error_301 = http_error_303 = http_error_302
    http_error_307 = http_error_308 = http_error_302


def make_opener(*handlers):
    return urllib.request.build_opener(KeepRedirect, *handlers)


OPENER = make_opener()


class Answer:
    def __init__(self, status, headers, body, url):
        self.status = status
        self.headers = headers
        self.body = body
        self.url = url

    def is_from_another_repository(self, *homes):
        path = urllib.parse.urlsplit(self.url).path.casefold() + "/"
        return not any(path.startswith(home.casefold() + "/") for home in homes)


def hub_token():
    setting = token_setting()
    if setting is None:
        raise Refusal(
            "HF_TOKEN is not set, and neither HUGGING_FACE_HUB_TOKEN nor HUGGINGFACE_HUB_TOKEN is set, "
            "so --use-token cannot work. Nothing was sent."
        )
    token = os.environ[setting].strip()
    if not TOKEN.fullmatch(token):
        raise Refusal(f"{setting} holds characters that no hub token has. Nothing was sent.")
    return token


def token_setting():
    return next((name for name in TOKEN_SETTINGS if os.environ.get(name, "").strip()), None)


def without_token(text, token):
    if not token:
        return text
    return re.sub(re.escape(token), "[token removed]", text, flags=re.IGNORECASE)


def reject_controls(label, value):
    if any(unicodedata.category(char) in ("Cc", "Cs") for char in value):
        raise Refusal(f"The {label} holds a control character.")


def reject_dots(label, value):
    if any(part in ("", ".", "..") for part in value.split("/")):
        raise Refusal(f"The {label} has an empty, '.' or '..' part.")


def check_repo(repo):
    reject_controls("repository identifier", repo)
    parts = repo.split("/")
    good = len(parts) <= 2 and all(
        NAME_PART.fullmatch(part) and part not in (".", "..") for part in parts
    )
    if not good:
        raise Refusal("Bad repository identifier. Write it as name or owner/name.")
    return repo


def check_kind(kind):
    if kind not in KINDS:
        raise Refusal(f"Unknown kind {json.dumps(kind)}. Use dataset, model or space.")
    return kind


def check_revision(revision):
    reject_controls("revision", revision)
    reject_dots("revision", revision)
    return revision


def check_location(label, location):
    reject_controls(label, location)
    location = location.lstrip("/")
    if location:
        reject_dots(label, location)
    return location


def check_not_heavy(location):
    name = location.rsplit("/", 1)[-1]
    if name.lower().endswith(HEAVY):
        raise Refusal(
            f"Not read: {json.dumps(name)} has an extension for weights, "
            "archives, serialized objects or binary shards."
        )


def bounded(value, default, most):
    try:
        number = float(default if value is None else value)
    except ValueError:
        return default
    if math.isnan(number):
        return default
    return math.floor(min(max(number, 1), most))


def encode(text):
    return urllib.parse.quote(text, safe="")


def encode_path(location):
    return "/".join(encode(part) for part in location.split("/"))


def split_address(url):
    try:
        parts = urllib.parse.urlsplit(url)
        return parts, parts.hostname or "", parts.port
    except ValueError:
        raise Refusal("The hub gave a redirect address that cannot be parsed.") from None


def check_address(url, route):
    parts, host, port = split_address(url)
    if host != HOST:
        shown = re.sub(r"[^A-Za-z0-9.:-]", "?", host)[:100]
        raise Refusal(f"Redirect refused. It leads to another host: {shown}")
    if parts.scheme != "https" or port not in (None, 443) or "@" in parts.netloc:
        raise Refusal(f"Redirect refused. It is not a plain HTTPS address on {HOST}.")
    segments = urllib.parse.unquote(parts.path).split("/")
    if "." in segments or ".." in segments or not route.match(parts.path):
        raise Refusal("Address refused. It leaves the routes that this lookup may use.")
    if not re.fullmatch(r"[!-~]+", url):
        raise Refusal("Address refused. It holds characters that are not valid in a URL.")


def send(url, token):
    headers = {"User-Agent": CLIENT_NAME, "Accept": "*/*"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(url, headers=headers, method="GET")
    try:
        return OPENER.open(request, timeout=ATTEMPT_SECONDS)
    except urllib.error.HTTPError as answer:
        return answer


def read_capped(response, cap):
    too_large = Refusal(f"Too large. The cap is {cap} bytes, so no content is shown.")
    declared = response.headers.get("Content-Length", "")
    if declared.isdigit() and int(declared) > cap:
        raise too_large
    received = bytearray()
    while chunk := response.read(CHUNK):
        received += chunk
        if len(received) > cap:
            raise too_large
    return bytes(received)


def run_attempt(url, route, accept, cap, token):
    for _ in range(MOST_REDIRECTS + 1):
        response = send(url, token)
        try:
            target = response.headers.get("Location")
            if response.status in (301, 302, 303, 307, 308) and target:
                url = urllib.parse.urljoin(url, target)
                check_address(url, route)
                continue
            body = b""
            if response.status == 200:
                accept(response.headers)
                body = read_capped(response, cap)
            return Answer(response.status, response.headers, body, url)
        finally:
            response.close()
    raise Refusal("The hub redirected too many times.")


def timed_out():
    return Refusal(
        f"No complete answer within {ATTEMPT_SECONDS} seconds. Try again later."
    )


def translate_failure(error):
    if isinstance(error, Refusal):
        return error
    if isinstance(error, TimeoutError) or isinstance(
        getattr(error, "reason", None), TimeoutError
    ):
        return timed_out()
    if isinstance(error, (OSError, http.client.HTTPException)):
        return Refusal("The connection to the hub failed. Check the network.")
    if isinstance(error, ValueError):
        return Refusal("The hub sent a malformed header, so its answer is unusable.")
    return error


def attempt(*work):
    results = queue.Queue()

    def worker():
        try:
            results.put((run_attempt(*work), None))
        except Exception as error:
            results.put((None, translate_failure(error)))

    threading.Thread(target=worker, daemon=True).start()
    try:
        answer, error = results.get(timeout=ATTEMPT_SECONDS)
    except queue.Empty:
        raise timed_out() from None
    if error:
        raise error
    return answer


def seconds_until_allowed(headers):
    window_end = WINDOW_END.search(headers.get("RateLimit", ""))
    try:
        seconds = float(headers.get("Retry-After") or (window_end[1] if window_end else ""))
    except ValueError:
        return None
    return seconds if math.isfinite(seconds) and seconds >= 0 else None


def pause_length(headers):
    seconds = seconds_until_allowed(headers)
    return DEFAULT_PAUSE if seconds is None else min(seconds, LONGEST_PAUSE)


def no_access(status, token):
    if token:
        return Refusal(
            f"The hub gave no access (status {status}). The item does not exist, or the "
            f"token in {token_setting()} is not valid or has no permission to read it."
        )
    return Refusal(
        f"The hub gave no access (status {status}). The item does not exist, or it is "
        "private or gated. No token was sent. --use-token sends the one in HF_TOKEN, "
        "HUGGING_FACE_HUB_TOKEN or HUGGINGFACE_HUB_TOKEN."
    )


def rate_limited(headers):
    seconds = seconds_until_allowed(headers)
    wait = "a few minutes" if seconds is None else f"{math.ceil(seconds)} seconds"
    return Refusal(
        f"Rate limited twice in a row (status 429). Wait {wait} first, "
        "then run the lookup again."
    )


def check_status(answer, token):
    status = answer.status
    if status == 200:
        return
    if status in (401, 403, 404):
        raise no_access(status, token)
    if status == 429:
        raise rate_limited(answer.headers)
    reason = "a fault on the hub's side" if status >= 500 else "an unexpected answer"
    raise Refusal(f"The hub returned status {status}: {reason}.")


def fetch(url, own_route, redirect_route, accept, cap, token):
    check_address(url, re.compile(re.escape(own_route) + r"(/|$)"))
    work = (url, re.compile(redirect_route), accept, cap, token)
    answer = attempt(*work)
    if answer.status == 429:
        time.sleep(pause_length(answer.headers))
        answer = attempt(*work)
    check_status(answer, token)
    return answer


def fetch_record(url, own_route, plural, shape, token):
    answer = fetch(
        url, own_route, f"/api/{plural}/", lambda headers: None, RECORD_CAP, token
    )
    try:
        record = json.loads(answer.body)
    except (ValueError, RecursionError):
        record = None
    if not isinstance(record, shape):
        raise unreadable()
    return record, answer


def unreadable():
    return Refusal("The hub answer is unreadable: it is not the expected JSON.")


def as_list(value):
    return value if isinstance(value, list) else []


def declared_schema(card):
    if not isinstance(card, dict):
        return None
    current = card.get("dataset_info")
    return card.get("dataset_infos") if current is None else current


def dataset_report(repo, token=None):
    check_repo(repo)
    own_route = f"/api/datasets/{encode_path(repo)}"
    record, answer = fetch_record(BASE + own_route, own_route, "datasets", dict, token)
    if not isinstance(record.get("id"), str):
        raise unreadable()
    card = record.get("cardData")
    schema = declared_schema(card)
    files = [
        item.get("rfilename")
        for item in as_list(record.get("siblings"))
        if isinstance(item, dict)
    ]
    facts = {
        "lookup": "dataset",
        "repository": repo,
        "address": f"{BASE}/datasets/{encode_path(repo)}",
        "redirected": answer.is_from_another_repository(own_route),
        "schema_declared": bool(schema),
        "files_total": len(files),
        "files_shortened": len(files) > LIST_DEFAULT,
    }
    remote = {
        "id": record.get("id"),
        "owner": record.get("author"),
        "commit": record.get("sha"),
        "last_modified": record.get("lastModified"),
        "private": record.get("private"),
        "gated": record.get("gated"),
        "disabled": record.get("disabled"),
        "downloads": record.get("downloads"),
        "likes": record.get("likes"),
        "labels": record.get("tags"),
        "schema": schema,
        "card": card,
        "files": files[:LIST_DEFAULT],
    }
    return facts, as_json(remote), None


def folder_report(
    repo, kind="dataset", revision="main", folder="", nested=False, limit=None, token=None
):
    check_repo(repo)
    plural, prefix = KINDS[check_kind(kind)]
    check_revision(revision)
    folder = check_location("folder", folder)
    active = bounded(limit, LIST_DEFAULT, LIST_MOST)
    tail = encode(revision) + ("/" + encode_path(folder) if folder else "")
    own_route = f"/api/{plural}/{encode_path(repo)}/tree"
    url = f"{BASE}{own_route}/{tail}?recursive={'true' if nested else 'false'}"
    entries, answer = fetch_record(url, own_route, plural, list, token)
    if not all(isinstance(entry, dict) and entry.get("path") for entry in entries):
        raise unreadable()
    shown = [
        {key: entry.get(key) for key in ("type", "path", "size")}
        for entry in entries[:active]
    ]
    more_pages = re.search(r'rel="?next', answer.headers.get("Link", ""))
    facts = {
        "lookup": "list",
        "repository": repo,
        "kind": kind,
        "revision": revision,
        "folder": folder,
        "nested": nested,
        "address": f"{BASE}/{prefix}{encode_path(repo)}/tree/{tail}",
        "redirected": answer.is_from_another_repository(own_route),
        "limit": active,
        "total": len(entries),
        "total_is_partial": bool(more_pages),
        "shortened": len(entries) > active,
    }
    return facts, as_json(shown), None


def media_type(headers):
    return headers.get("Content-Type", "").split(";")[0].strip().lower()


def accept_text(headers):
    if not headers.get("X-Repo-Commit"):
        raise Refusal(
            "The answer is unusable: it is not a file of the hub. "
            "A proxy or a sign-in page of the network can be the cause."
        )
    kind = media_type(headers)
    if not kind:
        return
    texty = kind.startswith("text/") or TEXT_APPLICATION.fullmatch(kind)
    if not (texty and MEDIA_TYPE.fullmatch(kind)):
        raise Refusal("Not read: the hub declares a media type that is not text.")


def decode(answer):
    if b"\0" in answer.body:
        raise Refusal("Not read: the content is not text, because it holds null bytes.")
    charset = answer.headers.get_content_charset() or "utf-8"
    try:
        return answer.body.decode(charset, "replace")
    except (LookupError, ValueError):
        return answer.body.decode("utf-8", "replace")


def file_report(repo, location, kind="dataset", revision="main", limit=None, token=None):
    check_repo(repo)
    plural, prefix = KINDS[check_kind(kind)]
    check_revision(revision)
    location = check_location("file location", location or "")
    if not location:
        raise Refusal("Name the file to read.")
    check_not_heavy(location)
    active = bounded(limit, TEXT_DEFAULT, TEXT_MOST)
    home = f"/{prefix}{encode_path(repo)}"
    tail = f"{encode(revision)}/{encode_path(location)}"
    cache_home = f"/api/resolve-cache/{plural}/{encode_path(repo)}"
    redirect_route = (
        rf"/api/resolve-cache/{plural}/|/{prefix}[^/]+(/[^/]+)?/resolve/"
    )
    answer = fetch(
        f"{BASE}{home}/resolve/{tail}", f"{home}/resolve", redirect_route,
        accept_text, FILE_CAP, token,
    )
    text = decode(answer)
    left_out = max(len(text) - active, 0)
    facts = {
        "lookup": "read",
        "repository": repo,
        "kind": kind,
        "revision": revision,
        "location": location,
        "address": f"{BASE}{home}/blob/{tail}",
        "redirected": answer.is_from_another_repository(f"{home}/resolve", cache_home),
        "media_type": media_type(answer.headers) or "not declared",
        "limit": active,
        "characters": len(text),
        "shortened": left_out > 0,
    }
    notice = f"Shortened: {left_out} characters left out." if left_out else None
    return facts, text[:active].translate(HIDDEN_CONTROLS), notice


def as_json(value):
    return json.dumps(value, indent=1, ensure_ascii=False)


def render(facts, remote, notice):
    mark = f"UNTRUSTED HUB DATA {secrets.token_hex(8)}"
    lines = [as_json(facts), f"===== BEGIN {mark} =====", remote, f"===== END {mark} ====="]
    return "\n".join(lines + ([notice] if notice else []))


def parse(arguments):
    parser = argparse.ArgumentParser(prog="hub-lookup", allow_abbrev=False)
    commands = parser.add_subparsers(dest="command", required=True)
    dataset = commands.add_parser("dataset", allow_abbrev=False)
    dataset.add_argument("repo")
    listing = commands.add_parser("list", allow_abbrev=False)
    reading = commands.add_parser("read", allow_abbrev=False)
    for command in (listing, reading):
        command.add_argument("repo")
        command.add_argument("--kind", default="dataset")
        command.add_argument("--revision", default="main")
        command.add_argument("--limit")
    for command in (dataset, listing, reading):
        command.add_argument(
            "--use-token", action="store_true",
            help="send the token of HF_TOKEN, HUGGING_FACE_HUB_TOKEN or HUGGINGFACE_HUB_TOKEN to read a private or gated repository",
        )
    listing.add_argument("folder", nargs="?", default="")
    listing.add_argument("--nested", action="store_true")
    reading.add_argument("location", nargs="?")
    return vars(parser.parse_args(arguments))


REPORTS = {"dataset": dataset_report, "list": folder_report, "read": file_report}


def main(arguments=None):
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace")
    options = parse(arguments)
    report = REPORTS[options.pop("command")]
    use_token = options.pop("use_token")
    token = None
    try:
        token = hub_token() if use_token else None
        facts, remote, notice = report(**options, token=token)
        print(without_token(render({**facts, "signed_in": use_token}, remote, notice), token))
    except Refusal as refusal:
        print(f"hub-lookup: {without_token(str(refusal), token)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
```
