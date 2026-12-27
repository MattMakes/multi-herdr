"""The wall crossing: move sanitizer-approved specs to the clean side, or quarantine them.

Ported from clean-room crlib/handoff.py and changed to the 3 side roots (spec 9.3):

- drafts are read only from D/drafts/;
- a rejected draft is copied to D/quarantine-cr/, and its incident goes to
  C/contaminated/incidents/;
- approved specs, stripped of provenance and review, go to K/handoff/ with
  their sha256 in K/handoff/package.json. This is the only way from D to K.
"""

from __future__ import annotations

import hashlib
import json
import secrets
import shutil
from pathlib import Path

from . import scan, schema
from .index import IDENT_RE
from .targets import RULES
from .task import Task, is_within, now, read_json, resolve, write_json

STRIPPED = ("provenance", "review")


def incidents_dir(task: Task) -> Path:
    return task.c / "contaminated" / "incidents"


def _incident(task: Task, artifact: Path, checks: list[str], notes: str) -> str:
    inc_id = "inc-" + secrets.token_hex(4)
    write_json(incidents_dir(task) / f"{inc_id}.json", {
        "incident_id": inc_id, "detected": now(), "artifact": artifact.name,
        "checks": checks, "action": "quarantined", "notes": notes,
    })
    shutil.copy2(artifact, task.d / "quarantine-cr" / f"{inc_id}-{artifact.name}")
    return inc_id


def load_draft(path: Path) -> tuple[dict | None, str]:
    try:
        spec = read_json(path)
    except json.JSONDecodeError as e:
        return None, f"not JSON ({e.msg})"
    errors = schema.validate(spec, schema.load_schema("behavior-spec"))
    if errors:
        return None, "schema: " + "; ".join(errors[:5])
    return spec, ""


def _unapproved(spec: dict) -> str:
    status = spec.get("review", {}).get("status")
    return "" if status == "approved" else f"not approved by the sanitizer (review.status={status!r})"


def _approved_spec(path: Path, drafts_dir: Path) -> tuple[dict | None, str]:
    if not is_within(path, drafts_dir) or not path.is_file():
        return None, f"drafts must be files in {drafts_dir}"
    spec, fault = load_draft(path)
    refusal = fault or _unapproved(spec)
    if refusal:
        return None, refusal
    return {k: v for k, v in spec.items() if k not in STRIPPED}, ""


def _leak_refusal(task: Task, path: Path, clean: dict) -> str:
    findings = scan.scan_text("\n".join(scan.strings_of(clean)), task, scan.public_names(clean))
    if scan.passed(findings):
        return ""
    blocking = [f for f in findings if f.severity == "block"]
    checks = [f.check for f in blocking]
    inc = _incident(task, path, checks, "; ".join(f.detail for f in blocking))
    return f"leakage ({', '.join(checks)}); quarantined as {inc}"


def _write_item(out_dir: Path, clean: dict) -> dict:
    body = (json.dumps(clean, indent=2, ensure_ascii=False) + "\n").encode()
    fname = f"{clean['spec_id']}.json"
    (out_dir / fname).write_bytes(body)
    return {"spec_id": clean["spec_id"], "file": fname, "sha256": hashlib.sha256(body).hexdigest()}


def _cross(task: Task, path: Path) -> tuple[dict | None, str]:
    clean, refusal = _approved_spec(path, task.d / "drafts")
    refusal = refusal or _leak_refusal(task, path, clean)
    if refusal:
        return None, f"{path.name}: {refusal}"
    return _write_item(task.k / "handoff", clean), ""


def _record(task: Task, items: list[dict]) -> None:
    pkg_path = task.k / "handoff" / "package.json"
    package = read_json(pkg_path) if pkg_path.is_file() else {"task_id": task.id, "created": now(), "items": []}
    for item in items:
        package["items"] = [i for i in package["items"] if i["spec_id"] != item["spec_id"]]
        package["items"].append(item)
    package["created"] = now()
    write_json(pkg_path, package)


def handoff(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    """Return (handed-off spec ids, failure messages)."""
    crossed = [_cross(task, resolve(raw)) for raw in drafts]
    items = [item for item, failure in crossed if not failure]
    _record(task, items)
    return [i["spec_id"] for i in items], [failure for _, failure in crossed if failure]


def verify_package(task: Task) -> list[str]:
    """Check every handed-off file still matches its recorded hash."""
    out_dir = task.k / "handoff"
    pkg_path = out_dir / "package.json"
    if not pkg_path.is_file():
        return ["no handoff package yet"]
    problems = []
    for item in read_json(pkg_path)["items"]:
        f = out_dir / item["file"]
        if not f.is_file():
            problems.append(f"missing {item['file']}")
        elif hashlib.sha256(f.read_bytes()).hexdigest() != item["sha256"]:
            problems.append(f"{item['file']} changed after handoff")
    return problems


def _valid_preflight(task: Task) -> dict:
    pre_path = task.c / "contaminated" / "preflight.json"
    if not pre_path.is_file():
        raise ValueError("no preflight.json; run intake cr init first")
    pre = read_json(pre_path)
    errors = schema.validate(pre, schema.load_schema("preflight"))
    if errors:
        raise ValueError("preflight.json is invalid: " + "; ".join(errors[:5]))
    return pre


def _confirmed_preflight(task: Task) -> dict:
    pre = _valid_preflight(task)
    if not pre["confirmed_by_user"] or pre["open_questions"]:
        raise ValueError("preflight must be confirmed with no open questions")
    return pre


def _spec_files(task: Task) -> list[str]:
    pkg = task.k / "handoff" / "package.json"
    return [i["file"] for i in read_json(pkg)["items"]] if pkg.is_file() else []


def _task_context(task: Task, pre: dict) -> dict:
    return {
        "task_id": task.id,
        "goal": pre["goal"],
        "target_stack": pre["target_stack"],
        "destination": pre["destination"],
        "policies": pre["policies"],
        "max_iterations": pre.get("max_iterations", 3),
        "clean_root": str(task.k),
        "out_root": str(task.k / "out"),
        "specs": _spec_files(task),
    }


def _scan_context(context: dict, task: Task) -> list[scan.Finding]:
    task_fields = {k: v for k, v in context.items() if not k.endswith("_root") and k != "target_rules"}
    rules = "\n".join(scan.strings_of(context.get("target_rules", {})))
    findings = scan.scan_text("\n".join(scan.strings_of(task_fields)), task)
    return findings + scan.scan_text(rules, task, set(IDENT_RE.findall(rules)))


def _refuse_leak(findings: list[scan.Finding]) -> None:
    if scan.passed(findings):
        return
    blocking = "; ".join(f.check for f in findings if f.severity == "block")
    raise ValueError("context would leak: " + blocking)


def write_context(task: Task, target: str | None = None) -> Path:
    """K/context.json: the only task description clean roles ever see. No source paths.
    With a `target`, it also holds that target's rules (spec 7.3), which verify checks."""
    context = _task_context(task, _confirmed_preflight(task))
    if target is not None:
        context["target"] = target
        context["target_rules"] = RULES[target]
    _refuse_leak(_scan_context(context, task))
    path = task.k / "context.json"
    write_json(path, context)
    return path
