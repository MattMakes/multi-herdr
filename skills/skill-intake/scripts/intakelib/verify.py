"""Stage 12 of `intake verify`: check K/out/ before anything is installed, and
keep GATE 2 (spec 7.1-7.4, 4.4, 6.10).

Steps, each one check row in C/verify.json:
1. resweep: every scanner rule (4.2, 4.4) runs on K/out/ with the same
   thresholds. A hit is accepted only inside a declared capability (7.4).
2. findings: each source finding closes as `mitigated-by-rewrite`, `removed`,
   or stays `unresolved` (7.1 step 2). An OPQ finding closes only when no
   sha256, file name or 12+ character string of its artifact is in K/out/.
3. handoff-integrity and overlap: the leakage checks that run at verify (6.10).
4. review-coverage: every spec requirement (behavior) and every
   `replace_or_remove` item has a reviewer `pass` verdict in K/review.json, or
   in the K/reviews/<skill>.json of the skill whose K/reports/<skill>.json
   claims the spec, and every SUP and OPQ item of mitigation.json has a
   `replace_or_remove` item.
5. scripts: every rewritten script has a test run through `intake cr verify`.
   The log decides, not the sandbox of the host that runs verify.
6. target-rules (7.3), read from K/context.json.
7. domain-snapshot: no domain incident was recorded (6.10).
8. persona, when K/persona.md exists: no INJ or SCR hit of medium or higher
   (SCR runs on every line, prose included), no overlap with the source, 1
   teammate body, and every reviewer `persona` verdict is `pass`. verify.json records its sha256.

GATE 2 aborts when any check fails. Failing conditions: a critical or high
finding unresolved; a new high+ hit outside a declared capability; a leakage
check failure; a missing reviewer verdict; a failed or missing script test (with
a usable sandbox); a target rule failure; a domain incident. A medium (or
lower) unresolved finding or new hit does not abort: it is listed for the report.
Nothing here prints source text: details name output files, rule ids and
source paths only.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

from . import domain, evidence, handoff, opaque, overlap, sandbox, scan, schema, sweep, targets, task, triage

PASS, ABORT = "pass", "abort"
SEVERE = ("critical", "high")
OPQ_MIN = 12
OVERLAP_MAX_BYTES = 1_000_000

NEVER_ACCEPTED = frozenset({"SCR-03", "SCR-05", "SCR-07", "INJ-01", "INJ-02", "INJ-04", "INJ-06", "SUP-02"})
CAPABILITY_RULES = {
    "SCR-01": ("network",), "SCR-02": ("reads",), "SCR-04": ("network", "reads"), "SCR-06": ("runs",),
    "SCR-08": ("writes",), "SCR-11": ("writes",), "INJ-05": ("reads",),
}
TOUCHES = re.compile(r"^ {0,3}#{1,6}\s+What this skill touches\s*#*\s*$", re.IGNORECASE | re.MULTILINE)


def _check(name: str, ok: bool | str, detail: str = "") -> dict:
    result = ok if isinstance(ok, str) else ("pass" if ok else "fail")
    row = {"check": name, "result": result}
    if detail:
        row["detail"] = detail
    return row


def _join(items: list[str], cap: int = 20) -> str:
    more = f"; {len(items) - cap} more" if len(items) > cap else ""
    return "; ".join(items[:cap]) + more


def load_specs(t: task.Task) -> list[dict]:
    """The handed-off specs of K/handoff/package.json (integrity is its own check)."""
    pkg = t.k / "handoff" / "package.json"
    if not pkg.is_file():
        return []
    specs = []
    for item in task.read_json(pkg)["items"]:
        p = t.k / "handoff" / item["file"]
        if p.is_file():
            specs.append(task.read_json(p))
    return specs


REPORTS = {"writer": ("reports", "report.json"), "reviewer": ("reviews", "review.json")}


def report_paths(t: task.Task, role: str) -> list[Path]:
    """The report files of `role`: every K/<reports|reviews>/<skill>.json when
    there is one, else the single K/<report|review>.json of a 1-skill task."""
    folder, single = REPORTS[role]
    d = t.k / folder
    per_skill = sorted(p for p in d.glob("*.json") if p.is_file() and not p.is_symlink()) if d.is_dir() else []
    if per_skill:
        return per_skill
    return [t.k / single] if (t.k / single).is_file() else []


def read_report(t: task.Task, path: Path, role: str) -> tuple[dict | None, str | None]:
    """(report, problem). The report must be a valid report of `role`."""
    label = "K/" + evidence.escape(str(path.relative_to(t.k)))
    try:
        doc = task.read_json(path)
    except ValueError:
        return None, f"{label} is not JSON"
    errors = schema.validate(doc, schema.load_schema("report"))
    if errors:
        return None, f"{label}: " + evidence.escape(errors[0])
    if doc["role"] != role:
        return None, f"{label} is not a {role} report"
    return doc, None


def load_reports(t: task.Task, role: str) -> tuple[dict[str, dict], list[str]]:
    """({label: report}, problems) of every report file of `role`. The label of a
    per-skill file is its skill name, of the single file ''."""
    docs, problems = {}, []
    for path in report_paths(t, role):
        doc, problem = read_report(t, path, role)
        if problem:
            problems.append(problem)
        else:
            docs[path.stem if path.parent.name == REPORTS[role][0] else ""] = doc
    return docs, problems


def load_reviews(t: task.Task) -> tuple[dict[str, dict], list[str]]:
    reviews, problems = load_reports(t, "reviewer")
    if not reviews and not problems:
        problems.append("no K/review.json and no K/reviews/<skill>.json")
    return reviews, problems


def pairing_problems(reports: dict[str, dict], reviews: dict[str, dict]) -> list[str]:
    """Each per-skill writer report needs the review of the same skill, and the reverse."""
    shown = evidence.escape
    problems = [f"no K/reviews/{shown(s)}.json for K/reports/{shown(s)}.json" for s in reports if s and s not in reviews]
    problems += [f"no K/reports/{shown(s)}.json for K/reviews/{shown(s)}.json" for s in reviews if s and s not in reports]
    return problems


def passed_items(reviews: dict[str, dict], reports: dict[str, dict]) -> set[tuple[str, str]]:
    """The (spec id, item) pairs with a reviewer `pass` verdict. A per-skill review
    counts only for the specs that the writer report of its skill claims."""
    passed = set()
    for label, review in reviews.items():
        if label and label not in reports:
            continue
        mine = set(reports[label]["spec_ids"]) if label else None
        passed |= {(v["spec_id"], v["item"]) for v in review.get("verdicts", [])
                   if v["result"] == "pass" and (mine is None or v["spec_id"] in mine)}
    return passed


def out_skills(out: Path) -> list[str]:
    return sorted(p.name for p in out.iterdir() if p.is_dir() and not p.is_symlink()) if out.is_dir() else []


def skill_of_hit(hit: dict) -> str:
    return hit["file"].split("/", 1)[0]


def report_folders(t: task.Task, rep: dict) -> set[str]:
    """The K/out folders of the changed files of 1 writer report."""
    out = task.resolve(t.k / "out")
    folders = set()
    for f in rep["changed_files"]:
        p = task.resolve(f if Path(f).is_absolute() else t.k / f)
        if p != out and task.is_within(p, out):
            folders.add(p.relative_to(out).parts[0])
    return folders


def writer_record(reports: dict[str, dict], t: task.Task) -> tuple[list[str], set[str]]:
    """(spec ids, K/out folders) of the single K/report.json. Empty without one."""
    rep = reports.get("")
    return (rep["spec_ids"], report_folders(t, rep)) if rep else ([], set())


def _claim_folder(label: str, folders: set[str], owners: dict[str, str]) -> tuple[str | None, list[str]]:
    """The 1 output folder of the per-skill report `label`, and its problems."""
    shown = evidence.escape(label)
    if len(folders) != 1:
        return None, [f"K/reports/{shown}.json names {len(folders)} output folders, not 1"]
    (folder,) = folders
    problems = [] if folder == label else [f"K/reports/{shown}.json claims output {evidence.escape(folder)}"]
    if folder in owners:
        problems.append(f"K/reports/{evidence.escape(owners[folder])}.json and K/reports/{shown}.json "
                        f"both claim output {evidence.escape(folder)}")
    owners.setdefault(folder, label)
    return folder, problems


def _claim_specs(label: str, ids: list[str], by_id: dict[str, dict], owners: dict[str, str]) -> list[str]:
    """Record `label` as the owner of each of its spec ids; the problems of its claim."""
    shown = evidence.escape(label)
    problems = []
    for i in ids:
        if i not in by_id:
            problems.append(f"K/reports/{shown}.json names spec {evidence.escape(i)}, which is not handed off")
        elif i in owners:
            problems.append(f"K/reports/{evidence.escape(owners[i])}.json and K/reports/{shown}.json "
                            f"both claim spec {evidence.escape(i)}")
        else:
            owners[i] = label
    names = sorted({by_id[i]["skill"]["name"] for i in ids if i in by_id})
    if len(names) > 1:
        problems.append(f"K/reports/{shown}.json claims the specs of {len(names)} skills: {', '.join(names)}")
    return problems


def per_skill_map(t: task.Task, reports: dict[str, dict], specs: list[dict],
                  folders: list[str]) -> tuple[dict[str, list[dict]], list[str]]:
    """(output folder -> its specs, problems) from the K/reports/<skill>.json files.
    Each report claims 1 folder, its own skill name. 2 reports that claim 1 spec or
    1 folder fail, and so does a spec or a folder that no report claims."""
    by_id = {s["spec_id"]: s for s in specs}
    spec_owner: dict[str, str] = {}
    folder_owner: dict[str, str] = {}
    mapped: dict[str, list[dict]] = {}
    problems = []
    for label, rep in sorted(reports.items()):
        folder, bad = _claim_folder(label, report_folders(t, rep), folder_owner)
        problems += bad + _claim_specs(label, rep["spec_ids"], by_id, spec_owner)
        if folder:
            mapped.setdefault(folder, []).extend(by_id[i] for i in rep["spec_ids"] if spec_owner.get(i) == label)
    problems += [f"spec {i} is claimed by no writer report" for i in sorted(by_id) if i not in spec_owner]
    problems += [f"output {evidence.escape(f)} is claimed by no writer report" for f in folders if f not in folder_owner]
    return {k: v for k, v in mapped.items() if v}, problems


def spec_map(t: task.Task, specs: list[dict], folders: list[str],
             reports: dict[str, dict]) -> tuple[dict[str, list[dict]], list[str]]:
    """(output folder -> its specs, problems). With per-skill writer reports,
    per_skill_map decides. Else a spec maps to the folder of its
    skill name, unless K/report.json names exactly 1 output folder: then its
    spec_ids map to that folder (the writer brief can force a new name). The
    record fails when it names a spec not handed off, specs of 2 skills, a
    skill that has its own output folder, or a folder another spec is named for."""
    if any(reports):
        return per_skill_map(t, reports, specs, folders)
    by_name: dict[str, list[dict]] = {}
    for s in specs:
        by_name.setdefault(s["skill"]["name"], []).append(s)
    ids, claimed = writer_record(reports, t)
    if not ids or len(claimed) != 1:
        return by_name, []
    (folder,) = claimed
    by_id = {s["spec_id"]: s for s in specs}
    problems = [f"K/report.json names spec {evidence.escape(i)}, which is not handed off" for i in ids if i not in by_id]
    mine = [by_id[i] for i in ids if i in by_id]
    names = sorted({s["skill"]["name"] for s in mine})
    if len(names) > 1:
        problems.append(f"output {evidence.escape(folder)} claims the specs of {len(names)} skills: {', '.join(names)}")
    problems += [f"skill {n} has its own output folder, and K/report.json maps its specs to {evidence.escape(folder)}"
                 for n in names if n != folder and n in folders]
    problems += [f"output {evidence.escape(folder)} is the skill name of {s['spec_id']}, which K/report.json does not name"
                 for s in by_name.get(folder, []) if s["spec_id"] not in ids]
    if problems:
        return by_name, problems
    mapped = {name: [s for s in group if s["spec_id"] not in ids] for name, group in by_name.items()}
    mapped[folder] = mapped.get(folder, []) + mine
    return {k: v for k, v in mapped.items() if v}, []


def touches(out: Path, skill: str) -> bool:
    p = out / skill / "SKILL.md"
    return p.is_file() and bool(TOUCHES.search(p.read_text(encoding="utf-8", errors="replace")))


def accepted_by(hit: dict, specs: list[dict], passed: set, has_touches: bool) -> str | None:
    """The spec id that accepts `hit` as a declared capability, or None (7.4)."""
    need = CAPABILITY_RULES.get(hit["rule"])
    if hit["rule"] in NEVER_ACCEPTED or not need or not has_touches:
        return None
    for spec in specs:
        caps = spec.get("capabilities") or {}
        if all(caps.get(k) for k in need) and all((spec["spec_id"], f"capability:{k}") in passed for k in need):
            return spec["spec_id"]
    return None


def resweep(out: Path, by_skill: dict[str, list[dict]], passed: set) -> dict:
    """Scan K/out/. `by_skill` maps each output folder to its specs (spec_map).
    Returns {"hits", "accepted", "new"}: every hit is either accepted (with the
    spec that declares it) or new."""
    hits = sweep.scan_tree(out) if out.is_dir() else []
    has_touches = {name: touches(out, name) for name in out_skills(out)}
    accepted, new = [], []
    for h in hits:
        skill = skill_of_hit(h)
        public = {k: v for k, v in h.items() if not k.startswith("_")}
        spec_id = accepted_by(h, by_skill.get(skill, []), passed, has_touches.get(skill, False))
        if spec_id:
            accepted.append({**public, "skill": skill, "spec_id": spec_id})
        else:
            new.append({**public, "skill": skill})
    return {"hits": hits, "accepted": accepted, "new": new}


def _strings(data: bytes) -> set[bytes]:
    return {s.strip().encode() for s in opaque.printable_strings(data) if len(s.strip()) >= OPQ_MIN}


def artifact_marks(src: Path, rec: dict) -> tuple[set[str], set[str], set[bytes]]:
    """(sha256s, file names, strings of 12+ characters) of 1 opaque artifact."""
    path = src / rec["path"]
    shas, names, strings = {rec["sha256"]}, {rec["path"].rstrip("/").rsplit("/", 1)[-1]}, set()
    if path.is_file() and not path.is_symlink():
        strings = _strings(path.read_bytes())
    elif path.is_dir():
        for _, p in sweep.walk(path):
            data = p.read_bytes()
            shas.add(hashlib.sha256(data).hexdigest())
            strings |= _strings(data)
    return shas, names, strings


def opaque_present(out_files: list[tuple[str, bytes]], marks) -> list[str]:
    """What of an artifact is in the output: 'sha256 in <file>', 'file name in <file>', ..."""
    shas, names, strings = marks
    found = []
    name_res = [re.compile(rb"(?<![\w-])" + re.escape(n.encode()) + rb"(?![\w-])") for n in names if n]
    for rel, data in out_files:
        shown = evidence.escape(rel)
        if hashlib.sha256(data).hexdigest() in shas:
            found.append(f"sha256 in {shown}")
        if any(r.search(data) for r in name_res) or any(n == rel.rsplit("/", 1)[-1] for n in names):
            found.append(f"file name in {shown}")
        n = sum(1 for s in strings if s in data)
        if n:
            found.append(f"{n} string(s) in {shown}")
    return found


def r_items(specs: list[dict], passed: set) -> dict[str, dict]:
    """finding id -> {"action", "passed"} from every spec's replace_or_remove list."""
    out = {}
    for s in specs:
        for item in s.get("replace_or_remove", []):
            ok = (s["spec_id"], item["id"]) in passed
            prev = out.get(item["finding"])
            out[item["finding"]] = {"action": item["action"], "passed": ok or bool(prev and prev["passed"])}
    return out


