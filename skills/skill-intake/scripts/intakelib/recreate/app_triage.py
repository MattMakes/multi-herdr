from __future__ import annotations

import hashlib
import json
import os
import re
import unicodedata
from collections import Counter
from pathlib import Path

from .. import evidence, opaque, schema, supply, sweep, task
from . import acquire_app, app_audit, authority, cmd_acquire, state

AWAITING, ABORT = "awaiting-operator", "abort"
PACKET = "gate1-packet.json"
DETAIL = "sweep/app-triage.json"
ACQUIRE_HINT = "run recreate acquire first"
SCAN_BYTES = 4 * 1024 * 1024
DEPTH = 8

THREAT_RULES = frozenset({"INJ-01", "INJ-02", "INJ-04", "INJ-07", "SCR-03", "SCR-07"})
CONSTRUCTS = {
    "INJ-03": "hidden-markup", "INJ-05": "agent-config-path", "INJ-06": "skill-frontmatter",
    "INJ-08": "encoded-data", "INJ-09": "skill-frontmatter",
    "SCR-01": "network", "SCR-05": "remote-script", "SCR-06": "dynamic-code", "SCR-08": "writes-outside",
    "SCR-10": "privilege", "SCR-11": "destructive", "SCR-12": "obfuscated",
    "SUP-01": "dependency", "SUP-02": "dependency-risk", "SUP-03": "dependency", "SUP-04": "dependency-risk",
    "SUP-05": "dependency-risk", "SUP-06": "dependency-risk", "SUP-07": "copyright-header",
    "SUP-08": "dependency-risk",
    "OPQ-01": "opaque-code", "OPQ-02": "opaque-code", "OPQ-03": "opaque-code", "OPQ-04": "opaque-code",
}
NORMAL = frozenset({"network", "config-env", "credential-use", "build-script", "dependency", "copyright-header",
                    "hidden-markup"})
DECLARABLE = frozenset(CONSTRUCTS.values()) | {"config-env", "credential-use", "credential-store", "build-script",
                                               "persistence"}
LOCAL_SECRETS = frozenset({"env", "wholeenv"})
STORED_SECRETS = frozenset({"credfile", "keychain"})
PERSIST_TOOLS = re.compile(r"\blaunchctl\b|\bcrontab\b|\bsystemctl\b")
FACT_KEYS = ("rule", "construct", "file", "line", "evidence")
FINDING_KEYS = ("rule", "severity", "malicious", "class", "construct", "requires_ack", "file", "role", "line",
                "evidence")
OPTIONAL_FINDING_KEYS = ("path_class",)
CAPABILITY_KEYS = ("capability_id", "title", "summary", "depends_on", "unknowns", "asset_slots", "decision")
OPTIONAL_CAPABILITY_KEYS = ("kind", "decision_source", "clean_id")
LICENCE_KEYS = ("class", "spdx", "flag", "files", "notices")
ROLE_ORDER = ("source", "config", "manifest", "unknown", "asset", "generated", "vendor", "test")
COVERAGE_LISTS = ("unread", "submodules", "skipped", "manifest_errors")
DECISION = "gate1-decision.json"
GRAPH = "graph.json"
GRAPH_HINT = "run recreate graph, then recreate triage again"

NETWORK_CALL = re.compile(
    r"(?<![\w./-])(?:curl|wget|nc|ncat|netcat|ssh|scp)\s+[^\s|;&]|(?<![\w./-])rsync\b[^\n]*\s[\w.@-]+:"
    r"|\bfetch\s*\(|\bhttps?\.(?:request|get)\s*\(|\bnew\s+(?:XMLHttpRequest|WebSocket)\s*\("
    r"|\burlopen\s*\(|\b(?:requests|httpx)\.(?:get|post|put|patch|delete|head|options|request|stream)\s*\("
    r"|\brequests\.Session\s*\(|\bhttpx\.(?:Client|AsyncClient)\s*\("
    r"|\bsocket\.(?:socket|create_connection|connect|send|sendall|sendto|emit|write)\s*\(|\bnet\.(?:connect|createConnection)\s*\("
    r"|\bdns\.(?:lookup|resolve\w*)\s*\(|\bgit\s+(?:clone|fetch|push)\b|\bgh\s+api\b"
)
JOINERS = frozenset((chr(0x200C), chr(0x200D)))
JOINING_BLOCKS = (
    (0x0600, 0x06FF, "arabic"), (0x0750, 0x077F, "arabic"), (0x08A0, 0x08FF, "arabic"),
    (0xFB50, 0xFDFF, "arabic"), (0xFE70, 0xFEFC, "arabic"), (0x0700, 0x074F, "syriac"),
    (0x0900, 0x097F, "devanagari"), (0x0980, 0x09FF, "bengali"), (0x0A00, 0x0A7F, "gurmukhi"),
    (0x0A80, 0x0AFF, "gujarati"), (0x0B00, 0x0B7F, "oriya"), (0x0B80, 0x0BFF, "tamil"),
    (0x0C00, 0x0C7F, "telugu"), (0x0C80, 0x0CFF, "kannada"), (0x0D00, 0x0D7F, "malayalam"),
    (0x0D80, 0x0DFF, "sinhala"), (0x1800, 0x18AF, "mongolian"),
)

