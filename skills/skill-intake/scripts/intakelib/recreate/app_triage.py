from __future__ import annotations

import hashlib
import json
import os
import re
from collections import Counter
from pathlib import Path

from .. import evidence, opaque, schema, supply, sweep, task

SKILL = "app-recreate"
SCHEMAS = Path(__file__).resolve().parents[4] / SKILL / "schemas"
AWAITING, ABORT = "awaiting-operator", "abort"
PACKET = "gate1-packet.json"
DETAIL = "sweep/app-triage.json"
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

FLOW, UNKNOWN, CONTAINED = "flow", "unknown", "contained"
VALUE, ENV_ARG = "\x01", "\x02"
ROUNDS, MAX_NAMES, SPAWN_WINDOW, MAX_LINE = 64, 200, 5, 10000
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


class TriageError(task.TaskError):
    pass


def load_schema(name: str) -> dict:
    return task.read_json(SCHEMAS / f"{name}.schema.json")


def schema_errors(data, name: str, part: str | None = None) -> list[str]:
    root = load_schema(name)
    target = {"$ref": f"#/$defs/{part}", "$defs": root["$defs"]} if part else root
    return schema.validate(data, target)


def write_valid(path: Path, data: dict, name: str, part: str | None = None) -> None:
    errors = schema_errors(data, name, part)
    if errors:
        raise TriageError(f"internal error: {path.name} fails {name}.schema.json: {'; '.join(errors[:5])}")
    task.write_json(path, data)


def load_task(task_dir: str) -> task.Task:
    t = task.load(task_dir)
    if t.manifest.get("skill") != SKILL:
        raise TriageError(f"not an {SKILL} task: {t.c}")
    return t


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def escaped(value, depth: int = 0):
    if depth > DEPTH:
        return evidence.escape("[nested too deep]")
    if isinstance(value, str):
        return evidence.escape(value)
    if isinstance(value, list):
        return [escaped(v, depth + 1) for v in value]
    if isinstance(value, dict):
        return {evidence.escape(str(k)): escaped(v, depth + 1) for k, v in value.items()}
    return value


def _lines(text: str) -> list[str]:
    if text.startswith(sweep.BOM):
        text = text[1:]
    return [ln[:-1] if ln.endswith("\r") else ln for ln in text.split("\n")]


def _names_pattern(names: set[str]) -> re.Pattern | None:
    if not names:
        return None
    alt = "|".join(re.escape(n) for n in sorted(names))
    return re.compile(
        r"\b(?:" + alt + r")\b(?!\s*=(?!=))"
        r"(?:\s*\.\s*(?:get|copy|items|keys|values)\s*\([^()\n]*\)|\s*\[[^\[\]()\n]*\])*"
    )


def _mark(text: str, names: re.Pattern | None) -> str:
    text = sweep.WHOLE_ENV.sub(VALUE, text)
    return names.sub(VALUE, text) if names else text


def _sentinel(text: str, spawn: bool) -> str:
    return ENV_KEYWORD.sub(lambda m: m.group(1) + ENV_ARG, text) if spawn else text


def _targets(line: str) -> tuple[list[str], str]:
    targets, rhs = [], line
    m = sweep.ASSIGN.match(rhs)
    while m:
        targets.append(m.group(1))
        rhs = rhs[m.end():]
        m = sweep.ASSIGN.match(rhs)
    stripped = rhs.rstrip()
    if targets and (stripped.endswith(",") or rhs.count(")") > rhs.count("(")):
        return [], line
    return targets, rhs


def _bound(rhs: str, names: re.Pattern | None, spawn: bool) -> tuple[str, bool]:
    rest = SINKS.sub("", _mark(_sentinel(rhs, spawn), names))
    if VALUE not in rest:
        return CONTAINED, False
    if CALL.search(rest.replace(VALUE, " ")):
        return UNKNOWN, False
    return CONTAINED, True


def _use(line: str, names: re.Pattern | None, spawn: bool) -> tuple[str, list[str]]:
    if len(line) > MAX_LINE:
        held = sweep.WHOLE_ENV.search(line) or (names and names.search(line))
        return (UNKNOWN if held else CONTAINED), []
    if VALUE not in _mark(line, names):
        return CONTAINED, []
    if sweep.NETWORK.search(line):
        return FLOW, []
    targets, rhs = _targets(line)
    if targets:
        verdict, binds = _bound(rhs, names, spawn)
        return verdict, targets if binds else []
    marked = _mark(_sentinel(line, spawn), names)
    loop = FOR_BIND.match(marked)
    if loop:
        return CONTAINED, [n.strip() for n in loop.group(1).split(",")]
    return (CONTAINED if VALUE not in SINKS.sub("", marked) else UNKNOWN), []