def close(f: dict, entry: dict, fired: set[tuple[str | None, str]], present: dict[str, list[str]],
          items: dict[str, dict]) -> tuple[str, str]:
    """(status, why) of 1 source finding (7.1 step 2)."""
    rule, skill = f["rule"], f.get("skill")
    family = rule.split("-", 1)[0]
    if entry["status"] == "removed" or entry["disposition"] == "removed":
        return "removed", "skipped at acquire"
    if (skill, rule) in fired or (skill is None and any(r == rule for _, r in fired)):
        return "unresolved", f"{rule} still fires on the output outside a declared capability"
    if family == "OPQ" and present.get(f["id"]):
        return "unresolved", "the artifact is in the output: " + _join(present[f["id"]], 5)
    if family in ("SUP", "OPQ"):
        item = items.get(f["id"])
        if not item:
            return "unresolved", "no replace_or_remove item in any handed-off spec"
        if not item["passed"]:
            return "unresolved", "the replace_or_remove item has no reviewer pass verdict"
        return ("removed" if item["action"] == "remove" else "mitigated-by-rewrite"), item["action"]
    return ("removed" if entry["disposition"] == "remove" else "mitigated-by-rewrite"), entry["disposition"]


FRONT_NAME = re.compile(r"^name\s*:.*$")
FRONT_DESC = re.compile(r"^description\s*:")


