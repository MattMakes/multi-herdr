from __future__ import annotations

import hashlib
import json
import os
import re
import stat
from collections import Counter
from pathlib import Path, PurePosixPath
from typing import NamedTuple

from . import app_scan


class Limits(NamedTuple):
    document_bytes: int
    documents: int
    operations: int
    depth: int


DEFAULT_LIMITS = Limits(4 * 1024 * 1024, 256, 10000, app_scan.MAX_DEPTH)
SNIFF_BYTES = 4096
MAX_REF_HOPS = 8
METHODS = ("get", "put", "post", "delete", "options", "head", "patch", "trace")
JSON_SUFFIXES = frozenset((".json",))
YAML_SUFFIXES = frozenset((".yaml", ".yml"))
SDL_SUFFIXES = frozenset((".graphql", ".graphqls", ".gql"))
JSON_MARK = re.compile(rb'"(?:openapi|swagger)"\s*:')
YAML_MARK = re.compile(rb"^openapi:[ \t]*['\"]?3\.", re.M)
EDITS_FILE = "contracts-edits.json"
AUTHOR = "recreate contracts"
YAML_REASON = "an OpenAPI YAML document is listed and not read"
SWAGGER_REASON = "Swagger 2.0 is not read"
ROOT_KINDS = ("query", "mutation", "subscription")
DEFAULT_ROOTS = {"query": "Query", "mutation": "Mutation", "subscription": "Subscription"}
TYPE_KEYWORDS = frozenset(("type", "interface", "input", "enum", "union", "scalar"))
BODY_STOPS = TYPE_KEYWORDS | {"schema", "extend", "directive", "{"}
SDL_TOKEN = re.compile(r'"""[\s\S]*?"""|"(?:\\.|[^"\\\n])*"|#[^\n]*|[A-Za-z_]\w*|\.\.\.|[^\s,]')
NAME = re.compile(r"[A-Za-z_]\w*\Z")
OPENERS = {"{": "}", "(": ")", "[": "]"}
CLOSERS = frozenset(OPENERS.values())
UNBALANCED = "the brackets do not balance"


class SourceChanged(ValueError):
    pass


class _Damaged(ValueError):
    pass


def _safe_parts(rel: str) -> list[str] | None:
    parts = rel.split("/")
    return None if any(p in ("", ".", "..") for p in parts) else parts


def _regular(fd: int, limit: int) -> bytes | None:
    with os.fdopen(fd, "rb") as fh:
        return fh.read(limit) if stat.S_ISREG(os.fstat(fh.fileno()).st_mode) else None


def _take(root: Path, rel: str, limit: int) -> bytes | None:
    parts = _safe_parts(rel)
    if parts is None:
        return None
    try:
        return _regular(os.open(root.joinpath(*parts), os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), limit)
    except OSError:
        return None


def _load(root: Path, record: dict, limits: Limits) -> tuple[bytes, bool]:
    if record.get("sha256") is None or record.get("bytes", 0) > limits.document_bytes:
        return _take(root, record["path"], SNIFF_BYTES) or b"", False
    data = _take(root, record["path"], limits.document_bytes + 1)
    if data is None or hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise SourceChanged(f"{record['path']} in the quarantine differs from its inventory record; "
                            "contracts reads only the acquired bytes")
    return data, True


def _entry(path: str, kind: str, fmt: str, status: str, reason: str | None = None) -> dict:
    return {"path": path, "kind": kind, "format": fmt, "status": status, "reason": reason, "version": None}


def _json_entry(path: str, status: str, reason: str | None = None) -> dict:
    return _entry(path, "openapi", "json", status, reason)


def _sdl_entry(path: str, status: str, reason: str | None = None) -> dict:
    return _entry(path, "graphql", "sdl", status, reason)


def _over(limits: Limits) -> str:
    return f"the document is over the size limit of {limits.document_bytes} bytes"


def _unique(pairs: list[tuple[str, object]]) -> dict:
    if len({k for k, _ in pairs}) != len(pairs):
        raise _Damaged("the document repeats a key")
    return dict(pairs)