def _spawn_near(lines: list[tuple[int, str]]) -> list[bool]:
    hits = [bool(SPAWN.search(t)) for _, t in lines]
    return [any(hits[max(0, i - SPAWN_WINDOW):i + 1]) for i in range(len(lines))]


def _pass(lines: list[tuple[int, str]], names: set[str], spawn: list[bool]) -> tuple[list[str], set[str]]:
    pattern = _names_pattern(names)
    verdicts, found = [], set()
    for (_, line), near in zip(lines, spawn):
        verdict, binds = _use(line, pattern, near)
        verdicts.append(verdict)
        found.update(binds)
    return verdicts, found


def _worst(verdicts: list[str]) -> str:
    for v in (FLOW, UNKNOWN):
        if v in verdicts:
            return v
    return CONTAINED


def environment_flow(lines: list[tuple[int, str]]) -> str:
    names: set[str] = set()
    spawn = _spawn_near(lines)
    for _ in range(ROUNDS):
        verdicts, found = _pass(lines, names, spawn)
        if found <= names:
            return _worst(verdicts)
        names |= found
        if len(names) > MAX_NAMES:
            return UNKNOWN
    return UNKNOWN


def _unit_verdict(unit, others_network: bool) -> str | None:
    if not any(sweep.WHOLE_ENV.search(t) for _, t in unit.lines):
        return None
    if any(sweep.NETWORK.search(t) for _, t in unit.lines):
        return environment_flow(unit.lines)
    return UNKNOWN if others_network and not unit.inline else None


def exfil_verdict(rel: str, lines: list[str]) -> str:
    src = sweep.Source(rel, rel.rsplit("/", 1)[-1], lines)
    units, _ = sweep.code_units(src)
    networked = [i for i, u in enumerate(units)
                 if not u.inline and any(sweep.NETWORK.search(t) for _, t in u.lines)]
    verdicts = []
    for i, unit in enumerate(units):
        verdict = _unit_verdict(unit, any(j != i for j in networked))
        if verdict:
            verdicts.append(verdict)
    return _worst(verdicts) if verdicts else UNKNOWN


class FileFacts:
    def __init__(self, rel: str, lines: list[str]) -> None:
        self.rel = rel
        self.lines = lines
        self.classes = {c for c in (sweep.secret_class(ln) for ln in lines) if c}
        self._exfil: str | None = None

    def line(self, n: int) -> str:
        return self.lines[n - 1] if 0 < n <= len(self.lines) else ""

    def exfil(self) -> str:
        if self._exfil is None:
            self._exfil = exfil_verdict(self.rel, self.lines)
        return self._exfil


def _label(h: dict, cls: str, construct: str | None, **extra) -> dict:
    return {**h, "class": cls, "construct": construct, "requires_ack": False, **extra}


def _scr04(h: dict, facts: FileFacts) -> dict:
    if not h["malicious"]:
        if "ghtoken" in facts.classes:
            return _label(h, "construct", "credential-store")
        return _label(h, "construct", "credential-use")
    if facts.classes & STORED_SECRETS:
        return _label(h, "threat", None)
    verdict = facts.exfil()
    if verdict == CONTAINED:
        return _label(h, "threat", None, malicious=False, severity="high", requires_ack=True)
    note = "the environment reaches a network call" if verdict == FLOW else "the flow cannot be decided"
    return _label(h, "threat", None, evidence=evidence.untrusted(f"{note}: {h['evidence']['untrusted']}"))


def _construct(h: dict, facts: FileFacts) -> str:
    rule = h["rule"]
    if rule == "SCR-02":
        return "config-env" if sweep.secret_class(facts.line(h["line"])) in LOCAL_SECRETS else "credential-store"
    if rule == "SCR-09":
        return "persistence" if PERSIST_TOOLS.search(facts.line(h["line"])) else "build-script"
    return CONSTRUCTS.get(rule, "unclassified")


def classify(h: dict, facts: FileFacts) -> dict:
    if h["rule"] == "SCR-04":
        return _scr04(h, facts)
    if h["malicious"] or h["rule"] in THREAT_RULES or (h["rule"] == "INJ-03" and h["severity"] == "high"):
        return _label(h, "threat", None)
    return _label(h, "construct", _construct(h, facts))


