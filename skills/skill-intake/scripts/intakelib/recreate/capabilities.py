from __future__ import annotations

import re
from pathlib import Path, PurePosixPath

from .. import index
from . import acquire_app

SCHEMA_VERSION = 1
CONTAINERS = frozenset(("src", "lib", "app", "apps", "pkg", "internal", "cmd", "source", "services", "packages",
                        "modules", "crates", "components"))
MAX_SYMBOLS = 10
ID_MAX = 64
TOKEN_SPLIT = re.compile(r"[/_.\-]+")


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")[:ID_MAX].strip("-") or "module"


def _common_dirs(paths: list[str]) -> int:
    dirs = [PurePosixPath(p).parts[:-1] for p in paths]
    if not dirs:
        return 0
    n = 0
    while all(len(d) > n and d[n] == dirs[0][n] for d in dirs):
        n += 1
    return n


def group_key(rel: str, skip: int) -> str:
    parts = list(PurePosixPath(rel).parts[skip:])
    while len(parts) > 1 and parts[0] in CONTAINERS:
        parts = parts[1:]
    return parts[0] if len(parts) > 1 else PurePosixPath(parts[0]).stem


def groups(sources: list[str]) -> dict[str, list[str]]:
    skip = _common_dirs(sources)
    out: dict[str, list[str]] = {}
    for rel in sources:
        out.setdefault(slug(group_key(rel, skip)), []).append(rel)
    return {k: sorted(v) for k, v in sorted(out.items())}


def tests_for(key: str, tests: list[str]) -> list[str]:
    needle = "_" + key.replace("-", "_") + "_"
    return sorted(t for t in tests if needle in "_" + "_".join(TOKEN_SPLIT.split(t.lower())) + "_")


def _title(key: str) -> str:
    return key.replace("-", " ").capitalize()


def _behavior(rel: str, text: str | None, lang: str) -> str:
    if text is None:
        return f"`{rel}` is over the read cap; its behavior is not analysed."
    symbols = sorted(set(index.SYMBOL_RE.findall(text)))
    if not symbols:
        return f"`{rel}` holds {lang} code with no named definition found."
    shown = ", ".join(symbols[:MAX_SYMBOLS])
    more = f" and {len(symbols) - MAX_SYMBOLS} more" if len(symbols) > MAX_SYMBOLS else ""
    return f"`{rel}` defines {shown}{more}."


NO_TESTS = "No test file covers this capability, so its expected results are not confirmed."
FIXED_UNKNOWNS = ("Static analysis only: no run of the outside app was observed.",
                  "depends_on is empty: no import graph has run for this task.")
COUNTED_UNKNOWNS = (
    ("unread", "{} file(s) exceed the read cap, so the tree digest is omitted."),
    ("skipped", "{} symlink(s) or special file(s) were skipped at acquisition."),
    ("unknown_roles", "{} file(s) have no known role."),
)
NO_SOURCE = "No source file was found, so no capability is listed."
ASSET_MANIFEST = "asset-manifest.json"


def _asset_slots(texts: list[str | None], assets: list[dict]) -> list[str]:
    found = [t for t in texts if t]
    return sorted(a["slot_id"] for a in assets if any(PurePosixPath(a["path"]).name in t for t in found))


def _unknowns(tests: list[str], texts: list[str | None]) -> list[str]:
    unread = texts.count(None)
    out = [] if tests else [NO_TESTS]
    if unread:
        out.append(f"{unread} evidence file(s) exceed the read cap and are not analysed.")
    return out


def _criteria(title: str, tests: list[str]) -> list[str]:
    out = [f"A capability test shows that the internal app provides each behavior of {title}.",
           f"For the same inputs, the internal app gives the same observable results as {title}."]
    if tests:
        out.append(f"The internal app passes its own tests for the cases that {len(tests)} outside test file(s) check.")
    return out


def _description(key: str, files: list[str], languages: dict) -> dict:
    langs = ", ".join(sorted({languages[rel] for rel in files}))
    return {"title": _title(key), "summary": f"The {key} module: {len(files)} source file(s) in {langs}."}


def _analysis(files: list[str], texts: list[str | None], ctx: dict) -> dict:
    behaviors = [_behavior(rel, text, ctx["languages"][rel]) for rel, text in zip(files, texts)]
    return {"behaviors": behaviors, "asset_slots": _asset_slots(texts, ctx["assets"])}


def capability(key: str, files: list[str], tests: list[str], ctx: dict) -> dict:
    texts = [acquire_app.read_text(ctx["root"] / rel, ctx["read_cap"]) for rel in files]
    return {
        "capability_id": key, **_description(key, files, ctx["languages"]), **_analysis(files, texts, ctx),
        "acceptance_criteria": _criteria(_title(key), tests), "depends_on": [],
        "evidence_files": sorted(files + tests), "unknowns": _unknowns(tests, texts), "decision": "pending",
    }


def _unknown_counts(inv: dict) -> dict:
    cov = inv["coverage"]
    return {"unread": len(cov["unread"]), "skipped": len(cov["skipped"]),
            "unknown_roles": inv["roles"].get("unknown", 0)}


def global_unknowns(inv: dict, sources: list[str]) -> list[str]:
    counts = _unknown_counts(inv)
    out = [*FIXED_UNKNOWNS, *(text.format(counts[key]) for key, text in COUNTED_UNKNOWNS if counts[key])]
    return out if sources else [*out, NO_SOURCE]


def _paths(files: list[dict], wanted: str) -> list[str]:
    return [f["path"] for f in files if f["role"] == wanted]


def _target(inv: dict) -> dict:
    return {"kind": "repo", "source": inv["source"], "tree_sha256": inv["tree_sha256"],
            "primary_language": inv["primary_language"], "languages": inv["languages"]}


def _capabilities(files: list[dict], ctx: dict) -> list[dict]:
    tests = _paths(files, "test")
    return [capability(key, members, tests_for(key, tests), ctx) for key, members in groups(_paths(files, "source")).items()]


def build(task_id: str, root: Path, inv: dict, assets: dict, read_cap: int) -> dict:
    ctx = {"root": root, "read_cap": read_cap, "assets": assets["assets"],
           "languages": {f["path"]: f["language"] for f in inv["files"]}}
    return {
        "schema_version": SCHEMA_VERSION, "task_id": task_id, "target": _target(inv),
        "licence": inv["licence"], "asset_manifest": ASSET_MANIFEST,
        "unknowns": global_unknowns(inv, _paths(inv["files"], "source")),
        "capabilities": _capabilities(inv["files"], ctx),
    }