FLOW, UNKNOWN, CONTAINED = "flow", "unknown", "contained"
VERDICT_NOTES = {FLOW: "the environment reaches a network call", UNKNOWN: "the flow cannot be decided"}
VALUE, ENV_ARG = "\x01", "\x02"
ROUNDS, SPAWN_WINDOW, MAX_LINE = 64, 5, 10000
QUOTES = frozenset("\"'`")
STRING_QUOTES = ("\"", "'")
PARENS = {"(": 1, ")": -1}
CLOSERS = {")": ("(", "$("), "`": "`"}
SHELL_ENDS = frozenset("&|;")
ENV_KEYWORD = re.compile(r"(^|[(,{])\s*env\s*(?:=(?!=)|:)\s*")
SPAWN = re.compile(
    r"\bsubprocess\.\w+\s*\(|\bos\.(?:exec|spawn|posix_spawn)\w*\s*\(|\bcreate_subprocess_(?:exec|shell)\s*\("
    r"|\bPopen\s*\(|(?<![\w.])(?:spawn|spawnSync|execFile|execFileSync|fork|execa)\s*\("
    r"|\bchild_process\.\w+\s*\("
)
FOR_BIND = re.compile(r"^\s*for\s+([A-Za-z_]\w*(?:\s*,\s*[A-Za-z_]\w*)*)\s+(?:in\s+)?\x01\s*:\s*$")
CALL = re.compile(r"[A-Za-z_]\w*\s*\(")
SINKS = re.compile(
    r"\x02(?:\{\s*)?(?:\.\.\.\s*)?\x01"
    r"|^\s*\x01\s*=(?!=)"
    r"|^\s*\x01\s*\.\s*(?:update|pop|setdefault|clear)\b"
    r"|^\s*del\s+\x01"
    r"|([\"'])[^\"'\n]*\1\s+(?:not\s+)?(?:in\s+)?\x01"
)

PENDING = "pending"
DECODE_NOTE ="a decode step and a run step with no 1-hop flow"
CREDENTIAL_NOTES = {FLOW: "a credential read reaches a network call",
                    UNKNOWN: "a credential read with no 1-hop flow to a network call"}
VERDICT_RANK = {FLOW: 0, UNKNOWN: 1, CONTAINED: 2}
RUN_FILE = re.compile(
    r"(?<![\w.$-])(?:sh|bash|zsh|dash|python[\d.]*|node|perl|ruby|source|exec)\s+(?=[\w~./$\"'{-])"
    r"|\bchmod\s+\+x\b|(?:^|[;&|]\s*|\$\(\s*)\.{1,2}/[\w.-]|^\s*\.\s+\S"
)
READ = re.compile(
    r"\b(?:open|fopen|readFile|readFileSync|createReadStream|read_text|read_bytes|ReadFile)\s*\("
    r"|\b(?:File|IO)\.(?:read|open)\w*\s*\("
    r"|(?<![\w.$-])(?:cat|head|tail|cp|tar|zip|gpg|base64|scp|rsync|curl|source)\s"
    r"|(?:^|\s)<\s*['\"]?[~$/.\w]|\bsecurity\s+find-[\w-]+-password\b"
)
AS_BIND = re.compile(r"\bas\s+([A-Za-z_]\w*)\s*:?\s*$")
SHELL_REDIRECT = re.compile(r"(?:^|[\s\d])>{1,2}(?![>=])\s*['\"]?([\w.~/-]*[A-Za-z][\w.~/-]*)['\"]?(?=\s|$|[;&|)])")
IDENT = re.compile(r"(?<![\w.])[A-Za-z_]\w*")
PATH_TOKEN = re.compile(r"[\w.~/-]+")

FIXTURE_DIRS = frozenset(("fixtures", "fixture", "__fixtures__", "testdata", "test-data", "test_data", "__mocks__",
                          "__snapshots__"))
TOOLING_DIRS = frozenset(("scripts", "script", "tools", "tooling", ".github", ".circleci", ".husky", "ci"))
DOCS_DIRS = frozenset(("docs", "doc", "documentation"))
PRODUCT_ROLES = frozenset(("vendor", "generated"))
HELD_CLASSES = frozenset(("test", "fixture", "tooling"))
HOLD_REASON = "a malicious finding in a {} file: the operator acknowledges it at GATE 1 by its id"


class TriageError(task.TaskError):
    pass


def schema_errors(data, name: str, part: str | None = None) -> list[str]:
    root = state.load_schema(name)
    target = {"$ref": f"#/$defs/{part}", "$defs": root["$defs"]} if part else root
    return schema.validate(data, target)


def valid(path: Path, data: dict, name: str, part: str | None = None) -> dict:
    errors = schema_errors(data, name, part)
    if errors:
        raise TriageError(f"internal error: {path.name} fails {name}.schema.json: {'; '.join(errors[:5])}")
    return data


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def _escape_str(value: str, depth: int) -> str:
    return evidence.escape(value)


def _escape_list(value: list, depth: int) -> list:
    return [escaped(v, depth + 1) for v in value]


def _escape_dict(value: dict, depth: int) -> dict:
    return {evidence.escape(str(k)): escaped(v, depth + 1) for k, v in value.items()}


ESCAPERS = {str: _escape_str, list: _escape_list, dict: _escape_dict}


def escaped(value, depth: int = 0):
    if depth > DEPTH:
        return evidence.escape("[nested too deep]")
    escaper = ESCAPERS.get(type(value))
    return escaper(value, depth) if escaper else value


def _lines(text: str) -> list[str]:
    body = text[1:] if text.startswith(sweep.BOM) else text
    return [ln[:-1] if ln.endswith("\r") else ln for ln in body.split("\n")]


def _names_pattern(names: set[str]) -> re.Pattern | None:
    if not names:
        return None
    alt = "|".join(re.escape(n) for n in sorted(names))
    return re.compile(
        r"\b(?:" + alt + r")\b(?!\s*=(?!=))"
        r"(?:\s*\.\s*(?:get|copy|items|keys|values)\s*\([^()\n]*\)|\s*\[[^\[\]()\n]*\])*"
    )