def file_hits(rel: str, data: bytes, tree: frozenset) -> list[dict]:
    text = sweep.as_text(data)
    kind = opaque.classify(rel, data, text)
    out = []
    if kind and kind[0] in CONSTRUCTS:
        out.append(_label(supply.hit(kind[0], opaque.SEVERITY[kind[0]], rel, 0, kind[1]), "construct", "opaque-code"))
    if text is None:
        return out
    facts = FileFacts(rel, _lines(text))
    return out + [classify(h, facts) for h in sweep.scan_file(rel, text, tree)]


def _allowed(declared) -> frozenset:
    if declared is None:
        return NORMAL
    declared = frozenset(declared)
    unknown = declared - DECLARABLE
    if unknown:
        raise ValueError(f"unknown declared capabilities: {', '.join(sorted(unknown))}")
    return declared


def _split(hits: list[dict], allowed: frozenset) -> tuple[list[dict], list[dict]]:
    facts, findings = [], []
    for h in sorted(hits, key=lambda h: (h["file"], h["line"], h["rule"])):
        if h["class"] == "construct" and h["construct"] in allowed:
            facts.append({k: h[k] for k in ("rule", "construct", "file", "line", "evidence")})
        else:
            findings.append(h)
    keys = ("rule", "severity", "malicious", "class", "construct", "requires_ack", "file", "line", "evidence")
    return facts, [{"id": f"app-{i:04d}", **{k: f[k] for k in keys}} for i, f in enumerate(findings, 1)]


def scan_app_tree(root: Path, declared_capabilities=None) -> dict:
    allowed = _allowed(declared_capabilities)
    files = sweep.walk(Path(root))
    tree = frozenset(rel for rel, _ in files)
    hits, unscanned = [], []
    for rel, path in files:
        if path.stat().st_size > SCAN_BYTES:
            unscanned.append(evidence.escape(rel))
            continue
        hits.extend(file_hits(rel, path.read_bytes(), tree))
    facts, findings = _split(hits, allowed)
    constructs = Counter(h["construct"] for h in hits if h["class"] == "construct")
    return {"files": len(files), "unscanned": unscanned, "constructs": dict(sorted(constructs.items())),
            "facts": facts, "findings": findings}


def _tree_files(root: Path) -> tuple[dict[str, Path], list[str]]:
    found, problems = {}, []
    for d, dirs, names in os.walk(root, followlinks=False):
        for name in sorted(dirs + names):
            p = Path(d) / name
            rel = p.relative_to(root).as_posix()
            if p.is_symlink():
                problems.append(f"symlink in quarantine: {evidence.escape(rel)}")
            elif name in names and not p.is_file():
                problems.append(f"special file in quarantine: {evidence.escape(rel)}")
            elif name in names:
                found[rel] = p
    return found, problems


def _record_problem(rec: dict, path: Path) -> str | None:
    rel = evidence.escape(rec["path"])
    if rec.get("sha256") is None:
        return None if path.stat().st_size == rec.get("bytes") else f"file size changed after acquire: {rel}"
    return None if sha256_file(path) == rec["sha256"] else f"file changed after acquire: {rel}"


def verify_quarantine(root: Path, records: list[dict]) -> list[str]:
    found, problems = _tree_files(root)
    listed = {r["path"]: r for r in records if isinstance(r, dict) and isinstance(r.get("path"), str)}
    problems += [f"file missing after acquire: {evidence.escape(p)}" for p in sorted(set(listed) - set(found))]
    problems += [f"file added after acquire: {evidence.escape(p)}" for p in sorted(set(found) - set(listed))]
    for rel in sorted(set(listed) & set(found)):
        problem = _record_problem(listed[rel], found[rel])
        if problem:
            problems.append(problem)
    return problems


def _read(c: Path, name: str, hint: str) -> dict:
    path = c / name
    if not path.is_file():
        raise TriageError(f"no {name} in {c}: {hint}")
    try:
        data = task.read_json(path)
    except (ValueError, UnicodeDecodeError) as e:
        raise TriageError(f"{name} is not valid JSON: {e}") from None
    if not isinstance(data, dict):
        raise TriageError(f"{name} is not a JSON object")
    return data