def _json_reason(e: Exception) -> str:
    if isinstance(e, RecursionError):
        return "the document nests deeper than the parser allows"
    if isinstance(e, json.JSONDecodeError):
        return f"not valid JSON: {e.msg} at line {e.lineno}"
    return str(e)


def _parse_json(data: bytes) -> object:
    try:
        doc = json.loads(data.decode("utf-8"), object_pairs_hook=_unique)
        app_scan.require_shallow(doc)
        return doc
    except (RecursionError, ValueError) as e:
        raise _Damaged(_json_reason(e)) from None


def _object(value, what: str) -> dict:
    if not isinstance(value, dict):
        raise _Damaged(f"{what} is not an object")
    return value


def _array(value, what: str) -> list:
    if not isinstance(value, list):
        raise _Damaged(f"{what} is not an array")
    return value


def _pointer(doc: dict, ref: str):
    node = doc
    for raw in ref[2:].split("/"):
        key = raw.replace("~1", "/").replace("~0", "~")
        if not isinstance(node, dict) or key not in node:
            return None
        node = node[key]
    return node


def _is_ref(node) -> bool:
    return isinstance(node, dict) and "$ref" in node


def _follow(doc: dict, ref) -> object:
    return _pointer(doc, ref) if isinstance(ref, str) and ref.startswith("#/") else None


def _resolve(doc: dict, node: dict) -> tuple[dict | None, object]:
    first = node.get("$ref")
    for _ in range(MAX_REF_HOPS + 1):
        if not _is_ref(node):
            break
        node = _follow(doc, node["$ref"])
    return (node, None) if isinstance(node, dict) and not _is_ref(node) else (None, first)


def _parameter(param: dict) -> dict:
    name, place = param.get("name"), param.get("in")
    if not isinstance(name, str) or not isinstance(place, str):
        raise _Damaged("a parameter has no name or no in")
    return {"name": name, "in": place, "required": param.get("required") is True}


class _Params(NamedTuple):
    found: dict
    unresolved: list


def _collect(doc: dict, items, into: _Params, what: str) -> None:
    for raw in _array(items, what):
        param, ref = _resolve(doc, _object(raw, f"a parameter of {what}"))
        if param is None:
            into.unresolved.append(str(ref))
            continue
        p = _parameter(param)
        into.found[(p["name"], p["in"])] = p


class _At(NamedTuple):
    doc: dict
    document: str
    path: str
    item: dict


def _parameters(at: _At, operation: dict, where: str) -> _Params:
    out = _Params({}, [])
    _collect(at.doc, at.item.get("parameters", []), out, where)
    _collect(at.doc, operation.get("parameters", []), out, where)
    return out


def _group(tags: list, path: str) -> tuple[str, str]:
    if tags:
        return str(tags[0]), "tag"
    segment = next((s for s in path.split("/") if s and not s.startswith("{")), None)
    return (segment, "path") if segment else ("root", "root")


def _tags(operation: dict, where: str) -> list:
    tags = _array(operation.get("tags", []), f"tags of {where}")
    if not all(isinstance(t, str) for t in tags):
        raise _Damaged(f"a tag of {where} is not a string")
    return tags


def _naming(operation: dict, path: str, where: str) -> dict:
    op_id = operation.get("operationId")
    group, source = _group(_tags(operation, where), path)
    return {"operation_id": op_id if isinstance(op_id, str) else None, "group": group, "group_source": source}


def _shape(at: _At, operation: dict, where: str) -> dict:
    params = _parameters(at, operation, where)
    responses = _object(operation.get("responses", {}), f"responses of {where}")
    return {"parameters": list(params.found.values()), "unresolved_refs": params.unresolved,
            "request_body": "requestBody" in operation, "responses": sorted(map(str, responses))}


def _operation(at: _At, method: str) -> dict:
    where = f"{method} {at.path}"
    operation = _object(at.item[method], where)
    return {"document": at.document, "method": method, "path": at.path,
            **_naming(operation, at.path, where), **_shape(at, operation, where)}