def _env_value(m: re.Match) -> str:
    text = m.group()
    openers = CLOSERS.get(text[-1])
    return VALUE + text[-1] if openers and not text.startswith(openers) else VALUE


def _mark(text: str, names: re.Pattern | None) -> str:
    text = sweep.WHOLE_ENV.sub(_env_value, text)
    return names.sub(VALUE, text) if names else text


def _sentinel(text: str, spawn: bool) -> str:
    return ENV_KEYWORD.sub(lambda m: m.group(1) + ENV_ARG, text) if spawn else text


def _kwarg_like(rhs: str) -> bool:
    return rhs.rstrip().endswith(",") or rhs.count(")") > rhs.count("(")


def _targets(line: str) -> tuple[list[str], str]:
    targets, rhs = [], line
    m = sweep.ASSIGN.match(rhs)
    while m:
        targets.append(m.group(1))
        rhs = rhs[m.end():]
        m = sweep.ASSIGN.match(rhs)
    if targets and _kwarg_like(rhs):
        return [], line
    return targets, rhs


def _bound(rhs: str, names: re.Pattern | None, spawn: bool) -> tuple[str, bool]:
    rest = SINKS.sub("", _mark(_sentinel(rhs, spawn), names))
    if VALUE not in rest:
        return CONTAINED, False
    if CALL.search(rest.replace(VALUE, " ")):
        return UNKNOWN, False
    return CONTAINED, True


def _assignment(targets: list[str], rhs: str, names: re.Pattern | None, spawn: bool) -> tuple[str, list[str]]:
    verdict, binds = _bound(rhs, names, spawn)
    return verdict, targets if binds else []


def _statement(marked: str) -> tuple[str, list[str]]:
    loop = FOR_BIND.match(marked)
    if loop:
        return CONTAINED, [n.strip() for n in loop.group(1).split(",")]
    return (CONTAINED if VALUE not in SINKS.sub("", marked) else UNKNOWN), []


def _local_use(line: str, names: re.Pattern | None, spawn: bool) -> tuple[str, list[str]]:
    targets, rhs = _targets(line)
    if targets:
        return _assignment(targets, rhs, names, spawn)
    return _statement(_mark(_sentinel(line, spawn), names))


def _long_line(line: str, names: re.Pattern | None) -> str:
    held = sweep.WHOLE_ENV.search(line) or (names and names.search(line))
    return UNKNOWN if held else CONTAINED


class _Quotes:
    def __init__(self, quote: str | None = None) -> None:
        self.quote = quote
        self.escaped = False

    def outside(self, ch: str) -> bool:
        if self._literal(ch):
            return self.quote is None
        if self.quote:
            self.quote = None if ch == self.quote else self.quote
            return False
        if ch in QUOTES:
            self.quote = ch
        return self.quote is None

    def bare(self, ch: str) -> bool:
        was = self.escaped
        return self.outside(ch) and not (was or self.escaped)

    def _literal(self, ch: str) -> bool:
        was = self.escaped
        self.escaped = not was and ch == "\\"
        return was or self.escaped


def _quote_at(text: str, end: int) -> str | None:
    quotes = _Quotes()
    for ch in text[:end]:
        quotes.outside(ch)
    return quotes.quote


def _string_end(text: str, start: int, quote: str) -> int:
    quotes = _Quotes(quote)
    for i in range(start, len(text)):
        quotes.outside(text[i])
        if quotes.quote is None:
            return i
    return len(text)


def _closed_args(text: str, start: int) -> str | None:
    depth, quotes = 1, _Quotes()
    for i in range(start, len(text)):
        depth += PARENS.get(text[i], 0) if quotes.outside(text[i]) else 0
        if depth == 0:
            return text[start:i]
    return None


def _command_end(depth: int, ch: str) -> bool:
    return depth < 0 or (depth == 0 and ch in SHELL_ENDS)


def _command_args(text: str, start: int) -> str | None:
    depth, quotes = 0, _Quotes()
    for i in range(start, len(text)):
        if quotes.bare(text[i]):
            depth += PARENS.get(text[i], 0)
            if _command_end(depth, text[i]):
                return text[start:i]
    return None if quotes.quote in STRING_QUOTES else text[start:]


def _args(text: str, m: re.Match) -> str | None:
    if m.group().endswith("("):
        return _closed_args(text, m.end())
    return _command_args(text, m.start())


def _call_args(text: str, m: re.Match) -> list[str | None]:
    quote = _quote_at(text, m.start())
    cut = text[:_string_end(text, m.start(), quote)] if quote else text
    in_substitution = quote == "\"" and "$(" in text[:m.start()]
    return [_args(t, m) for t in ([cut, text] if in_substitution else [cut])]


def _direct(line: str, names: re.Pattern | None) -> str | None:
    marked = _mark(line, names)
    if VALUE not in marked:
        return CONTAINED
    args = [a for m in NETWORK_CALL.finditer(marked) for a in _call_args(marked, m)]
    if any(VALUE in a for a in args if a is not None):
        return FLOW
    return UNKNOWN if None in args else None


def _use(line: str, names: re.Pattern | None, spawn: bool) -> tuple[str, list[str]]:
    if len(line) > MAX_LINE:
        return _long_line(line, names), []
    verdict = _direct(line, names)
    return (verdict, []) if verdict else _local_use(line, names, spawn)


def _spawn_near(lines: list[tuple[int, str]]) -> list[bool]:
    hits = [bool(SPAWN.search(t)) for _, t in lines]
    return [any(hits[max(0, i - SPAWN_WINDOW):i + 1]) for i in range(len(lines))]


def _substitution_depth(depth: int, line: str, i: int) -> int:
    if line[i] == "(" and (depth or line[i - 1:i] == "$"):
        return depth + 1
    return depth - 1 if line[i] == ")" and depth else depth


