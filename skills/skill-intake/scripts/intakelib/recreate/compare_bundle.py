from __future__ import annotations

import posixpath
import re
from collections import defaultdict
from typing import NamedTuple

WEB_EXTENSIONS = (".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts", ".vue", ".svelte")
SHINGLE = 4
MIN_TOKENS = 16
MIN_SHINGLES = 4
WIDE = 32
SHIPPED_AT = 0.5
PARTIAL_AT = 0.2
NOTE = "evidence counts of the tree against the shipped originals; this is not a claim of the revision"
TOKEN = re.compile(r"//[^\n]*|/\*(?:[^*]|\*(?!/))*(?:\*/|\Z)"
                   r"|\"((?:[^\"\\\n]|\\.)*)\"|'((?:[^'\\\n]|\\.)*)'|`((?:[^`\\]|\\.)*)(?:`|\Z)"
                   r"|([A-Za-z_$][\w$]{2,})", re.S)
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*://[^/]*")
KEYWORDS = frozenset((
    "var", "let", "const", "function", "return", "if", "else", "for", "while", "new", "this", "true", "false",
    "null", "undefined", "typeof", "instanceof", "class", "extends", "import", "export", "from", "default",
    "async", "await", "try", "catch", "finally", "throw", "switch", "case", "break", "continue", "delete",
    "void", "yield", "static", "super", "with", "interface", "type", "enum", "public", "private", "protected",
    "readonly", "implements", "declare", "namespace", "module"))


def _token(m: re.Match) -> str | None:
    text = m.group(1) or m.group(2) or m.group(3)
    if text:
        return "s:" + text
    word = m.group(4)
    return word if word and word not in KEYWORDS else None


def tokens(text: str) -> list[str]:
    return [t for t in map(_token, TOKEN.finditer(text)) if t]


def shingles(toks: list[str], vocab: set[str]) -> set[int]:
    kept = [t for t in toks if t in vocab]
    return {hash(tuple(kept[i:i + SHINGLE])) for i in range(len(kept) - SHINGLE + 1)}


def normal_name(name: str) -> str:
    parts = SCHEME.sub("", name).split("/")
    return "/".join(p for p in parts if p not in ("", ".", ".."))


def _depth(a: str, b: str) -> int:
    x, y = a.split("/"), b.split("/")
    n = min(len(x), len(y))
    return n if x[-n:] == y[-n:] else 0


def _best(name: str, by_base: dict[str, list[str]]) -> list[str]:
    norm = normal_name(name)
    scored = [(_depth(norm, p), p) for p in by_base.get(posixpath.basename(norm), [])]
    top = max((d for d, _ in scored), default=0)
    return [p for d, p in scored if d == top and d > 0]


def name_pairs(names: list[str], paths: list[str]) -> tuple[dict[str, str], list[str]]:
    by_base: dict[str, list[str]] = defaultdict(list)
    for path in paths:
        by_base[posixpath.basename(path)].append(path)
    pairs: dict[str, str] = {}
    unknowns: list[str] = []
    for name in names:
        best = _best(name, by_base)
        if len(best) == 1:
            pairs[name] = best[0]
        elif best:
            unknowns.append(f"{name}: the map name fits {len(best)} source files, so no file is paired by name")
    return pairs, unknowns


def source_verdict(score: float, count: int) -> tuple[str, str]:
    if score >= SHIPPED_AT:
        return "shipped", "high" if count >= WIDE else "medium"
    if score >= PARTIAL_AT:
        return "shipped", "low"
    return "not-shipped", "medium" if count >= WIDE or count < MIN_SHINGLES else "low"


def shipped_verdict(coverage: float) -> str:
    if coverage >= SHIPPED_AT:
        return "sourced"
    return "partial" if coverage >= PARTIAL_AT else "no-source"


def _containment(own: set[int], other: set[int]) -> float:
    return len(own & other) / len(own) if own else 0.0


class _Side(NamedTuple):
    toks: dict
    marks: dict


def _read_tokens(rows: list[dict]) -> dict:
    return {i: tokens(row["text"]) for i, row in enumerate(rows) if row["text"] is not None}


def _union(sets) -> set:
    return set().union(*sets)


def _sides(sources: list[dict], items: list[dict]) -> tuple[_Side, _Side]:
    src, ship = _read_tokens(sources), _read_tokens(items)
    vocab = _union(map(set, src.values())) & _union(map(set, ship.values()))
    return (_Side(src, {i: shingles(t, vocab) for i, t in src.items()}),
            _Side(ship, {i: shingles(t, vocab) for i, t in ship.items()}))


class _Links(NamedTuple):
    digest: dict
    name: dict
    unknowns: list