def _capabilities(caps: dict) -> list[dict]:
    items = caps.get("capabilities")
    if not isinstance(items, list):
        raise TriageError("capabilities.json has no capabilities list")
    keys = ("capability_id", "title", "summary", "depends_on", "unknowns", "asset_slots", "decision")
    out = [{k: escaped(c.get(k)) for k in keys} for c in items if isinstance(c, dict)]
    bad = any(schema_errors(c, "app-triage", "capability") for c in out)
    ids = [c["capability_id"] for c in out]
    if len(out) != len(items) or bad or len(set(ids)) != len(ids):
        raise TriageError("capabilities.json holds a malformed or repeated capability")
    return out


def _cycles(c: Path) -> dict:
    if not (c / "graph.json").is_file():
        return {"graph": False, "items": []}
    cycles = _read(c, "graph.json", "").get("cycles", [])
    if not isinstance(cycles, list):
        raise TriageError("graph.json has a cycles value that is not a list")
    return {"graph": True, "items": escaped(cycles)}


def _licence(inventory: dict) -> dict:
    lic = inventory.get("licence")
    if not isinstance(lic, dict):
        raise TriageError("inventory.json has no licence report")
    keys = ("class", "spdx", "flag", "files", "notices")
    out = {k: escaped(lic.get(k)) for k in keys}
    out["operator_decision"] = out["class"] != "permissive" or out["flag"] is not None
    return out


def _assets(manifest: dict) -> dict:
    items = manifest.get("assets")
    if not isinstance(items, list):
        raise TriageError("asset-manifest.json has no assets list")
    kinds = Counter(evidence.escape(a["kind"]) for a in items if isinstance(a, dict) and isinstance(a.get("kind"), str))
    return {"manifest": "asset-manifest.json", "count": len(items), "kinds": dict(sorted(kinds.items()))}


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


def _check_runnable(t: task.Task) -> None:
    if t.manifest.get("gate1") in ("approved", "stopped"):
        raise TriageError(f"task {t.id} has a GATE 1 decision ({t.manifest['gate1']}); triage does not run again")
    if t.manifest.get("phase") in ("created", "refused", "failed"):
        raise TriageError(f"task {t.id} is in phase {t.manifest.get('phase')!r}: acquisition did not complete")


def build_packet(t: task.Task) -> dict:
    c = t.c
    _check_runnable(t)
    q = c / "quarantine" / "src"
    if not q.is_dir():
        raise TriageError(f"no quarantine/src in {c}: run recreate acquire first")
    inventory = _read(c, "inventory.json", "run recreate acquire first")
    caps = _read(c, "capabilities.json", "run recreate capabilities first")
    assets = _assets(_read(c, "asset-manifest.json", "run recreate acquire first"))
    records = inventory.get("files") if isinstance(inventory.get("files"), list) else []
    integrity = verify_quarantine(q, records)
    scan = scan_app_tree(q)
    write_valid(c / DETAIL, scan, "app-triage", "scan")
    security = _security(scan, integrity, NORMAL)
    reasons = _reasons(security)
    deps = inventory.get("dependencies") if isinstance(inventory.get("dependencies"), list) else []
    language = inventory.get("primary_language")
    return {
        "schema_version": 1, "task_id": t.id, "created": task.now(),
        "status": ABORT if reasons else AWAITING, "reasons": reasons, "target": _target(inventory),
        "primary_language": escaped(language) if isinstance(language, str) else None,
        "capability_list": {"path": "capabilities.json", "sha256": sha256_file(c / "capabilities.json"),
                            "count": len(caps.get("capabilities") or [])},
        "capabilities": _capabilities(caps), "licence": _licence(inventory),
        "dependencies": {"count": len(deps), "items": escaped(deps)}, "assets": assets,
        "security": security, "cycles": _cycles(c),
    }


def run(t: task.Task) -> dict:
    packet = build_packet(t)
    write_valid(t.c / PACKET, packet, "app-triage")
    t.manifest["gate1"] = packet["status"]
    task.set_phase(t, AWAITING if packet["status"] == AWAITING else "aborted-gate-1")
    return packet


def packet_json(packet: dict) -> str:
    sec = packet["security"]
    return json.dumps({"status": packet["status"], "reasons": packet["reasons"], "packet": PACKET,
                       "findings": len(sec["findings"]), "malicious": sec["malicious"],
                       "acknowledge": sec["acknowledge"],
                       "licence": {"class": packet["licence"]["class"], "flag": packet["licence"]["flag"]}})