def _separators(line: str) -> list[int]:
    quotes, depth, found = _Quotes(), 0, []
    for i, ch in enumerate(line):
        if quotes.bare(ch):
            depth = _substitution_depth(depth, line, i)
            if ch == ";" and not depth:
                found.append(i)
    return found


def _statements(line: str) -> list[str]:
    if len(line) > MAX_LINE:
        return [line]
    cuts = [-1, *_separators(line), len(line)]
    parts = [line[a + 1:b] for a, b in zip(cuts, cuts[1:])]
    return [p for p in parts if p.strip()] or [line]


def _expanded(lines: list[tuple[int, str]]) -> list[tuple[str, bool]]:
    return [(part, near) for (_, text), near in zip(lines, _spawn_near(lines)) for part in _statements(text)]


def _pass(parts: list[tuple[str, bool]], pattern: re.Pattern | None) -> list[tuple[str, list[str]]]:
    return [_use(text, pattern, near) for text, near in parts]


def _bound_names(results: list[tuple[str, list[str]]]) -> set[str]:
    return {n for _, binds in results for n in binds}


def _worst(verdicts: list[str]) -> str:
    for v in (FLOW, UNKNOWN):
        if v in verdicts:
            return v
    return CONTAINED


def environment_flow(lines: list[tuple[int, str]]) -> str:
    names: set[str] = set()
    parts = _expanded(lines)
    for _ in range(ROUNDS):
        results = _pass(parts, _names_pattern(names))
        found = _bound_names(results)
        if found <= names:
            return _worst([v for v, _ in results])
        names |= found
    return UNKNOWN


def _shell_text(text: str) -> str:
    quotes, out = _Quotes(), []
    for ch in text:
        ch = "_" if ch == "\\" and quotes.quote == "'" else ch
        quotes.outside(ch)
        out.append(ch)
    return "".join(out)


def _readings(lines: list[tuple[int, str]]) -> list[list[tuple[int, str]]]:
    shell = [(n, _shell_text(t)) for n, t in lines]
    return [lines] if shell == lines else [lines, shell]


def _has_network(unit) -> bool:
    return any(NETWORK_CALL.search(t) for _, t in unit.lines)


def _unit_verdict(unit, others_network: bool) -> str | None:
    if not any(sweep.WHOLE_ENV.search(t) for _, t in unit.lines):
        return None
    if _has_network(unit):
        return _worst([environment_flow(r) for r in _readings(unit.lines)])
    return UNKNOWN if others_network and not unit.inline else None


def _others(flags: list[bool], i: int) -> bool:
    return any(flag for j, flag in enumerate(flags) if j != i)


def exfil_verdict(rel: str, lines: list[str]) -> str:
    units, _ = sweep.code_units(sweep.Source(rel, rel.rsplit("/", 1)[-1], lines))
    networked = [not u.inline and _has_network(u) for u in units]
    verdicts = [_unit_verdict(u, _others(networked, i)) for i, u in enumerate(units)]
    return _worst([v for v in verdicts if v])


def _unit_statements(unit) -> list[tuple[int, str]]:
    return [(n, part) for n, text in unit.lines for part in _statements(text)]


def _carried(text: str) -> list[str]:
    targets, _ = _targets(text)
    extra = [m.group(1).lstrip("./") for m in (AS_BIND.search(text), SHELL_REDIRECT.search(text)) if m]
    return targets + extra


def _tokens(text: str) -> set[str]:
    return set(IDENT.findall(text)) | {t.lstrip("./") for t in PATH_TOKEN.findall(text)}


def _joined(step: tuple[int, str, bool, bool], carried: dict[str, int]) -> set[int]:
    n, text, source, sink = step
    if not sink:
        return set()
    if source:
        return {n}
    used = {carried[t] for t in _tokens(text) & carried.keys()}
    return {n, *used} if used else set()


def flow_lines(steps: list[tuple[int, str, bool, bool]]) -> set[int]:
    found: set[int] = set()
    carried: dict[str, int] = {}
    for step in steps:
        found |= _joined(step, carried)
        if step[2]:
            carried.update(dict.fromkeys(_carried(step[1]), step[0]))
    return found


def _decode_step(text: str) -> bool:
    return bool(sweep.DECODE.search(text))


def _run_step(text: str) -> bool:
    return bool(sweep.DYNAMIC.search(text) or sweep.RUNS_PIPE.search(text) or RUN_FILE.search(text))


def _step_lines(steps: list[tuple[int, str, bool, bool]]) -> set[int]:
    if not (any(s[2] for s in steps) and any(s[3] for s in steps)):
        return set()
    return {s[0] for s in steps if s[2] or s[3]}


def decode_flow(units: list) -> tuple[set[int], set[int]]:
    flows: set[int] = set()
    steps: set[int] = set()
    for unit in units:
        marked = [(n, t, _decode_step(t), _run_step(t)) for n, t in _unit_statements(unit)]
        flows |= flow_lines(marked)
        steps |= _step_lines(marked)
    return flows, steps


def _names_credential(text: str) -> bool:
    return bool(sweep.CRED_FILE.search(text) or sweep.KEYCHAIN.search(text))


def _reads_credential(text: str, paths: set[str]) -> bool:
    return bool(READ.search(text)) and (_names_credential(text) or bool(_tokens(text) & paths))


def _unit_credential(unit) -> str | None:
    stmts = _unit_statements(unit)
    paths = {name for _, t in stmts if _names_credential(t) for name in _carried(t)}
    marked = [(n, t, _reads_credential(t, paths), bool(NETWORK_CALL.search(t))) for n, t in stmts]
    if flow_lines(marked):
        return FLOW
    return UNKNOWN if any(s[2] for s in marked) else None


