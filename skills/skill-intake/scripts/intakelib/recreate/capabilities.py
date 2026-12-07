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


def _asset_slots(texts: list[str], assets: list[dict]) -> list[str]:
    return sorted(a["slot_id"] for a in assets
                  if any(PurePosixPath(a["path"]).name in t for t in texts))


def _unknowns(tests: list[str], unread: int) -> list[str]:
    out = []
    if not tests:
        out.append("No test file covers this capability, so its expected results are not confirmed.")
    if unread:
        out.append(f"{unread} evidence file(s) exceed the read cap and are not analysed.")
    return out


def _criteria(title: str, tests: list[str]) -> list[str]:
    out = [f"A capability test shows that the internal app provides each behavior of {title}.",
           f"For the same inputs, the internal app gives the same observable results as {title}."]
    if tests:
        out.append(f"The internal app passes its own tests for the cases that {len(tests)} outside test file(s) check.")
    return out


def capability(key: str, files: list[str], tests: list[str], ctx: dict) -> dict:
    texts = {rel: acquire_app.read_text(ctx["root"] / rel, ctx["read_cap"]) for rel in files}
    langs = sorted({ctx["languages"][rel] for rel in files})
    title = _title(key)
    return {
        "capability_id": key,
        "title": title,
        "summary": f"The {key} module: {len(files)} source file(s) in {', '.join(langs)}.",
        "behaviors": [_behavior(rel, texts[rel], ctx["languages"][rel]) for rel in files],
        "acceptance_criteria": _criteria(title, tests),
        "depends_on": [],
        "evidence_files": sorted(files + tests),
        "unknowns": _unknowns(tests, sum(1 for t in texts.values() if t is None)),
        "asset_slots": _asset_slots([t for t in texts.values() if t], ctx["assets"]),
        "decision": "pending",
    }


def global_unknowns(inv: dict, sources: list[str]) -> list[str]:
    out = ["Static analysis only: no run of the outside app was observed.",
           "depends_on is empty: no import graph has run for this task."]
    cov = inv["coverage"]
    if not cov["complete"]:
        out.append(f"{len(cov['unread'])} file(s) exceed the read cap, so the tree digest is omitted.")
    if cov["skipped"]:
        out.append(f"{len(cov['skipped'])} symlink(s) or special file(s) were skipped at acquisition.")
    unknown_roles = inv["roles"].get("unknown", 0)
    if unknown_roles:
        out.append(f"{unknown_roles} file(s) have no known role.")
    if not sources:
        out.append("No source file was found, so no capability is listed.")
    return out


def build(task_id: str, root: Path, inv: dict, assets: dict, read_cap: int) -> dict:
    files = inv["files"]
    sources = [f["path"] for f in files if f["role"] == "source"]
    tests = [f["path"] for f in files if f["role"] == "test"]
    ctx = {"root": root, "read_cap": read_cap, "assets": assets["assets"],
           "languages": {f["path"]: f["language"] for f in files}}
    caps = [capability(key, members, tests_for(key, tests), ctx) for key, members in groups(sources).items()]
    return {
        "schema_version": SCHEMA_VERSION,
        "task_id": task_id,
        "target": {"kind": "repo", "source": inv["source"], "tree_sha256": inv["tree_sha256"],
                   "primary_language": inv["primary_language"], "languages": inv["languages"]},
        "licence": inv["licence"],
        "asset_manifest": "asset-manifest.json",
        "unknowns": global_unknowns(inv, sources),
        "capabilities": caps,
    }