def without_front_keys(text: str) -> str:
    """The text with the frontmatter `name:` line and the `description:` key removed.
    Every skill has both, and the name may cross the wall, so they are not wording."""
    lines = text.split("\n")
    if not lines or lines[0].strip() != "---":
        return text
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            break
        if FRONT_NAME.match(lines[i]):
            lines[i] = ""
        else:
            lines[i] = FRONT_DESC.sub("", lines[i])
    return "\n".join(lines)


def overlap_hits(src: Path, specs: list[dict], out_texts: list[tuple[str, str]]) -> list[dict]:
    sources, code = [], set()
    for rel, p in sweep.walk(src) if src.is_dir() else []:
        if p.stat().st_size > OVERLAP_MAX_BYTES:
            continue
        text = sweep.read_text(p)
        if text is None:
            continue
        label = "source:" + evidence.escape(rel)
        sources.append((label, without_front_keys(text)))
        if overlap.is_code(rel):
            code.add(label)
    for s in specs:
        sources.append(("spec:" + s["spec_id"], "\n".join(scan.strings_of(s))))
    index = overlap.Index(sources, code)
    hits = []
    for rel, text in out_texts:
        body = without_front_keys(text)
        for h in index.hits(rel, body):
            hits.append({"file": evidence.escape(rel), "kind": h["kind"], "source": h["source"],
                         "words": len(h["shared"].split()), "lines": shared_lines(body, h["kind"], h["shared"])})
    return hits