def credential_flow(units: list) -> str | None:
    verdicts = [v for v in map(_unit_credential, units) if v]
    return _worst(verdicts) if verdicts else None


class FileFacts:
    def __init__(self, rel: str, lines: list[str]) -> None:
        self.rel = rel
        self.lines = lines
        self.classes = {c for c in (sweep.secret_class(ln) for ln in lines) if c}
        self._exfil: str | None = None
        self._units: list | None = None
        self._decode: tuple[set[int], set[int]] | None = None
        self._credential: str | None = PENDING

    def line(self, n: int) -> str:
        return self.lines[n - 1] if 0 < n <= len(self.lines) else ""

    def exfil(self) -> str:
        if self._exfil is None:
            self._exfil = exfil_verdict(self.rel, self.lines)
        return self._exfil

    def units(self) -> list:
        if self._units is None:
            self._units = sweep.code_units(sweep.Source(self.rel, self.rel.rsplit("/", 1)[-1], self.lines))[0]
        return self._units

    def decode(self) -> tuple[set[int], set[int]]:
        if self._decode is None:
            self._decode = decode_flow(self.units())
        return self._decode

    def credential(self) -> str | None:
        if self._credential == PENDING:
            self._credential = credential_flow(self.units())
        return self._credential


def _label(h: dict, cls: str, construct: str | None, **extra) -> dict:
    return {**h, "class": cls, "construct": construct, "requires_ack": False, **extra}


def _scr04_plain(h: dict, facts: FileFacts) -> dict:
    return _label(h, "construct", "credential-store" if "ghtoken" in facts.classes else "credential-use")


def _scr04_verdicts(facts: FileFacts) -> list[tuple[str, str | None]]:
    found = []
    if facts.classes & STORED_SECRETS and facts.credential():
        found.append((facts.credential(), CREDENTIAL_NOTES[facts.credential()]))
    if "wholeenv" in facts.classes:
        found.append((facts.exfil(), VERDICT_NOTES.get(facts.exfil())))
    return found


def _noted(h: dict, note: str | None) -> dict:
    return {"evidence": evidence.untrusted(f"{note}: {h['evidence']['untrusted']}")} if note else {}


def _rank(verdict: tuple[str, str | None]) -> int:
    return VERDICT_RANK[verdict[0]]


def _held_back(h: dict, note: str | None) -> dict:
    return _label(h, "threat", None, malicious=False, severity="high", requires_ack=True, **_noted(h, note))


def _scr04_malicious(h: dict, facts: FileFacts) -> dict:
    verdict, note = min(_scr04_verdicts(facts), key=_rank)
    if verdict == FLOW:
        return _label(h, "threat", None, **_noted(h, note))
    return _held_back(h, note)


def _scr04(h: dict, facts: FileFacts) -> dict:
    return _scr04_malicious(h, facts) if h["malicious"] else _scr04_plain(h, facts)


def _scr07(h: dict, facts: FileFacts) -> dict:
    flows, _ = facts.decode()
    return _label(h, "threat", None) if h["line"] in flows else _held_back(h, DECODE_NOTE)


CLASSIFIERS = {"SCR-04": _scr04, "SCR-07": _scr07}


def _construct(h: dict, facts: FileFacts) -> str:
    rule = h["rule"]
    if rule == "SCR-02":
        return "config-env" if sweep.secret_class(facts.line(h["line"])) in LOCAL_SECRETS else "credential-store"
    if rule == "SCR-09":
        return "persistence" if PERSIST_TOOLS.search(facts.line(h["line"])) else "build-script"
    return CONSTRUCTS.get(rule, "unclassified")


def _script(ch: str) -> str | None:
    if unicodedata.category(ch)[0] not in "LM":
        return None
    cp = ord(ch)
    return next((name for lo, hi, name in JOINING_BLOCKS if lo <= cp <= hi), None)


def _joins_letters(line: str, i: int) -> bool:
    if line[i] not in JOINERS or not 0 < i < len(line) - 1:
        return False
    script = _script(line[i - 1])
    return script is not None and script == _script(line[i + 1])


def _hides_text(line: str) -> bool:
    return not line or any(not _joins_letters(line, m.start()) for m in sweep.INVISIBLE.finditer(line))


def _kept_inj01(h: dict, facts: FileFacts) -> bool:
    return _hides_text(facts.line(h["line"]))


def _kept_scr04(h: dict, facts: FileFacts) -> bool:
    return not h["malicious"] or bool(_scr04_verdicts(facts))


def _kept_scr07(h: dict, facts: FileFacts) -> bool:
    _, steps = facts.decode()
    return h["line"] in steps


KEEP_CHECKS = {"INJ-01": _kept_inj01, "SCR-04": _kept_scr04, "SCR-07": _kept_scr07}


def _kept(h: dict, facts: FileFacts) -> bool:
    check = KEEP_CHECKS.get(h["rule"])
    return check is None or check(h, facts)


def _is_threat(h: dict) -> bool:
    return h["malicious"] or h["rule"] in THREAT_RULES or (h["rule"] == "INJ-03" and h["severity"] == "high")


def classify(h: dict, facts: FileFacts) -> dict:
    special = CLASSIFIERS.get(h["rule"])
    if special:
        return special(h, facts)
    if _is_threat(h):
        return _label(h, "threat", None)
    return _label(h, "construct", _construct(h, facts))


def _opaque_hits(rel: str, data: bytes, text: str | None) -> list[dict]:
    kind = opaque.classify(rel, data, text)
    if not kind or kind[0] not in CONSTRUCTS:
        return []
    return [_label(supply.hit(kind[0], opaque.SEVERITY[kind[0]], rel, 0, kind[1]), "construct", "opaque-code")]