def openapi_operations(doc: dict, document: str) -> list[dict]:
    paths = _object(doc.get("paths", {}), "paths")
    out = []
    for path in sorted(paths):
        at = _At(doc, document, path, _object(paths[path], f"the path item {path}"))
        out += [_operation(at, m) for m in METHODS if m in at.item]
    return out


def _sdl_tokens(text: str) -> list[str]:
    tokens = SDL_TOKEN.findall(text)
    if '"' in tokens:
        raise _Damaged("a string is not closed")
    return [t for t in tokens if not t.startswith(('"', "#"))]


class _Brackets:
    def __init__(self, tokens: list[str], limit: int) -> None:
        self.tokens, self.limit = tokens, limit
        self.stack: list[int] = []
        self.depths: list[int] = []
        self.match: dict[int, int] = {}

    def _close(self, i: int) -> None:
        if not self.stack or OPENERS[self.tokens[self.stack[-1]]] != self.tokens[i]:
            raise _Damaged(UNBALANCED)
        self.match[self.stack.pop()] = i

    def _open(self, i: int) -> None:
        self.stack.append(i)
        if len(self.stack) > self.limit:
            raise _Damaged(f"the brackets nest deeper than {self.limit} levels")

    def feed(self, i: int) -> None:
        if self.tokens[i] in CLOSERS:
            self._close(i)
        self.depths.append(len(self.stack))
        if self.tokens[i] in OPENERS:
            self._open(i)


def _depths(tokens: list[str], limit: int) -> tuple[list[int], dict[int, int]]:
    brackets = _Brackets(tokens, limit)
    for i in range(len(tokens)):
        brackets.feed(i)
    if brackets.stack:
        raise _Damaged(UNBALANCED)
    return brackets.depths, brackets.match


class _Sdl(NamedTuple):
    tokens: list[str]
    depths: list[int]
    match: dict[int, int]


def _body(sdl: _Sdl, start: int) -> int | None:
    stops = (j for j in range(start, len(sdl.tokens)) if sdl.depths[j] == 0 and sdl.tokens[j] in BODY_STOPS)
    j = next(stops, None)
    return j if j is not None and sdl.tokens[j] == "{" else None


def _inside(sdl: _Sdl, open_at: int) -> range:
    return range(open_at + 1, sdl.match[open_at])


def _is_name(sdl: _Sdl, i: int) -> bool:
    return i < len(sdl.tokens) and NAME.match(sdl.tokens[i]) is not None


def _arguments(sdl: _Sdl, open_at: int) -> list[str]:
    level = sdl.depths[open_at] + 1
    return [sdl.tokens[k] for k in _inside(sdl, open_at)
            if sdl.depths[k] == level and _is_name(sdl, k) and sdl.tokens[k + 1] == ":"]


def _is_field(sdl: _Sdl, k: int, level: int) -> bool:
    return (sdl.depths[k] == level and _is_name(sdl, k) and sdl.tokens[k + 1] in ("(", ":")
            and sdl.tokens[k - 1] not in ("@", ":"))


def _fields(sdl: _Sdl, open_at: int) -> list[tuple[str, list[str]]]:
    level = sdl.depths[open_at] + 1
    return [(sdl.tokens[k], _arguments(sdl, k + 1) if sdl.tokens[k + 1] == "(" else [])
            for k in _inside(sdl, open_at) if _is_field(sdl, k, level)]


def _is_pair(sdl: _Sdl, k: int) -> bool:
    return sdl.tokens[k] in ROOT_KINDS and sdl.tokens[k + 1] == ":" and _is_name(sdl, k + 2)


def _schema_roots(sdl: _Sdl, at: int) -> dict[str, str]:
    open_at = _body(sdl, at + 1)
    found = [k for k in _inside(sdl, open_at) if _is_pair(sdl, k)] if open_at is not None else []
    return {sdl.tokens[k]: sdl.tokens[k + 2] for k in found}