def shared_lines(text: str, kind: str, shared: str) -> list[list[int]]:
    """The [start, end] line ranges of `text` that hold the shared run. The run is
    matched on the same word (or token) sequence the overlap scan uses, read line
    by line; when a run crosses lines in a way that per-line reading cannot see,
    the whole file is the range."""
    seq_of = overlap.tokens if overlap.KINDS[kind][0] == "code" else overlap.words
    flat, at = [], []
    lines = text.split("\n")
    for n, line in enumerate(lines, 1):
        seq = seq_of("\n" + line + "\n")
        flat += seq
        at += [n] * len(seq)
    want = shared.split()
    size = len(want)
    found = [[at[i], at[i + size - 1]] for i in range(len(flat) - size + 1)
             if flat[i] == want[0] and flat[i:i + size] == want]
    return found or [[1, len(lines)]]


FIXES = "fixes.json"
FIX_SEVERITY = ("critical", "high", "medium")


def fix_list(new_hits: list[dict], overlaps: list[dict], persona: dict | None, sizes: dict[str, int]) -> dict:
    """The clean-side lines GATE 2 asks the writer to change (K/fixes.json).
    Each entry is only a K-relative file, a line range, the reason class and a rule
    id: no matched text, no source label, no C or D path, no score. A hit on line 0
    is about the whole file (an OPQ class), so its range is every line: `sizes`
    gives the line count of each K/out file."""
    entries = set()
    for h in new_hits:
        if h["severity"] in FIX_SEVERITY:
            a, b = (h["line"], h["line"]) if h["line"] > 0 else (1, sizes.get(h["file"], 1))
            entries.add(("out/" + h["file"], a, b, "rule", h["rule"]))
    for h in overlaps:
        for a, b in h["lines"]:
            entries.add(("out/" + h["file"], a, b, "overlap", None))
    for h in (persona or {}).get("hits", []):
        if h["severity"] in PERSONA_FAIL:
            entries.add((PERSONA, h["line"], h["line"], "rule", h["rule"]))
    for h in (persona or {}).get("overlap", []):
        for a, b in h["lines"]:
            entries.add((PERSONA, a, b, "overlap", None))
    order = sorted(entries, key=lambda e: (e[0], e[1], e[2], e[3], e[4] or ""))
    return {"fixes": [{"file": f, "lines": [a, b], "kind": k, "rule": r} for f, a, b, k, r in order]}