def _text_hits(rel: str, text: str | None, tree: frozenset) -> list[dict]:
    if text is None:
        return []
    facts = FileFacts(rel, _lines(text))
    return [classify(h, facts) for h in sweep.scan_file(rel, text, tree) if _kept(h, facts)]


def _product_role(role: str, dirs: tuple[str, ...], rel: str) -> bool:
    return role in PRODUCT_ROLES


def _fixture(role: str, dirs: tuple[str, ...], rel: str) -> bool:
    return any(d in FIXTURE_DIRS for d in dirs)


def _test(role: str, dirs: tuple[str, ...], rel: str) -> bool:
    return role == "test"


def _tooling(role: str, dirs: tuple[str, ...], rel: str) -> bool:
    return bool(dirs) and dirs[0] in TOOLING_DIRS


def _docs(role: str, dirs: tuple[str, ...], rel: str) -> bool:
    return any(d in DOCS_DIRS for d in dirs) or acquire_app.asset_kind(rel) == "copy"


def _unknown_role(role: str, dirs: tuple[str, ...], rel: str) -> bool:
    return role == "unknown"


PATH_CLASSES = (("product", _product_role), ("fixture", _fixture), ("test", _test), ("tooling", _tooling),
                ("docs", _docs), ("unknown", _unknown_role))


def _known_role(role) -> str | None:
    return role if isinstance(role, str) and role in ROLE_ORDER else None


def path_class(rel: str, role) -> str:
    known = _known_role(role)
    if known is None:
        return "unknown"
    dirs = tuple(rel.split("/")[:-1])
    return next((name for name, matches in PATH_CLASSES if matches(known, dirs, rel)), "product")


def _role_of(rel: str, roles: dict | None):
    return acquire_app.role(rel) if roles is None else roles.get(rel)


def file_hits(rel: str, data: bytes, tree: frozenset, roles: dict | None = None) -> list[dict]:
    text = sweep.as_text(data)
    given = _role_of(rel, roles)
    labels = {"role": _known_role(given) or "unknown", "path_class": path_class(rel, given)}
    return [{**h, **labels} for h in _opaque_hits(rel, data, text) + _text_hits(rel, text, tree)]


def _allowed(declared) -> frozenset:
    if declared is None:
        return NORMAL
    unknown = frozenset(declared) - DECLARABLE
    if unknown:
        raise ValueError(f"unknown declared capabilities: {', '.join(sorted(unknown))}")
    return frozenset(declared)


def _order(h: dict) -> tuple:
    return ROLE_ORDER.index(h["role"]), h["file"], h["line"], h["rule"]


def _permitted(h: dict, allowed: frozenset) -> bool:
    return h["class"] == "construct" and h["construct"] in allowed


def _pick(h: dict, keys: tuple) -> dict:
    return {k: h[k] for k in keys}


def _present(h: dict, keys: tuple) -> dict:
    return {k: h[k] for k in keys if k in h}


def _numbered(findings: list[dict]) -> list[dict]:
    return [{"id": f"app-{i:04d}", **_pick(f, FINDING_KEYS), **_present(f, OPTIONAL_FINDING_KEYS)}
            for i, f in enumerate(findings, 1)]


def _split(hits: list[dict], allowed: frozenset) -> tuple[list[dict], list[dict]]:
    ordered = sorted(hits, key=_order)
    facts = [_pick(h, FACT_KEYS) for h in ordered if _permitted(h, allowed)]
    return facts, _numbered([h for h in ordered if not _permitted(h, allowed)])


def _scan_file(rel: str, path: Path, tree: frozenset, roles: dict | None) -> tuple[list[dict], list[str]]:
    if path.stat().st_size > SCAN_BYTES:
        return [], [evidence.escape(rel)]
    return file_hits(rel, path.read_bytes(), tree, roles), []


def _scan_files(files: list[tuple[str, Path]], tree: frozenset, roles: dict | None) -> tuple[list[dict], list[str]]:
    results = [_scan_file(rel, path, tree, roles) for rel, path in files]
    return [h for found, _ in results for h in found], [r for _, skipped in results for r in skipped]


def _scan_tree(root: Path, roles: dict | None) -> tuple[int, list[dict], list[str]]:
    files = sweep.walk(root)
    hits, unscanned = _scan_files(files, frozenset(rel for rel, _ in files), roles)
    return len(files), hits, unscanned


def _construct_counts(hits: list[dict]) -> dict:
    return dict(sorted(Counter(h["construct"] for h in hits if h["class"] == "construct").items()))


def scan_app_tree(root: Path, declared_capabilities=None, roles: dict | None = None) -> dict:
    allowed = _allowed(declared_capabilities)
    count, hits, unscanned = _scan_tree(Path(root), roles)
    facts, findings = _split(hits, allowed)
    return {"files": count, "unscanned": unscanned, "constructs": _construct_counts(hits),
            "facts": facts, "findings": findings}


def _entries(root: Path):
    for d, dirs, names in os.walk(root, followlinks=False):
        yield from ((Path(d) / n, False) for n in dirs)
        yield from ((Path(d) / n, True) for n in names)


def _entry_problem(path: Path, rel: str, listed_as_file: bool) -> str | None:
    if path.is_symlink():
        return f"symlink in quarantine: {evidence.escape(rel)}"
    if listed_as_file and not path.is_file():
        return f"special file in quarantine: {evidence.escape(rel)}"
    return None


def _tree_files(root: Path) -> tuple[dict[str, Path], list[str]]:
    found, problems = {}, []
    for path, listed_as_file in _entries(root):
        rel = path.relative_to(root).as_posix()
        problem = _entry_problem(path, rel, listed_as_file)
        if problem:
            problems.append(problem)
        elif listed_as_file:
            found[rel] = path
    return found, problems


