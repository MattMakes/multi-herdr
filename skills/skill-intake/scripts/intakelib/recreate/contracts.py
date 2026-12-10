from __future__ import annotations

import hashlib
import json
import os
import re
import stat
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
ROOT_KINDS = ("query", "mutation", "subscription")
DEFAULT_ROOTS = {"query": "Query", "mutation": "Mutation", "subscription": "Subscription"}
TYPE_KEYWORDS = frozenset(("type", "interface", "input", "enum", "union", "scalar"))
TOP_KEYWORDS = TYPE_KEYWORDS | {"schema", "extend", "directive"}
SDL_TOKEN = re.compile(r'"""[\s\S]*?"""|"(?:\\.|[^"\\\n])*"|#[^\n]*|[A-Za-z_]\w*|\.\.\.|[^\s,]')
NAME = re.compile(r"[A-Za-z_]\w*\Z")
OPENERS = {"{": "}", "(": ")", "[": "]"}
CLOSERS = frozenset(OPENERS.values())


class SourceChanged(ValueError):
    pass


class _Damaged(ValueError):
    pass


def _take(root: Path, rel: str, limit: int) -> bytes | None:
    parts = rel.split("/")
    if any(p in ("", ".", "..") for p in parts):
        return None
    try:
        fd = os.open(root.joinpath(*parts), os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    except OSError:
        return None
    with os.fdopen(fd, "rb") as fh:
        return fh.read(limit) if stat.S_ISREG(os.fstat(fh.fileno()).st_mode) else None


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


def _over(limits: Limits) -> str:
    return f"the document is over the size limit of {limits.document_bytes} bytes"


def _unique(pairs: list[tuple[str, object]]) -> dict:
    if len({k for k, _ in pairs}) != len(pairs):
        raise _Damaged("the document repeats a key")
    return dict(pairs)


def _parse_json(data: bytes) -> object:
    try:
        doc = json.loads(data.decode("utf-8"), object_pairs_hook=_unique)
        app_scan.require_shallow(doc)
    except RecursionError:
        raise _Damaged("the document nests deeper than the parser allows") from None
    except UnicodeDecodeError:
        raise _Damaged("the document is not UTF-8") from None
    except json.JSONDecodeError as e:
        raise _Damaged(f"not valid JSON: {e.msg} at line {e.lineno}") from None
    except ValueError as e:
        raise _Damaged(str(e)) from None
    return doc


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


def _resolve(doc: dict, node) -> tuple[dict | None, str | None]:
    first = node.get("$ref") if isinstance(node, dict) else None
    for _ in range(MAX_REF_HOPS + 1):
        if not isinstance(node, dict) or "$ref" not in node:
            return (node, None) if isinstance(node, dict) else (None, first)
        ref = node["$ref"]
        node = _pointer(doc, ref) if isinstance(ref, str) and ref.startswith("#/") else None
    return None, first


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
        if ref is not None:
            into.unresolved.append(str(ref))
            continue
        p = _parameter(param)
        into.found[(p["name"], p["in"])] = p


def _parameters(doc: dict, item: dict, operation: dict, where: str) -> _Params:
    out = _Params({}, [])
    _collect(doc, item.get("parameters", []), out, where)
    _collect(doc, operation.get("parameters", []), out, where)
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


def _operation(ctx: tuple[dict, str], path: str, item: dict, method: str) -> dict:
    doc, document = ctx
    where = f"{method} {path}"
    operation = _object(item[method], where)
    params = _parameters(doc, item, operation, where)
    group, source = _group(_tags(operation, where), path)
    op_id = operation.get("operationId")
    return {"document": document, "method": method, "path": path,
            "operation_id": op_id if isinstance(op_id, str) else None, "group": group, "group_source": source,
            "parameters": list(params.found.values()), "unresolved_refs": params.unresolved,
            "request_body": "requestBody" in operation,
            "responses": sorted(str(k) for k in _object(operation.get("responses", {}), f"responses of {where}"))}


def openapi_operations(doc: dict, document: str) -> list[dict]:
    paths = _object(doc.get("paths", {}), "paths")
    out = []
    for path in sorted(paths):
        item = _object(paths[path], f"the path item {path}")
        out += [_operation((doc, document), path, item, m) for m in METHODS if m in item]
    return out


def _sdl_tokens(text: str) -> list[str]:
    tokens = SDL_TOKEN.findall(text)
    if '"' in tokens:
        raise _Damaged("a string is not closed")
    return [t for t in tokens if not t.startswith(('"', "#"))]


def _depths(tokens: list[str], limit: int) -> tuple[list[int], dict[int, int]]:
    depth, stack, depths, match = 0, [], [], {}
    for i, tok in enumerate(tokens):
        if tok in CLOSERS:
            if not stack or OPENERS[tokens[stack[-1]]] != tok:
                raise _Damaged("the brackets do not balance")
            match[stack.pop()] = i
            depth -= 1
        depths.append(depth)
        if tok in OPENERS:
            stack.append(i)
            depth += 1
            if depth > limit:
                raise _Damaged(f"the brackets nest deeper than {limit} levels")
    if stack:
        raise _Damaged("the brackets do not balance")
    return depths, match


class _Sdl(NamedTuple):
    tokens: list[str]
    depths: list[int]
    match: dict[int, int]


def _body(sdl: _Sdl, start: int) -> int | None:
    for j in range(start, len(sdl.tokens)):
        if sdl.depths[j] != 0:
            continue
        if sdl.tokens[j] == "{":
            return j
        if sdl.tokens[j] in TOP_KEYWORDS:
            return None
    return None


def _is_name(sdl: _Sdl, i: int) -> bool:
    return i < len(sdl.tokens) and NAME.match(sdl.tokens[i]) is not None


def _arguments(sdl: _Sdl, open_at: int) -> list[str]:
    level = sdl.depths[open_at] + 1
    return [sdl.tokens[k] for k in range(open_at + 1, sdl.match[open_at])
            if sdl.depths[k] == level and _is_name(sdl, k) and sdl.tokens[k + 1] == ":"]


def _is_field(sdl: _Sdl, k: int, level: int) -> bool:
    return (sdl.depths[k] == level and _is_name(sdl, k) and sdl.tokens[k + 1] in ("(", ":")
            and sdl.tokens[k - 1] not in ("@", ":"))


def _fields(sdl: _Sdl, open_at: int) -> list[tuple[str, list[str]]]:
    level = sdl.depths[open_at] + 1
    return [(sdl.tokens[k], _arguments(sdl, k + 1) if sdl.tokens[k + 1] == "(" else [])
            for k in range(open_at + 1, sdl.match[open_at]) if _is_field(sdl, k, level)]


def _schema_roots(sdl: _Sdl, at: int) -> dict[str, str]:
    open_at = _body(sdl, at + 1)
    if open_at is None:
        return {}
    pairs = [(sdl.tokens[k], sdl.tokens[k + 2]) for k in range(open_at + 1, sdl.match[open_at] - 2)
             if sdl.tokens[k + 1] == ":" and _is_name(sdl, k + 2)]
    return {kind: name for kind, name in pairs if kind in ROOT_KINDS}


class SdlFile(NamedTuple):
    types: list[tuple[str, str]]
    fields: dict[str, list[tuple[str, list[str]]]]
    roots: dict[str, str] | None


def _definition(sdl: _Sdl, i: int, extend: bool, out: SdlFile) -> None:
    name = sdl.tokens[i + 1]
    if not extend:
        out.types.append((name, sdl.tokens[i]))
    open_at = _body(sdl, i + 2)
    if open_at is not None and sdl.tokens[i] == "type":
        out.fields.setdefault(name, []).extend(_fields(sdl, open_at))


def parse_sdl(text: str, limit: int) -> SdlFile:
    tokens = _sdl_tokens(text)
    sdl = _Sdl(tokens, *_depths(tokens, limit))
    out, roots = SdlFile([], {}, None), None
    for i, tok in enumerate(tokens):
        if sdl.depths[i] != 0:
            continue
        if tok == "schema":
            roots = {**(roots or {}), **_schema_roots(sdl, i)}
        elif tok in TYPE_KEYWORDS and _is_name(sdl, i + 1):
            _definition(sdl, i, i > 0 and tokens[i - 1] == "extend", out)
    return out._replace(roots=roots)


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


YAML_REASON = "an OpenAPI YAML document is listed and not read"


class Found(NamedTuple):
    entry: dict
    operations: tuple = ()
    sdl: SdlFile | None = None


def _openapi_found(path: str, doc: dict) -> Found | None:
    if "openapi" not in doc:
        return Found(_entry(path, "openapi", "json", "not_read", "Swagger 2.0 is not read")) if "swagger" in doc else None
    version = doc["openapi"]
    if not (isinstance(version, str) and version.startswith("3.")):
        return Found(_entry(path, "openapi", "json", "not_read", f"OpenAPI version {str(version)[:32]!r} is not read"))
    try:
        operations = tuple(openapi_operations(doc, path))
    except _Damaged as e:
        return Found(_entry(path, "openapi", "json", "damaged", str(e)))
    return Found({**_entry(path, "openapi", "json", "read"), "version": version}, operations)


def _read_json(path: str, data: bytes, whole: bool, limits: Limits) -> Found | None:
    if not JSON_MARK.search(data):
        return None
    if not whole:
        return Found(_entry(path, "openapi", "json", "not_read", _over(limits)))
    try:
        doc = _parse_json(data)
    except _Damaged as e:
        return Found(_entry(path, "openapi", "json", "damaged", str(e)))
    return _openapi_found(path, doc) if isinstance(doc, dict) else None


def _read_yaml(path: str, data: bytes, whole: bool, limits: Limits) -> Found | None:
    return Found(_entry(path, "openapi", "yaml", "not_read", YAML_REASON)) if YAML_MARK.search(data) else None


def _read_sdl(path: str, data: bytes, whole: bool, limits: Limits) -> Found:
    if not whole:
        return Found(_entry(path, "graphql", "sdl", "not_read", _over(limits)))
    try:
        parsed = parse_sdl(data.decode("utf-8"), limits.depth)
    except UnicodeDecodeError:
        return Found(_entry(path, "graphql", "sdl", "damaged", "the document is not UTF-8"))
    except _Damaged as e:
        return Found(_entry(path, "graphql", "sdl", "damaged", str(e)))
    return Found(_entry(path, "graphql", "sdl", "read"), sdl=parsed)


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


def _cut(items: list, limit: int) -> tuple[list, bool]:
    return items[:limit], len(items) > limit


def _roots(found: list[Found]) -> dict:
    declared = [f.sdl.roots for f in found if f.sdl.roots is not None]
    merged = {k: v for roots in declared for k, v in roots.items()} if declared else DEFAULT_ROOTS
    return {kind: merged.get(kind) for kind in ROOT_KINDS}


def _sdl_parts(found: list[Found]) -> tuple[dict, dict]:
    types: dict[str, dict] = {}
    fields: dict[str, list] = {}
    for f in found:
        path = f.entry["path"]
        for name, kind in f.sdl.types:
            types.setdefault(name, {"name": name, "kind": kind, "document": path})
        for owner, rows in f.sdl.fields.items():
            fields.setdefault(owner, []).extend((name, args, path) for name, args in rows)
    return types, fields


def _graphql(found: list[Found], limit: int) -> tuple[dict, bool]:
    roots = _roots(found)
    types, fields = _sdl_parts(found)
    ops = sorted(({"kind": kind, "name": name, "arguments": args, "document": path}
                  for kind, root in roots.items() if root for name, args, path in fields.get(root, [])),
                 key=lambda o: (o["kind"], o["name"], o["document"]))
    ops, ops_cut = _cut(ops, limit)
    listed, types_cut = _cut(sorted(types.values(), key=lambda t: t["name"]), limit)
    return {"roots": roots, "operations": ops, "types": listed}, ops_cut or types_cut


def _group_unknown(group: str, match: Match) -> str:
    if match.kind == "ambiguous":
        return f"group {group}: {match.candidates} capabilities match; no proposal"
    return f"group {group}: no capability matches; no proposal"


def _groups(ops: list[dict], ids: list[str]) -> tuple[list[dict], list[str]]:
    counts: dict[str, int] = {}
    for op in ops:
        counts[op["group"]] = counts.get(op["group"], 0) + 1
    rows, unknowns = [], []
    for group in sorted(counts):
        match = match_group(group, ids)
        rows.append({"group": group, "operations": counts[group], "match": match.kind,
                     "capability_id": match.capability_id})
        unknowns += [] if match.capability_id else [_group_unknown(group, match)]
    return rows, unknowns


def _rules(cid: str, ops: list[dict]) -> dict:
    groups = sorted({op["group"] for op in ops})
    return {"op": "rules", "capability_id": cid,
            "behaviors": list(dict.fromkeys(behavior(op) for op in ops)),
            "acceptance_criteria": list(dict.fromkeys(criterion(op) for op in ops)),
            "by": AUTHOR, "reason": f"declared API group(s): {', '.join(groups)}"}


def _edits(ops: list[dict], groups: list[dict]) -> dict | None:
    owner = {g["group"]: g["capability_id"] for g in groups if g["capability_id"]}
    by_cap: dict[str, list] = {}
    for op in ops:
        if op["group"] in owner:
            by_cap.setdefault(owner[op["group"]], []).append(op)
    edits = [_rules(cid, by_cap[cid]) for cid in sorted(by_cap)]
    return {"schema_version": 1, "author": AUTHOR, "edits": edits} if edits else None


def _ref_unknowns(ops: list[dict]) -> list[str]:
    counts: dict[str, int] = {}
    for op in ops:
        counts[op["document"]] = counts.get(op["document"], 0) + len(op["unresolved_refs"])
    return [f"{path}: {n} $ref value(s) do not resolve inside the document"
            for path, n in sorted(counts.items()) if n]


class _Parts(NamedTuple):
    found: list[Found]
    ops: list[dict]
    graphql: dict
    groups: list[dict]
    edits: dict | None


def _summary(p: _Parts) -> dict:
    return {"documents": len(p.found), "read": sum(f.entry["status"] == "read" for f in p.found),
            "openapi_operations": len(p.ops), "graphql_operations": len(p.graphql["operations"]),
            "graphql_types": len(p.graphql["types"]), "groups": len(p.groups),
            "proposed_edits": len(p.edits["edits"]) if p.edits else 0}


def _record(p: _Parts, unknowns: list[str], limits: Limits, truncated: bool) -> dict:
    edits = len(p.edits["edits"]) if p.edits else 0
    return {"schema_version": 1, "documents": [f.entry for f in p.found], "openapi": {"operations": p.ops},
            "graphql": p.graphql, "groups": p.groups,
            "proposals": {"edits_file": EDITS_FILE if edits else None, "edits": edits},
            "summary": _summary(p), "limits": limits._asdict(), "truncated": truncated, "unknowns": unknowns}


def _cut_unknowns(cuts: list[tuple[str, int, bool]]) -> list[str]:
    return [f"the {what} limit of {n} cut the list" for what, n, hit in cuts if hit]


def analyze(root: Path, files: list[dict], capability_ids: list[str],
            limits: Limits = DEFAULT_LIMITS) -> tuple[dict, dict | None]:
    found, docs_cut = _documents(root, files, limits)
    every = sorted((op for f in found for op in f.operations), key=lambda o: (o["path"], o["method"], o["document"]))
    ops, ops_cut = _cut(every, limits.operations)
    graphql, sdl_cut = _graphql([f for f in found if f.sdl], limits.operations)
    groups, group_unknowns = _groups(ops, capability_ids)
    parts = _Parts(found, ops, graphql, groups, _edits(ops, groups))
    cuts = [("documents", limits.documents, docs_cut), ("operations", limits.operations, ops_cut or sdl_cut)]
    unknowns = ([f"{f.entry['path']}: {f.entry['reason']}" for f in found if f.entry["reason"]]
                + _ref_unknowns(ops) + group_unknowns + _cut_unknowns(cuts))
    return _record(parts, unknowns, limits, docs_cut or ops_cut or sdl_cut), parts.edits
