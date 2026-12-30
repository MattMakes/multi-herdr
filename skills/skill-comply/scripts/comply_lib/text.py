import json
import os
import pwd
import re
import socket
from contextlib import ContextDecorator
from dataclasses import dataclass
from functools import reduce
from itertools import chain, count
from operator import attrgetter
from pathlib import Path

FENCED = re.compile(r"\s*(?:```[^\n]*\n)?(.*?)(?:\n```)?\s*", re.S)
JSON_STRING = r'"(?:[^"\\]|\\.)*"'
JSON_TOKEN = re.compile(rf"(?P<open_object>\{{)|(?P<close_object>\}})|(?P<read_key>{JSON_STRING})(?=\s*:)|{JSON_STRING}", re.S)
EMAIL = re.compile(
    r"(?<![\w.+-])(?!git@)[\w.+-]+@(?!(?:[a-z0-9-]+\.)*(?:example\.(?:com|net|org)|example|invalid|test|localhost)(?![\w-]|\.\w))(?:[a-z0-9-]+\.)+[a-z]{2,}(?![\w-])", re.I)
NAMES_OF_NOBODY = {
    "root", "system administrator", "admin", "administrator", "user", "users", "runner", "ubuntu", "debian", "test", "dev", "build", "ci", "codespace", "vscode", "nobody",
    "localhost", "mac", "macbook",
}

system_reason = attrgetter("strerror")


class ComplyError(Exception):
    pass


class explaining(ContextDecorator):
    def __init__(self, caught, place, describe=str, error=ComplyError):
        self.caught, self.place, self.describe, self.error = caught, place, describe, error

    def __enter__(self):
        return self

    def __exit__(self, _kind, raised, _trace):
        is_expected = isinstance(raised, self.caught)
        if is_expected:
            raise self.error(f"{self.place}: {self.describe(raised)}") from raised
        return False


class catching(ContextDecorator):
    def __init__(self, *kinds):
        self.kinds, self.error = kinds, None

    def __enter__(self):
        return self

    def __exit__(self, _kind, raised, _trace):
        self.error = raised if isinstance(raised, self.kinds) else None
        return self.error is not None


def require(found, message, error=ComplyError):
    refusal = error(message)
    if not found:
        raise refusal
    return found


def require_none(problems, error=ComplyError):
    return require(not problems, "".join(problems[:1]), error)


def read_text(path):
    read = explaining(OSError, path, system_reason)(Path(path).read_text)
    return explaining(UnicodeDecodeError, path, encoding_fault)(read)(encoding="utf-8")


def encoding_fault(error):
    return f"not UTF-8 text ({error.reason} at byte {error.start})"


def write_new(path, text):
    explained = explaining(OSError, path, write_fault)
    content = text.encode("utf-8", "backslashreplace")
    with explained, open(path, "xb") as file:
        file.write(content)


def write_fault(error):
    is_taken = isinstance(error, FileExistsError)
    return "the file exists, and skill-comply never replaces it" if is_taken else error.strerror


def append_text(path, text):
    content = text.encode("utf-8")
    file = open(path, "ab")
    with file:
        file.write(content)


def strip_fence(text):
    return FENCED.fullmatch(text)[1]


def json_object(text):
    value = catching(ValueError)(json.loads)(text)
    return value if isinstance(value, dict) else {}


def parse_json(text, source, error=ComplyError):
    read = explaining((ValueError, RecursionError), f"{source}: not valid JSON text", error=error)(json.loads)
    data = read(text, parse_constant=refuse_constant)
    explaining(ValueError, source, error=error)(refuse_repeated_keys)(text)
    return data


def refuse_constant(name):
    raise ValueError(f"{name} is not a number")


def refuse_repeated_keys(text):
    scan = KeyScan()
    tokens = [token for token in JSON_TOKEN.finditer(text) if token.lastgroup]
    for token in tokens:
        getattr(scan, token.lastgroup)(token)


class KeyScan:
    def __init__(self):
        self.objects = []

    def open_object(self, _token):
        self.objects.append(set())

    def close_object(self, _token):
        self.objects.pop()

    def read_key(self, token):
        key = json.loads(token[0])
        require(key not in self.objects[-1], f"the key {key!r} is repeated at {position(token)}", ValueError)
        self.objects[-1].add(key)


def position(token):
    line = token.string.count("\n", 0, token.start()) + 1
    column = token.start() - token.string.rfind("\n", 0, token.start())
    return f"line {line}, column {column}"


def head_tail(text, head, tail):
    left_out = len(text) - head - tail
    ending = f" [... {left_out} characters left out ...] {text[-tail:]}" if tail else ""
    return text if left_out <= 0 else text[:head] + ending


@dataclass(frozen=True)
class Names:
    logins: tuple = ()
    people: tuple = ()
    hosts: tuple = ()


def own_names():
    account = catching(KeyError)(pwd.getpwuid)(os.getuid())
    logins = [account.pw_name if account else "", *(os.environ.get(name, "") for name in ("LOGNAME", "USER"))]
    host = socket.gethostname()
    return Names(told(logins), told([account.pw_gecos.split(",")[0] if account else ""]), told([host, host.partition(".")[0]]))


def told(names):
    return tuple(dict.fromkeys(name for name in map(str.strip, names) if name and name.lower() not in NAMES_OF_NOBODY))


def redact(value, home=None, names=None):
    home = str(Path.home()) if home is None else home
    return replace_in(value, [*home_rules(home), (EMAIL, "[email]"), *name_rules(names or own_names())])


def home_rules(home):
    return [(re.compile(r"(?<![\w.~-])" + re.escape(home) + r"(?![\w-]|\.\w)"), "~")] if home.strip("/") else []


def name_rules(names):
    return [
        *((whole_name(host, re.I), "[host]") for host in names.hosts),
        *((whole_name(person, re.I), "[name]") for person in names.people),
        *((whole_name(login), "[user]") for login in names.logins),
    ]


def whole_name(name, flags=0):
    words = r"\s+".join(map(re.escape, name.split()))
    return re.compile(rf"(?<![^\W_]){words}(?![^\W_])", flags)


def replace_in(value, rules):
    change = CHANGES.get(type(value))
    return change(value, rules) if change else value


def replace_in_text(value, rules):
    return reduce(apply_rule, rules, value)


def apply_rule(text, rule):
    pattern, mark = rule
    return pattern.sub(mark, text)


def replace_in_list(value, rules):
    return [replace_in(item, rules) for item in value]


def replace_in_map(value, rules):
    clean = {}
    for key, item in value.items():
        clean[free_key(replace_in(key, rules), clean)] = replace_in(item, rules)
    return clean


CHANGES = {str: replace_in_text, list: replace_in_list, dict: replace_in_map}


def free_key(key, taken):
    numbered = (f"{key}#{number}" for number in count(2))
    return next(name for name in chain([key], numbered) if name not in taken)