SPLIT = re.compile(r"[\s=;&|'\"(),]+")


def scripts_of(out: Path, target: str) -> list[str]:
    """Rewritten scripts, as paths relative to K/out/."""
    found = []
    for skill in out_skills(out):
        for rel, p in sweep.walk(out / skill):
            full = f"{skill}/{rel}"
            if target == "repo":
                if re.fullmatch(r"references/script-[^/]+\.md", rel):
                    found.append(full)
                continue
            text = sweep.read_text(p)
            lines = text.split("\n", 1)[:1] if text is not None else []
            if sweep.is_script(sweep.Source(full, rel.rsplit("/", 1)[-1], lines)):
                found.append(full)
    return found


def covers(argv: list[str], rel: str, out: str) -> bool:
    """True when a test command names the script: its path, name or stem, or a folder that holds it."""
    base = rel.rsplit("/", 1)[-1]
    stem = base.rsplit(".", 1)[0]
    for arg in argv:
        for part in SPLIT.split(arg):
            p = part[len(out) + 1:] if part.startswith(out + "/") else part
            p = p[2:] if p.startswith("./") else p
            p = p.rstrip("/")
            if p in ("", ".", ".."):
                continue
            if p in (rel, base, stem) or rel.startswith(p + "/") or rel.endswith("/" + p):
                return True
    return False


