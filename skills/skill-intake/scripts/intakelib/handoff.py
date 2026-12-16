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


def handoff(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    """Return (handed-off spec ids, failure messages)."""
    drafts_dir = task.d / "drafts"
    out_dir = task.k / "handoff"
    pkg_path = out_dir / "package.json"
    package = read_json(pkg_path) if pkg_path.is_file() else {"task_id": task.id, "created": now(), "items": []}
    done, failures = [], []

    for raw in drafts:
        path = resolve(raw)
        if not is_within(path, drafts_dir) or not path.is_file():
            failures.append(f"{path.name}: drafts must be files in {drafts_dir}")
            continue
        try:
            spec = read_json(path)
        except json.JSONDecodeError as e:
            failures.append(f"{path.name}: not JSON ({e.msg})")
            continue
        errors = schema.validate(spec, schema.load_schema("behavior-spec"))
        if errors:
            failures.append(f"{path.name}: schema: " + "; ".join(errors[:5]))
            continue
        review = spec.get("review", {})
        if review.get("status") != "approved":
            failures.append(f"{path.name}: not approved by the sanitizer (review.status={review.get('status')!r})")
            continue

        clean = {k: v for k, v in spec.items() if k not in STRIPPED}
        findings = scan.scan_text("\n".join(scan.strings_of(clean)), task, scan.public_names(clean))
        if not scan.passed(findings):
            checks = [f.check for f in findings if f.severity == "block"]
            inc = _incident(task, path, checks, "; ".join(f.detail for f in findings if f.severity == "block"))
            failures.append(f"{path.name}: leakage ({', '.join(checks)}); quarantined as {inc}")
            continue

        body = (json.dumps(clean, indent=2, ensure_ascii=False) + "\n").encode()
        fname = f"{clean['spec_id']}.json"
        (out_dir / fname).write_bytes(body)
        package["items"] = [i for i in package["items"] if i["spec_id"] != clean["spec_id"]]
        package["items"].append({"spec_id": clean["spec_id"], "file": fname, "sha256": hashlib.sha256(body).hexdigest()})
        done.append(clean["spec_id"])

    package["created"] = now()
    write_json(pkg_path, package)
    return done, failures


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
    """C's preflight.json. Refuse a missing or invalid one."""
    pre_path = task.c / "contaminated" / "preflight.json"
    if not pre_path.is_file():
        raise ValueError("no preflight.json; run intake cr init first")
    pre = read_json(pre_path)
    errors = schema.validate(pre, schema.load_schema("preflight"))
    if errors:
        raise ValueError("preflight.json is invalid: " + "; ".join(errors[:5]))
    return pre


def _confirmed_preflight(task: Task) -> dict:
    """The valid preflight, refused while it is unconfirmed or holds an open question."""
    pre = _valid_preflight(task)
    if not pre["confirmed_by_user"] or pre["open_questions"]:
        raise ValueError("preflight must be confirmed with no open questions")
    return pre


def _spec_files(task: Task) -> list[str]:
    """The spec files of the handoff package, or none before a handoff."""
    pkg = task.k / "handoff" / "package.json"
    return [i["file"] for i in read_json(pkg)["items"]] if pkg.is_file() else []


def _task_context(task: Task, pre: dict) -> dict:
    """The context fields that come from the preflight and the handoff package."""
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
    """Scan the context strings. The target rules are intake's own fixed text,
    so an identifier that stands in them is not a source leak there."""
    task_fields = {k: v for k, v in context.items() if not k.endswith("_root") and k != "target_rules"}
    rules = "\n".join(scan.strings_of(context.get("target_rules", {})))
    findings = scan.scan_text("\n".join(scan.strings_of(task_fields)), task)
    return findings + scan.scan_text(rules, task, set(IDENT_RE.findall(rules)))


def _refuse_leak(findings: list[scan.Finding]) -> None:
    """Refuse a context whose scan did not pass, and name the checks that block it."""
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