class SdlFile(NamedTuple):
    types: list[tuple[str, str]]
    fields: dict[str, list[tuple[str, list[str]]]]
    roots: list[dict[str, str]]


def _definition(sdl: _Sdl, i: int, out: SdlFile) -> None:
    keyword, name = sdl.tokens[i], sdl.tokens[i + 1]
    if i == 0 or sdl.tokens[i - 1] != "extend":
        out.types.append((name, keyword))
    open_at = _body(sdl, i + 2)
    if open_at is not None and keyword == "type":
        out.fields.setdefault(name, []).extend(_fields(sdl, open_at))


def _top(sdl: _Sdl, i: int, out: SdlFile) -> None:
    if sdl.tokens[i] == "schema":
        out.roots.append(_schema_roots(sdl, i))
    elif sdl.tokens[i] in TYPE_KEYWORDS and _is_name(sdl, i + 1):
        _definition(sdl, i, out)


def parse_sdl(text: str, limit: int) -> SdlFile:
    tokens = _sdl_tokens(text)
    sdl = _Sdl(tokens, *_depths(tokens, limit))
    out = SdlFile([], {}, [])
    for i in (i for i, depth in enumerate(sdl.depths) if depth == 0):
        _top(sdl, i, out)
    return out


def id_form(group: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", group.lower()).strip("-")


class Match(NamedTuple):
    kind: str
    capability_id: str | None
    candidates: int


def match_group(group: str, ids: list[str]) -> Match:
    want = id_form(group)
    if want and want in ids:
        return Match("exact", want, 1)
    found = [i for i in ids if want and i.endswith(f"-{want}")]
    if len(found) == 1:
        return Match("suffix", found[0], 1)
    return Match("ambiguous" if found else "none", None, len(found))


def _statuses(op: dict) -> str:
    return ", ".join(op["responses"]) or "none"


def behavior(op: dict) -> str:
    return (f"Given the declared operation {op['method'].upper()} {op['path']}, when a client calls it, "
            f"then the service answers with a declared status: {_statuses(op)}.")


def criterion(op: dict) -> str:
    params = ", ".join(f"{p['name']} ({p['in']})" for p in op["parameters"]) or "none"
    return (f"{op['method'].upper()} {op['path']} accepts the declared parameters {params} "
            f"and answers only the declared statuses {_statuses(op)}.")


class Found(NamedTuple):
    entry: dict
    operations: tuple = ()
    sdl: SdlFile | None = None


def _version_reason(version) -> str:
    return f"OpenAPI version {str(version)[:32]!r} is not read"


def _operations_found(path: str, version: str, doc: dict) -> Found:
    try:
        operations = tuple(openapi_operations(doc, path))
    except _Damaged as e:
        return Found(_json_entry(path, "damaged", str(e)))
    return Found({**_json_entry(path, "read"), "version": version}, operations)


def _openapi3(path: str, doc: dict) -> Found:
    version = doc["openapi"]
    if isinstance(version, str) and version.startswith("3."):
        return _operations_found(path, version, doc)
    return Found(_json_entry(path, "not_read", _version_reason(version)))


def _openapi_found(path: str, doc: dict) -> Found | None:
    if "openapi" in doc:
        return _openapi3(path, doc)
    return Found(_json_entry(path, "not_read", SWAGGER_REASON)) if "swagger" in doc else None


def _parsed_json(path: str, data: bytes) -> Found | None:
    try:
        doc = _parse_json(data)
    except _Damaged as e:
        return Found(_json_entry(path, "damaged", str(e)))
    return _openapi_found(path, doc) if isinstance(doc, dict) else None


def _read_json(path: str, data: bytes, whole: bool, limits: Limits) -> Found | None:
    if not JSON_MARK.search(data):
        return None
    return _parsed_json(path, data) if whole else Found(_json_entry(path, "not_read", _over(limits)))


def _read_yaml(path: str, data: bytes, whole: bool, limits: Limits) -> Found | None:
    return Found(_entry(path, "openapi", "yaml", "not_read", YAML_REASON)) if YAML_MARK.search(data) else None


def _utf8(data: bytes) -> str:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        raise _Damaged("the document is not UTF-8") from None


def _parsed_sdl(path: str, data: bytes, limit: int) -> Found:
    try:
        return Found(_sdl_entry(path, "read"), sdl=parse_sdl(_utf8(data), limit))
    except _Damaged as e:
        return Found(_sdl_entry(path, "damaged", str(e)))


def _read_sdl(path: str, data: bytes, whole: bool, limits: Limits) -> Found:
    return _parsed_sdl(path, data, limits.depth) if whole else Found(_sdl_entry(path, "not_read", _over(limits)))


READERS = ((JSON_SUFFIXES, _read_json), (YAML_SUFFIXES, _read_yaml), (SDL_SUFFIXES, _read_sdl))


def _reader(path: str):
    suffix = PurePosixPath(path).suffix.lower()
    return next((read for suffixes, read in READERS if suffix in suffixes), None)


def _documents(root: Path, files: list[dict], limits: Limits) -> tuple[list[Found], bool]:
    out: list[Found] = []
    for record in sorted(files, key=lambda f: f["path"]):
        read = _reader(record["path"])
        hit = read(record["path"], *_load(root, record, limits), limits) if read else None
        if hit and len(out) == limits.documents:
            return out, True
        if hit:
            out.append(hit)
    return out, False


class Cut(NamedTuple):
    kept: object
    hit: bool


def _cut(items: list, limit: int) -> Cut:
    return Cut(items[:limit], len(items) > limit)


def _roots(found: list[Found]) -> dict:
    declared = [roots for f in found for roots in f.sdl.roots]
    merged = {k: v for roots in declared for k, v in roots.items()} if declared else DEFAULT_ROOTS
    return {kind: merged.get(kind) for kind in ROOT_KINDS}


def _types(found: list[Found]) -> list[dict]:
    types: dict[str, dict] = {}
    for f in found:
        for name, kind in f.sdl.types:
            types.setdefault(name, {"name": name, "kind": kind, "document": f.entry["path"]})
    return sorted(types.values(), key=lambda t: t["name"])


def _owner_fields(found: list[Found]) -> dict[str, list]:
    fields: dict[str, list] = {}
    for f in found:
        for owner, rows in f.sdl.fields.items():
            fields.setdefault(owner, []).extend((name, args, f.entry["path"]) for name, args in rows)
    return fields


def _as_operations(kind: str, rows: list) -> list[dict]:
    return [{"kind": kind, "name": name, "arguments": args, "document": path} for name, args, path in rows]


def _root_operations(roots: dict, fields: dict[str, list]) -> list[dict]:
    ops = [op for kind, root in roots.items() if root for op in _as_operations(kind, fields.get(root, []))]
    return sorted(ops, key=lambda o: (o["kind"], o["name"], o["document"]))


def _graphql(found: list[Found], limit: int) -> Cut:
    roots = _roots(found)
    ops = _cut(_root_operations(roots, _owner_fields(found)), limit)
    types = _cut(_types(found), limit)
    return Cut({"roots": roots, "operations": ops.kept, "types": types.kept}, ops.hit or types.hit)


def _group_unknown(group: str, match: Match) -> str:
    if match.kind == "ambiguous":
        return f"group {group}: {match.candidates} capabilities match; no proposal"
    return f"group {group}: no capability matches; no proposal"


def _groups(ops: list[dict], ids: list[str]) -> tuple[list[dict], list[str], dict | None]:
    counts = Counter(op["group"] for op in ops)
    matches = {group: match_group(group, ids) for group in sorted(counts)}
    rows = [{"group": g, "operations": counts[g], "match": m.kind, "capability_id": m.capability_id}
            for g, m in matches.items()]
    return rows, [_group_unknown(g, m) for g, m in matches.items() if not m.capability_id], _edits(ops, rows)


def _rules(cid: str, ops: list[dict]) -> dict:
    groups = sorted({op["group"] for op in ops})
    return {"op": "rules", "capability_id": cid,
            "behaviors": list(dict.fromkeys(behavior(op) for op in ops)),
            "acceptance_criteria": list(dict.fromkeys(criterion(op) for op in ops)),
            "by": AUTHOR, "reason": f"declared API group(s): {', '.join(groups)}"}


def _edits(ops: list[dict], groups: list[dict]) -> dict | None:
    owner = {g["group"]: g["capability_id"] for g in groups if g["capability_id"]}
    by_cap: dict[str, list] = {}
    for op in (op for op in ops if op["group"] in owner):
        by_cap.setdefault(owner[op["group"]], []).append(op)
    edits = [_rules(cid, by_cap[cid]) for cid in sorted(by_cap)]
    return {"schema_version": 1, "author": AUTHOR, "edits": edits} if edits else None


def _ref_unknowns(ops: list[dict]) -> list[str]:
    counts = Counter()
    for op in ops:
        counts[op["document"]] += len(op["unresolved_refs"])
    return [f"{path}: {n} $ref value(s) do not resolve inside the document"
            for path, n in sorted(counts.items()) if n]


class _Parts(NamedTuple):
    found: list[Found]
    ops: list[dict]
    graphql: dict
    groups: list[dict]
    group_unknowns: list[str]
    edits: dict | None


def _edit_count(p: _Parts) -> int:
    return len(p.edits["edits"]) if p.edits else 0


def _summary(p: _Parts) -> dict:
    return {"documents": len(p.found), "read": sum(f.entry["status"] == "read" for f in p.found),
            "openapi_operations": len(p.ops), "graphql_operations": len(p.graphql["operations"]),
            "graphql_types": len(p.graphql["types"]), "groups": len(p.groups), "proposed_edits": _edit_count(p)}


def _record(p: _Parts, unknowns: list[str], limits: Limits, truncated: bool) -> dict:
    edits = _edit_count(p)
    return {"schema_version": 1, "documents": [f.entry for f in p.found], "openapi": {"operations": p.ops},
            "graphql": p.graphql, "groups": p.groups,
            "proposals": {"edits_file": EDITS_FILE if edits else None, "edits": edits},
            "summary": _summary(p), "limits": limits._asdict(), "truncated": truncated, "unknowns": unknowns}


def _sorted_operations(found: list[Found]) -> list[dict]:
    return sorted((op for f in found for op in f.operations), key=lambda o: (o["path"], o["method"], o["document"]))


def _parts(found: list[Found], ids: list[str], limits: Limits) -> tuple[_Parts, bool]:
    ops = _cut(_sorted_operations(found), limits.operations)
    graphql = _graphql([f for f in found if f.sdl], limits.operations)
    return _Parts(found, ops.kept, graphql.kept, *_groups(ops.kept, ids)), ops.hit or graphql.hit


def _reasons(found: list[Found]) -> list[str]:
    return [f"{f.entry['path']}: {f.entry['reason']}" for f in found if f.entry["reason"]]


def _cut_unknowns(cuts: list[tuple[str, int, bool]]) -> list[str]:
    return [f"the {what} limit of {n} cut the list" for what, n, hit in cuts if hit]


def _unknowns(p: _Parts, cuts: list[tuple[str, int, bool]]) -> list[str]:
    return _reasons(p.found) + _ref_unknowns(p.ops) + p.group_unknowns + _cut_unknowns(cuts)


def analyze(root: Path, files: list[dict], capability_ids: list[str],
            limits: Limits = DEFAULT_LIMITS) -> tuple[dict, dict | None]:
    found, docs_cut = _documents(root, files, limits)
    parts, ops_cut = _parts(found, capability_ids, limits)
    cuts = [("documents", limits.documents, docs_cut), ("operations", limits.operations, ops_cut)]
    return _record(parts, _unknowns(parts, cuts), limits, docs_cut or ops_cut), parts.edits