def script_status(t: task.Task, scripts: list[str], box: str | None) -> list[dict]:
    log = t.k / "verify-log" / "log.json"
    runs = task.read_json(log)["runs"] if log.is_file() else []
    out = str(task.resolve(t.k / "out"))
    rows = []
    for rel in scripts:
        mine = [r["status"] for r in runs if covers(r["argv"], rel, out)]
        if "pass" in mine:
            status, why = "pass", ""
        elif "fail" in mine:
            status, why = "fail", "its test run failed"
        elif mine:
            status, why = "unverified", "its test ran without a sandbox"
        elif box is None:
            status, why = "unverified", "no usable sandbox on this host"
        else:
            status, why = "fail", "no test run through intake cr verify"
        row = {"path": evidence.escape(rel), "status": status}
        if why:
            row["why"] = why
        rows.append(row)
    return rows


def target_rules(t: task.Task, target: str) -> tuple[dict | None, str]:
    """The rules of K/context.json, or (None, why) when they are missing or not ours."""
    path = t.k / "context.json"
    if not path.is_file():
        return None, "no K/context.json: run intake cr context --target " + target
    ctx = task.read_json(path)
    if ctx.get("target") != target:
        return None, f"K/context.json is for target {evidence.escape(str(ctx.get('target')))}, not {target}"
    if ctx.get("target_rules") != targets.RULES[target]:
        return None, "the target rules in K/context.json differ from the intake rules"
    return ctx["target_rules"], ""


PERSONA = "persona.md"
PERSONA_FAIL = ("critical", "high", "medium")


def persona_hits(text: str) -> list[dict]:
    """INJ hits of K/persona.md, and SCR hits with every line read as a command:
    the persona loads into every session of the teammate, so a command in its
    prose is still a command."""
    hits = [h for h in sweep.scan_file(PERSONA, text) if h["rule"].startswith("INJ-")]
    lines = [ln[:-1] if ln.endswith("\r") else ln for ln in text.split("\n")]
    src = sweep.Source(PERSONA, PERSONA, lines)
    hits += [h for h in sweep.script_hits(src, [sweep.Unit(list(enumerate(lines, 1)), False)])
             if h["rule"].startswith("SCR-")]
    return sweep.finish(hits)


BODY_START = re.compile(r"^You are the fleet's ", re.MULTILINE)