def _record_problem(rec: dict, path: Path) -> str | None:
    rel = evidence.escape(rec["path"])
    if rec.get("sha256") is None:
        return None if path.stat().st_size == rec.get("bytes") else f"file size changed after acquire: {rel}"
    return None if sha256_file(path) == rec["sha256"] else f"file changed after acquire: {rel}"


def _listed(records: list) -> dict[str, dict]:
    return {r["path"]: r for r in records if isinstance(r, dict) and isinstance(r.get("path"), str)}


def _set_problems(listed: dict, found: dict) -> list[str]:
    missing = [f"file missing after acquire: {evidence.escape(p)}" for p in sorted(set(listed) - set(found))]
    added = [f"file added after acquire: {evidence.escape(p)}" for p in sorted(set(found) - set(listed))]
    return missing + added


def verify_quarantine(root: Path, records: list) -> list[str]:
    found, problems = _tree_files(root)
    listed = _listed(records)
    changed = [_record_problem(listed[rel], found[rel]) for rel in sorted(set(listed) & set(found))]
    return problems + _set_problems(listed, found) + [p for p in changed if p]


def _load(t: task.Task, name: str, hint: str) -> authority.Trusted:
    path = t.c / name
    if not os.path.lexists(path):
        raise TriageError(f"no {name} in {t.c}: {hint}")
    return authority.trusted(t, path)


def _read(t: task.Task, name: str, hint: str) -> dict:
    return _load(t, name, hint).doc


def _list_of(data: dict, key: str) -> list:
    value = data.get(key)
    return value if isinstance(value, list) else []


def _capability(item) -> dict | None:
    if not isinstance(item, dict):
        return None
    keys = CAPABILITY_KEYS + tuple(k for k in OPTIONAL_CAPABILITY_KEYS if k in item)
    return {k: escaped(item.get(k)) for k in keys}


def _well_formed(capabilities: list) -> bool:
    if any(c is None or schema_errors(c, "app-triage", "capability") for c in capabilities):
        return False
    ids = [c["capability_id"] for c in capabilities]
    return len(set(ids)) == len(ids)


def _capabilities(caps: dict) -> list[dict]:
    if not isinstance(caps.get("capabilities"), list):
        raise TriageError("capabilities.json has no capabilities list")
    out = [_capability(c) for c in caps["capabilities"]]
    if not _well_formed(out):
        raise TriageError("capabilities.json holds a malformed or repeated capability")
    return out


def graph_units(doc: dict) -> list[dict]:
    units = doc.get("units")
    nodes = units.get("nodes") if isinstance(units, dict) else None
    return [n for n in nodes if isinstance(n, dict)] if isinstance(nodes, list) else []


def graph_matches(doc: dict, list_sha256: str, ids: list[str]) -> bool:
    nodes = sorted(str(n.get("capability_id")) for n in graph_units(doc))
    return doc.get("capability_list_sha256") == list_sha256 and nodes == sorted(ids)


def _current_graph(t: task.Task, caps_body: bytes, caps: dict) -> authority.Trusted | None:
    if not os.path.lexists(t.c / GRAPH):
        return None
    graph = _load(t, GRAPH, "")
    ids = [c.get("capability_id") for c in _list_of(caps, "capabilities") if isinstance(c, dict)]
    return graph if graph_matches(graph.doc, hashlib.sha256(caps_body).hexdigest(), ids) else None


def _cycles(t: task.Task, caps_body: bytes, caps: dict) -> dict:
    graph = _current_graph(t, caps_body, caps)
    if graph is None:
        return {"graph": False, "sha256": None, "items": []}
    cycles = graph.doc.get("cycles", [])
    if not isinstance(cycles, list):
        raise TriageError("graph.json has a cycles value that is not a list")
    return {"graph": True, "sha256": graph.sha256, "items": escaped(cycles)}


def _licence(inventory: dict) -> dict:
    lic = inventory.get("licence")
    if not isinstance(lic, dict):
        raise TriageError("inventory.json has no licence report")
    out = {k: escaped(lic.get(k)) for k in LICENCE_KEYS}
    out["operator_decision"] = out["class"] != "permissive" or out["flag"] is not None
    return out


def _kind_of(asset) -> str | None:
    return evidence.escape(asset["kind"]) if isinstance(asset, dict) and isinstance(asset.get("kind"), str) else None


def _assets(manifest: dict) -> dict:
    if not isinstance(manifest.get("assets"), list):
        raise TriageError("asset-manifest.json has no assets list")
    kinds = Counter(k for k in map(_kind_of, manifest["assets"]) if k)
    return {"manifest": "asset-manifest.json", "count": len(manifest["assets"]), "kinds": dict(sorted(kinds.items()))}


def _security(scan: dict, integrity: list[str], allowed: frozenset) -> dict:
    findings = scan["findings"]
    return {
        "counts": {s: sum(1 for f in findings if f["severity"] == s) for s in sweep.SEVERITIES},
        "malicious": sum(1 for f in findings if f["malicious"]),
        "acknowledge": [f["id"] for f in findings if f["requires_ack"]],
        "constructs": {k: {"count": n, "permitted": k in allowed} for k, n in scan["constructs"].items()},
        "findings": findings, "facts": len(scan["facts"]), "unscanned": scan["unscanned"],
        "integrity": integrity, "detail": DETAIL,
    }


def _reasons(security: dict) -> list[str]:
    reasons = []
    malicious = [f["id"] for f in security["findings"] if f["malicious"]]
    if malicious:
        reasons.append("malicious finding: " + ", ".join(malicious))
    if security["integrity"]:
        reasons.append("quarantine integrity: " + "; ".join(security["integrity"][:5]))
    return reasons