def _links(sources: list[dict], items: list[dict]) -> _Links:
    by_digest: dict[str, list[str]] = defaultdict(list)
    for row in sources:
        by_digest[row["sha256"]].append(row["path"])
    originals = {i: it for i, it in enumerate(items) if it["kind"] == "original"}
    digest = {i: by_digest[it["sha256"]][0] for i, it in originals.items() if it["sha256"] in by_digest}
    unpaired = sorted({it["name"] for i, it in originals.items() if i not in digest})
    pairs, unknowns = name_pairs(unpaired, [row["path"] for row in sources])
    name = {i: pairs[it["name"]] for i, it in originals.items() if i not in digest and it["name"] in pairs}
    return _Links(digest, name, unknowns)


def _source_base(row: dict) -> dict:
    return {"path": row["path"], "sha256": row["sha256"], "status": "unknown", "method": None, "confidence": None,
            "score": None, "shingles": None, "original": None, "reason": row["reason"]}


def _by_link(base: dict, links: _Links, items: list[dict]) -> dict | None:
    for method, found, status in (("digest", links.digest, "shipped"), ("name", links.name, "changed")):
        hits = [i for i, path in found.items() if path == base["path"]]
        if hits:
            confidence = "exact" if method == "digest" else None
            return {**base, "status": status, "method": method, "confidence": confidence,
                    "original": items[hits[0]]["name"], "reason": None}
    return None


def _scored_source(base: dict, toks: list[str], own: set[int], shipped: set[int]) -> dict:
    if len(toks) < MIN_TOKENS:
        return {**base, "reason": f"fewer than {MIN_TOKENS} tokens to compare"}
    score = _containment(own, shipped)
    status, confidence = source_verdict(score, len(own))
    return {**base, "status": status, "method": "shingle", "confidence": confidence, "score": round(score, 4),
            "shingles": len(own)}


def _source_row(i: int, row: dict, ctx: tuple) -> dict:
    links, items, src, shipped = ctx
    base = _source_base(row)
    linked = _by_link(base, links, items)
    if linked or base["reason"]:
        return linked or base
    return _scored_source(base, src.toks[i], src.marks[i], shipped)


def _item_base(item: dict) -> dict:
    keys = ("capture_id", "kind", "name", "url", "path", "sha256", "vendor", "reason")
    return {**{k: item[k] for k in keys}, "status": "unknown", "method": None, "coverage": None, "source": None}


def _scored_item(base: dict, toks: list[str], own: set[int], sourced: set[int]) -> dict:
    if len(toks) < MIN_TOKENS:
        return {**base, "reason": f"fewer than {MIN_TOKENS} tokens to compare"}
    coverage = _containment(own, sourced)
    return {**base, "status": shipped_verdict(coverage), "method": "shingle", "coverage": round(coverage, 4)}


def _item_row(i: int, item: dict, ctx: tuple) -> dict:
    links, ship, sourced = ctx
    base = _item_base(item)
    for method, found in (("digest", links.digest), ("name", links.name)):
        if i in found:
            return {**base, "status": "sourced", "method": method, "source": found[i], "reason": None}
    if base["reason"]:
        return base
    return _scored_item(base, ship.toks[i], ship.marks[i], sourced)


def _evidence(items: list[dict], links: _Links) -> dict:
    mapped = sum(it["kind"] == "original" for it in items)
    identical, changed = len(links.digest), len(links.name)
    return {"mapped": mapped, "identical": identical, "changed": changed,
            "absent": mapped - identical - changed, "note": NOTE}


def _count(rows: list[dict], status: str) -> int:
    return sum(row["status"] == status for row in rows)


def _summary(files: list[dict], shipped: list[dict]) -> dict:
    return {"compared": len(files), "shipped": _count(files, "shipped"), "changed": _count(files, "changed"),
            "not_shipped": _count(files, "not-shipped"), "unknown": _count(files, "unknown"),
            "shipped_items": len(shipped), "sourced": _count(shipped, "sourced"),
            "partial": _count(shipped, "partial"), "no_source": _count(shipped, "no-source"),
            "shipped_unknown": _count(shipped, "unknown")}


def _reasons(rows: list[dict], key: str) -> list[str]:
    return [f"{row[key] or row['url']}: {row['reason']}" for row in rows if row["reason"]]


def compare(sources: list[dict], items: list[dict]) -> dict:
    src, ship = _sides(sources, items)
    links = _links(sources, items)
    files = [_source_row(i, row, (links, items, src, _union(ship.marks.values())))
             for i, row in enumerate(sources)]
    shipped = [_item_row(i, item, (links, ship, _union(src.marks.values()))) for i, item in enumerate(items)]
    unknowns = _reasons(files, "path") + _reasons(shipped, "name") + links.unknowns
    return {"source_files": files, "shipped": shipped, "revision_evidence": _evidence(items, links),
            "summary": _summary(files, shipped), "unknowns": unknowns}