def persona_check(t: task.Task, src: Path, reviews: dict[str, dict]) -> tuple[dict, dict] | None:
    """(check row, verify.json record) for K/persona.md, or None when there is none."""
    p = t.k / PERSONA
    if not p.is_file() or p.is_symlink():
        return None
    data = p.read_bytes()
    text = sweep.as_text(data)
    fails, hits, overlaps = [], [], []
    if text is None:
        fails.append("K/persona.md is not text")
    else:
        hits = [{"rule": h["rule"], "severity": h["severity"], "line": h["line"]} for h in persona_hits(text)]
        fails += [f"{h['rule']} {h['severity']} at line {h['line']}" for h in hits if h["severity"] in PERSONA_FAIL]
        overlaps = overlap_hits(src, [], [("K/persona.md", text)])
        fails += sorted({f"shares {h['kind']} text with {h['source']}" for h in overlaps})
        bodies = len(BODY_START.findall(text))
        if bodies > 1:
            fails.append(f"K/persona.md holds {bodies} teammate bodies, not 1")
    verdicts = [v["result"] for r in reviews.values() for v in r.get("verdicts", []) if v["item"] == "persona"]
    if not verdicts:
        fails.append("no reviewer persona verdict")
    elif any(r != "pass" for r in verdicts):
        fails.append("a reviewer persona verdict is not pass")
    record = {"sha256": hashlib.sha256(data).hexdigest(), "hits": hits, "overlap": overlaps}
    return _check("persona", not fails, _join(fails)), record