def _target(inventory: dict) -> dict:
    source = inventory.get("source") if isinstance(inventory.get("source"), dict) else {}
    return {"source_kind": escaped(source.get("kind")), "commit": escaped(source.get("commit")),
            "tree_sha256": escaped(inventory.get("tree_sha256"))}


def _language(inventory: dict) -> str | None:
    value = inventory.get("primary_language")
    return escaped(value) if isinstance(value, str) else None


def _dependencies(inventory: dict) -> dict:
    deps = _list_of(inventory, "dependencies")
    return {"count": len(deps), "items": escaped(deps)}


def _capability_list(body: bytes, caps: dict) -> dict:
    return {"path": "capabilities.json", "sha256": hashlib.sha256(body).hexdigest(),
            "count": len(_list_of(caps, "capabilities"))}


def _decided(t: task.Task) -> bool:
    return t.manifest.get("gate1") in ("approved", "stopped") or os.path.lexists(state.operator_root(t) / DECISION)


def _check_runnable(t: task.Task) -> None:
    if _decided(t):
        raise TriageError(f"task {t.id} has a GATE 1 decision; triage does not run again")
    if t.manifest.get("phase") in ("created", "refused", "failed"):
        raise TriageError(f"task {t.id} is in phase {t.manifest.get('phase')!r}: acquisition did not complete")


def _sweep(t: task.Task, inventory: dict) -> tuple[dict, dict]:
    q = t.c / "quarantine" / "src"
    if not q.is_dir():
        raise TriageError(f"no quarantine/src in {t.c}: {ACQUIRE_HINT}")
    integrity = verify_quarantine(q, _list_of(inventory, "files"))
    scan = valid(t.c / DETAIL, held(scan_app_tree(q, roles=_roles(inventory))), "app-triage", "scan")
    return scan, _security(scan, integrity, NORMAL)


def _roles(inventory: dict) -> dict:
    return {rel: record.get("role") for rel, record in _listed(_list_of(inventory, "files")).items()}


def _hold(f: dict) -> dict:
    if not f["malicious"] or f.get("path_class") not in HELD_CLASSES:
        return f
    return {**f, "malicious": False, "severity": "high", "requires_ack": True,
            "held": {"severity": f["severity"], "reason": HOLD_REASON.format(f["path_class"])}}


def held(scan: dict) -> dict:
    return {**scan, "findings": [_hold(f) for f in scan["findings"]]}


def _contents(t: task.Task, inventory: dict, caps_body: bytes, caps: dict) -> dict:
    return {
        "target": _target(inventory), "primary_language": _language(inventory),
        "capability_list": _capability_list(caps_body, caps), "capabilities": _capabilities(caps),
        "licence": _licence(inventory), "dependencies": _dependencies(inventory),
        "assets": _assets(_read(t, "asset-manifest.json", ACQUIRE_HINT)), "cycles": _cycles(t, caps_body, caps),
    }


def _coverage(inventory: dict, caps: dict, unscanned: list[str]) -> dict:
    cov = inventory.get("coverage") if isinstance(inventory.get("coverage"), dict) else {}
    lists = {k: escaped(_list_of(cov, k)) for k in COVERAGE_LISTS}
    return {"complete": cov.get("complete") is True and not unscanned, **lists, "unscanned": unscanned,
            "unknowns": escaped(_list_of(caps, "unknowns"))}


def _assessment(t: task.Task, inventory: dict, caps: dict) -> tuple[dict, dict]:
    scan, security = _sweep(t, inventory)
    audit = app_audit.read(t.c, security["findings"])
    reasons = _reasons(security) + app_audit.reasons(audit)
    return scan, {"status": ABORT if reasons else AWAITING, "reasons": reasons, "security": security,
                  "audit": audit, "coverage": _coverage(inventory, caps, security["unscanned"])}


def build_packet(t: task.Task) -> tuple[dict, dict]:
    _check_runnable(t)
    inventory = _read(t, "inventory.json", ACQUIRE_HINT)
    caps = _load(t, "capabilities.json", "run recreate capabilities first")
    contents = _contents(t, inventory, caps.body, caps.doc)
    scan, assessment = _assessment(t, inventory, caps.doc)
    packet = {"schema_version": 1, "task_id": t.id, "created": task.now(), **assessment, **contents}
    return scan, valid(t.c / PACKET, packet, "app-triage")


def trust_manifest(t: task.Task) -> task.Task:
    t.manifest = authority.trusted(t, t.c / task.MANIFEST).doc
    return t


def _run(t: task.Task) -> tuple[dict, str]:
    scan, packet = build_packet(trust_manifest(t))
    authority.record(t, t.c / DETAIL, scan)
    digest = authority.record(t, t.c / PACKET, packet)
    t.manifest["gate1"] = packet["status"]
    cmd_acquire.set_phase(t, AWAITING if packet["status"] == AWAITING else "aborted-gate-1")
    return packet, digest


def run(t: task.Task) -> tuple[dict, str]:
    with state.transition(t):
        return _run(state.load(str(t.c)))


def malicious_total(packet: dict) -> int:
    return packet["security"]["malicious"] + app_audit.malicious(packet["audit"])


def packet_json(packet: dict, digest: str) -> str:
    sec = packet["security"]
    return json.dumps({"status": packet["status"], "reasons": packet["reasons"], "packet": PACKET,
                       "packet_sha256": digest, "graph": packet["cycles"]["graph"],
                       "findings": len(sec["findings"]), "malicious": malicious_total(packet),
                       "acknowledge": sec["acknowledge"],
                       "licence": {"class": packet["licence"]["class"], "flag": packet["licence"]["flag"]}})