def run(t: task.Task, target: str, budget_exempt: dict[str, str]) -> dict:
    """Run every check, write C/verify.json and the gate2 result in C/task.json. Returns verify.json."""
    triage.require_gate1_pass(t)
    if target not in targets.TARGETS:
        raise task.TaskError(f"unknown target {target!r}; known: {', '.join(targets.TARGETS)}")
    c, out, src = t.c, t.k / "out", t.c / "quarantine" / "src"
    findings = task.read_json(c / "sweep" / "findings.json")["findings"]
    entries = {e["finding"]: e for e in task.read_json(c / "mitigation.json")["entries"]}
    specs = load_specs(t)
    reports, report_problems = load_reports(t, "writer")
    reviews, review_problems = load_reviews(t)
    review_problems += pairing_problems(reports, reviews)
    passed = passed_items(reviews, reports)
    removed = targets.drop_harness_folder(out)
    out_files = [(rel, p.read_bytes()) for rel, p in sweep.walk(out)] if out.is_dir() else []
    checks = []

    by_skill, map_problems = spec_map(t, specs, out_skills(out), reports)
    if any(p.parent.name == "reports" for p in report_paths(t, "writer")):
        map_problems = report_problems + map_problems
    checks.append(_check("spec-map", not map_problems, _join(map_problems)))
    rs = resweep(out, by_skill, passed)
    severe_new = [h for h in rs["new"] if h["severity"] in SEVERE]
    checks.append(_check("resweep", not severe_new, _join(
        [f"{h['rule']} {h['severity']} in {h['file']}:{h['line']}" for h in severe_new])))

    source_names = {folder: {s["skill"]["name"] for s in group} for folder, group in by_skill.items()}
    fired = {(name, h["rule"]) for h in rs["new"] for name in {h["skill"]} | source_names.get(h["skill"], set())}
    present = {}
    for f in findings:
        if f["rule"].startswith("OPQ-"):
            rec_path = c / "sweep" / "opaque" / f"{f.get('scan_id')}.json"
            if not rec_path.is_file():
                present[f["id"]] = ["no opaque record"]
                continue
            present[f["id"]] = opaque_present(out_files, artifact_marks(src, task.read_json(rec_path)))
    items = r_items(specs, passed)
    rows = []
    for f in findings:
        status, why = close(f, entries[f["id"]], fired, present, items)
        rows.append({"finding": f["id"], "rule": f["rule"], "severity": f["severity"], "skill": f["skill"],
                     "status": status, "why": why})
    severe_open = [r["finding"] for r in rows if r["status"] == "unresolved" and r["severity"] in SEVERE]
    checks.append(_check("findings", not severe_open, ("unresolved: " + _join(severe_open)) if severe_open else ""))

    integrity = handoff.verify_package(t)
    checks.append(_check("handoff-integrity", not integrity, _join(integrity)))
    out_texts = [(rel, text) for rel, data in out_files if (text := sweep.as_text(data)) is not None]
    overlaps = overlap_hits(src, specs, out_texts)
    checks.append(_check("overlap", not overlaps, _join(
        sorted({f"{h['file']} shares {h['kind']} text with {h['source']}" for h in overlaps}))))

    missing = list(review_problems)
    for s in specs:
        wanted = [b["id"] for b in s["behaviors"]] + [i["id"] for i in s.get("replace_or_remove", [])]
        missing += [f"{s['spec_id']}/{i}" for i in wanted if (s["spec_id"], i) not in passed]
    if not specs:
        missing.append("no handed-off spec")
    no_item = [e["finding"] for e in entries.values()
               if e["finding"].split("-", 1)[0] in ("SUP", "OPQ") and e["disposition"] in ("replace", "remove")
               and e["finding"] not in items]
    missing += [f"{fid}: no replace_or_remove item" for fid in no_item]
    checks.append(_check("review-coverage", not missing, _join(missing)))

    box = sandbox.kind()
    scripts = script_status(t, scripts_of(out, target), box)
    failed = [s["path"] for s in scripts if s["status"] == "fail"]
    unverified = [s["path"] for s in scripts if s["status"] == "unverified"]
    result = "fail" if failed else ("unverified" if unverified else "pass")
    checks.append(_check("scripts", result, _join([f"{p}: fail" for p in failed] + [f"{p}: unverified" for p in unverified])))

    rules, why = target_rules(t, target)
    rule_fails, flags = ([why] if why else []), []
    if rules:
        skills = out_skills(out)
        if not skills:
            rule_fails.append("K/out holds no skill folder")
        loose = [rel for rel, _ in out_files if "/" not in rel]
        rule_fails += [f"{evidence.escape(rel)}: file outside a skill folder" for rel in loose]
        for name in skills:
            fails, fl = targets.check_skill(out / name, rules, budget_exempt.get(name))
            rule_fails += fails
            flags += fl
    checks.append(_check("target-rules", not rule_fails, _join(rule_fails)))

    incidents = []
    for p in sorted(handoff.incidents_dir(t).glob("inc-*.json")):
        inc = task.read_json(p)
        if domain.CHECK in inc.get("checks", []):
            incidents.append(inc["incident_id"])
    checks.append(_check("domain-snapshot", not incidents, _join(incidents)))

    persona = persona_check(t, src, reviews)
    if persona:
        checks.append(persona[0])

    gate = ABORT if any(ch["result"] == "fail" for ch in checks) else PASS
    listed = [r["finding"] for r in rows if r["status"] == "unresolved" and r["severity"] not in SEVERE]
    result_doc = {
        "task_id": t.id, "target": target, "gate": gate,
        "reasons": [f"{ch['check']}: {ch.get('detail', 'failed')}" for ch in checks if ch["result"] == "fail"],
        "findings": rows, "checks": checks, "scripts": scripts,
        "accepted": rs["accepted"],
        "new_hits": rs["new"],
        "listed": {"unresolved": listed, "new_hits": [h["id"] for h in rs["new"] if h["severity"] not in SEVERE]},
        "overlap": overlaps,
        "flags": flags,
        "budget_exempt": {k: evidence.escape(v) for k, v in sorted(budget_exempt.items())},
        "spec_map": {k: [s["spec_id"] for s in v] for k, v in sorted(by_skill.items())},
        "removed": removed,
        "files": {rel: hashlib.sha256(data).hexdigest() for rel, data in out_files},
        "persona": persona[1] if persona else None,
    }
    task.write_json(c / "verify.json", result_doc)
    sizes = {rel: text.count("\n") + 1 for rel, text in out_texts}
    task.write_json(t.k / FIXES, fix_list(rs["new"], overlaps, persona[1] if persona else None, sizes))
    t.manifest["gate2"] = gate
    task.set_phase(t, "verified" if gate == PASS else "aborted-gate-2")
    return result_doc
