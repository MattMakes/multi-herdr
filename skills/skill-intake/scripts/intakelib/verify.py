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
   review-binding: each output skill and K/persona.md has the sha256 that a
   done reviewer run recorded (binding.py).
5. scripts: every rewritten script has a test run through `intake cr verify`.
   The log decides, not the sandbox of the host that runs verify.
6. target-rules (7.3), read from K/context.json.
7. domain-snapshot: no domain incident was recorded (6.10).
8. persona, when K/persona.md exists: no INJ or SCR hit of medium or higher
   (SCR runs on every line, prose included), no overlap with the source, 1
   teammate body, and every reviewer `persona` verdict is `pass`. verify.json records its sha256.

GATE 2 aborts when any check fails. Failing conditions: a critical or high
finding unresolved; a new high+ hit outside a declared capability; a leakage
check failure; a missing reviewer verdict; an output a reviewer run did not judge; a failed or missing script test (with
a usable sandbox); a target rule failure; a domain incident. A medium (or
lower) unresolved finding or new hit does not abort: it is listed for the report.
Nothing here prints source text: details name output files, rule ids and
source paths only.
"""

from __future__ import annotations

import hashlib
import re
from dataclasses import dataclass, field
from pathlib import Path

from . import binding, domain, evidence, handoff, opaque, overlap, sandbox, scan, schema, sweep, targets, task, triage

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
    problem = report_problem(doc, role)
    return (None, label + problem) if problem else (doc, None)


def report_problem(doc, role: str) -> str | None:
    """Why `doc` is not a valid report of `role`, as a suffix of its label, or None."""
    errors = schema.validate(doc, schema.load_schema("report"))
    if errors:
        return ": " + evidence.escape(errors[0])
    return None if doc["role"] == role else f" is not a {role} report"


def report_label(path: Path, role: str) -> str:
    """The skill name of a per-skill report file, '' for the single file."""
    return path.stem if path.parent.name == REPORTS[role][0] else ""


def load_reports(t: task.Task, role: str) -> tuple[dict[str, dict], list[str]]:
    """({label: report}, problems) of every report file of `role` (report_label)."""
    read = [(report_label(p, role), *read_report(t, p, role)) for p in report_paths(t, role)]
    return {label: doc for label, doc, _ in read if doc}, [problem for _, _, problem in read if problem]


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
        if not label:
            passed |= review_passes(review, None)
        elif label in reports:
            passed |= review_passes(review, set(reports[label]["spec_ids"]))
    return passed


def review_passes(review: dict, specs: set[str] | None) -> set[tuple[str, str]]:
    """The pass verdicts of 1 review, only for `specs` when it is not None."""
    return {(v["spec_id"], v["item"]) for v in review.get("verdicts", [])
            if v["result"] == "pass" and (specs is None or v["spec_id"] in specs)}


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
    return ([p for i in ids if (p := _claim_spec(label, i, by_id, owners))]
            + _mixed_skills(f"K/reports/{evidence.escape(label)}.json", skill_names(ids, by_id)))


def skill_names(ids: list[str], by_id: dict[str, dict]) -> list[str]:
    """The source skill names of the handed-off specs among `ids`."""
    return sorted({by_id[i]["skill"]["name"] for i in ids if i in by_id})


def _mixed_skills(claimant: str, names: list[str]) -> list[str]:
    return [f"{claimant} claims the specs of {len(names)} skills: {', '.join(names)}"] if len(names) > 1 else []


def _claim_spec(label: str, spec_id: str, by_id: dict[str, dict], owners: dict[str, str]) -> str | None:
    """Record `label` as the owner of `spec_id`, or return why it cannot own it."""
    shown = evidence.escape(label)
    if spec_id not in by_id:
        return f"K/reports/{shown}.json names spec {evidence.escape(spec_id)}, which is not handed off"
    if spec_id in owners:
        return (f"K/reports/{evidence.escape(owners[spec_id])}.json and K/reports/{shown}.json "
                f"both claim spec {evidence.escape(spec_id)}")
    owners[spec_id] = label
    return None


@dataclass
class Claims:
    """The claims of the per-skill writer reports, built 1 report at a time."""
    by_id: dict[str, dict]
    specs: dict[str, str] = field(default_factory=dict)
    folders: dict[str, str] = field(default_factory=dict)
    mapped: dict[str, list[dict]] = field(default_factory=dict)
    problems: list[str] = field(default_factory=list)

    def add(self, t: task.Task, label: str, rep: dict) -> None:
        folder, bad = _claim_folder(label, report_folders(t, rep), self.folders)
        self.problems += bad + _claim_specs(label, rep["spec_ids"], self.by_id, self.specs)
        if folder:
            mine = [self.by_id[i] for i in rep["spec_ids"] if self.specs.get(i) == label]
            self.mapped.setdefault(folder, []).extend(mine)

    def unclaimed(self, folders: list[str]) -> list[str]:
        problems = [f"spec {i} is claimed by no writer report" for i in sorted(self.by_id) if i not in self.specs]
        return problems + [f"output {evidence.escape(f)} is claimed by no writer report"
                           for f in folders if f not in self.folders]


def per_skill_map(t: task.Task, reports: dict[str, dict], specs: list[dict],
                  folders: list[str]) -> tuple[dict[str, list[dict]], list[str]]:
    """(output folder -> its specs, problems) from the K/reports/<skill>.json files.
    Each report claims 1 folder, its own skill name. 2 reports that claim 1 spec or
    1 folder fail, and so does a spec or a folder that no report claims."""
    claims = Claims({s["spec_id"]: s for s in specs})
    for label, rep in sorted(reports.items()):
        claims.add(t, label, rep)
    return {k: v for k, v in claims.mapped.items() if v}, claims.problems + claims.unclaimed(folders)


def by_skill_name(specs: list[dict]) -> dict[str, list[dict]]:
    by_name: dict[str, list[dict]] = {}
    for s in specs:
        by_name.setdefault(s["skill"]["name"], []).append(s)
    return by_name


def _single_problems(folder: str, ids: list[str], specs: list[dict], folders: list[str]) -> list[str]:
    """Why the single K/report.json cannot map its specs to `folder`."""
    by_id = {s["spec_id"]: s for s in specs}
    names = skill_names(ids, by_id)
    return (_unknown_ids(ids, by_id) + _mixed_skills(f"output {evidence.escape(folder)}", names)
            + _own_folders(folder, names, folders) + _named_for(folder, ids, specs))


def _unknown_ids(ids: list[str], by_id: dict[str, dict]) -> list[str]:
    return [f"K/report.json names spec {evidence.escape(i)}, which is not handed off" for i in ids if i not in by_id]


def _own_folders(folder: str, names: list[str], folders: list[str]) -> list[str]:
    """Each source skill whose specs K/report.json moves to `folder` while it has its own output folder."""
    return [f"skill {n} has its own output folder, and K/report.json maps its specs to {evidence.escape(folder)}"
            for n in names if n != folder and n in folders]


def _named_for(folder: str, ids: list[str], specs: list[dict]) -> list[str]:
    """Each spec that is named for `folder` and that K/report.json does not claim."""
    return [f"output {evidence.escape(folder)} is the skill name of {s['spec_id']}, which K/report.json does not name"
            for s in by_skill_name(specs).get(folder, []) if s["spec_id"] not in ids]


def _moved(specs: list[dict], ids: list[str], folder: str) -> dict[str, list[dict]]:
    """Each spec in the folder of its skill name, except `ids`, which go to `folder`."""
    mapped = by_skill_name([s for s in specs if s["spec_id"] not in ids])
    mapped[folder] = mapped.get(folder, []) + [s for s in specs if s["spec_id"] in ids]
    return mapped


def single_map(t: task.Task, reports: dict[str, dict], specs: list[dict],
               folders: list[str]) -> tuple[dict[str, list[dict]], list[str]]:
    """A spec maps to the folder of its skill name, unless K/report.json names
    exactly 1 output folder: then its spec_ids map to that folder (the writer
    brief can force a new name). The record fails when it names a spec not
    handed off, specs of 2 skills, a skill that has its own output folder, or a
    folder another spec is named for."""
    ids, claimed = writer_record(reports, t)
    if not ids or len(claimed) != 1:
        return by_skill_name(specs), []
    (folder,) = claimed
    problems = _single_problems(folder, ids, specs, folders)
    return (by_skill_name(specs), problems) if problems else (_moved(specs, ids, folder), [])


def spec_map(t: task.Task, specs: list[dict], folders: list[str],
             reports: dict[str, dict]) -> tuple[dict[str, list[dict]], list[str]]:
    """(output folder -> its specs, problems): per_skill_map with per-skill writer
    reports, else single_map."""
    mapper = per_skill_map if any(reports) else single_map
    return mapper(t, reports, specs, folders)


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
    return [script_row(rel, [r["status"] for r in runs if covers(r["argv"], rel, out)], box) for rel in scripts]


def script_verdict(statuses: list[str], box: str | None) -> tuple[str, str]:
    """(status, why) of 1 script from the statuses of the logged runs that cover it.
    The log decides; the sandbox of this host matters only when no run covers it."""
    if statuses:
        return logged_verdict(statuses)
    return ("unverified", "no usable sandbox on this host") if box is None else (
        "fail", "no test run through intake cr verify")


def logged_verdict(statuses: list[str]) -> tuple[str, str]:
    """(status, why) of a script that at least 1 logged run covers: a pass wins, then a fail."""
    if "pass" in statuses:
        return "pass", ""
    return ("fail", "its test run failed") if "fail" in statuses else ("unverified", "its test ran without a sandbox")


def script_row(rel: str, statuses: list[str], box: str | None) -> dict:
    status, why = script_verdict(statuses, box)
    row = {"path": evidence.escape(rel), "status": status}
    return {**row, "why": why} if why else row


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
    fails, found = persona_text(src, sweep.as_text(data))
    fails += persona_verdict_fails(reviews)
    return _check("persona", not fails, _join(fails)), {"sha256": hashlib.sha256(data).hexdigest(), **found}


def persona_text(src: Path, text: str | None) -> tuple[list[str], dict]:
    """(fails, {"hits", "overlap"}) of the persona text: scanner hits, source
    overlap and the count of teammate bodies."""
    if text is None:
        return ["K/persona.md is not text"], {"hits": [], "overlap": []}
    hits = [{"rule": h["rule"], "severity": h["severity"], "line": h["line"]} for h in persona_hits(text)]
    overlaps = overlap_hits(src, [], [("K/persona.md", text)])
    fails = [f"{h['rule']} {h['severity']} at line {h['line']}" for h in hits if h["severity"] in PERSONA_FAIL]
    fails += sorted({f"shares {h['kind']} text with {h['source']}" for h in overlaps})
    return fails + body_fails(text), {"hits": hits, "overlap": overlaps}


def body_fails(text: str) -> list[str]:
    bodies = len(BODY_START.findall(text))
    return [f"K/persona.md holds {bodies} teammate bodies, not 1"] if bodies > 1 else []


def persona_verdict_fails(reviews: dict[str, dict]) -> list[str]:
    verdicts = [v["result"] for r in reviews.values() for v in r.get("verdicts", []) if v["item"] == "persona"]
    if not verdicts:
        return ["no reviewer persona verdict"]
    return ["a reviewer persona verdict is not pass"] if any(r != "pass" for r in verdicts) else []


@dataclass
class RoleReports:
    """The writer reports and reviews of a task, with what GATE 2 reads from them."""
    reports: dict[str, dict]
    reviews: dict[str, dict]
    map_problems: list[str]
    review_problems: list[str]
    passed: set[tuple[str, str]]


def role_reports(t: task.Task) -> RoleReports:
    """A broken per-skill writer report fails the spec map. A broken single
    K/report.json is ignored there: the specs then map by skill name."""
    reports, report_problems = load_reports(t, "writer")
    reviews, review_problems = load_reviews(t)
    return RoleReports(reports, reviews, per_skill_only(t, report_problems),
                       review_problems + pairing_problems(reports, reviews), passed_items(reviews, reports))


def per_skill_only(t: task.Task, problems: list[str]) -> list[str]:
    """`problems` when the writer reports are per-skill files, else none."""
    return problems if any(p.parent.name == REPORTS["writer"][0] for p in report_paths(t, "writer")) else []


@dataclass
class Gate:
    """The inputs of 1 verify run, the results each check adds, and the check rows in order."""
    t: task.Task
    target: str
    budget_exempt: dict[str, str]
    roles: RoleReports
    removed: list
    out_files: list[tuple[str, bytes]]
    specs: list[dict]
    findings: list[dict]
    entries: dict[str, dict]
    checks: list[dict] = field(default_factory=list)
    by_skill: dict[str, list[dict]] = field(default_factory=dict)
    rs: dict = field(default_factory=dict)
    items: dict[str, dict] = field(default_factory=dict)
    rows: list[dict] = field(default_factory=list)
    out_texts: list[tuple[str, str]] = field(default_factory=list)
    overlaps: list[dict] = field(default_factory=list)
    scripts: list[dict] = field(default_factory=list)
    flags: list = field(default_factory=list)
    persona: tuple[dict, dict] | None = None

    @property
    def out(self) -> Path:
        return self.t.k / "out"

    @property
    def src(self) -> Path:
        return self.t.c / "quarantine" / "src"

    def add(self, name: str, ok: bool | str, detail: str = "") -> None:
        self.checks.append(_check(name, ok, detail))


def open_gate(t: task.Task, target: str, budget_exempt: dict[str, str]) -> Gate:
    removed = targets.drop_harness_folder(t.k / "out")
    return Gate(t, target, budget_exempt, role_reports(t), removed, read_out(t.k / "out"), load_specs(t),
                task.read_json(t.c / "sweep" / "findings.json")["findings"], mitigation_entries(t))


def read_out(out: Path) -> list[tuple[str, bytes]]:
    return [(rel, p.read_bytes()) for rel, p in sweep.walk(out)] if out.is_dir() else []


def mitigation_entries(t: task.Task) -> dict[str, dict]:
    return {e["finding"]: e for e in task.read_json(t.c / "mitigation.json")["entries"]}


def check_spec_map(g: Gate) -> None:
    g.by_skill, problems = spec_map(g.t, g.specs, out_skills(g.out), g.roles.reports)
    problems = g.roles.map_problems + problems
    g.add("spec-map", not problems, _join(problems))


def check_resweep(g: Gate) -> None:
    g.rs = resweep(g.out, g.by_skill, g.roles.passed)
    severe = [h for h in g.rs["new"] if h["severity"] in SEVERE]
    g.add("resweep", not severe, _join([f"{h['rule']} {h['severity']} in {h['file']}:{h['line']}" for h in severe]))


def fired_rules(by_skill: dict[str, list[dict]], new_hits: list[dict]) -> set[tuple[str, str]]:
    """(skill name, rule) of each new hit, under its output folder and each source skill name it maps to."""
    names = {folder: {s["skill"]["name"] for s in group} for folder, group in by_skill.items()}
    return {(name, h["rule"]) for h in new_hits for name in {h["skill"]} | names.get(h["skill"], set())}


def artifact_presence(g: Gate, f: dict) -> list[str]:
    """What of the opaque artifact of finding `f` is in the output."""
    rec = g.t.c / "sweep" / "opaque" / f"{f.get('scan_id')}.json"
    if not rec.is_file():
        return ["no opaque record"]
    return opaque_present(g.out_files, artifact_marks(g.src, task.read_json(rec)))


def finding_row(f: dict, status: str, why: str) -> dict:
    return {"finding": f["id"], "rule": f["rule"], "severity": f["severity"], "skill": f["skill"],
            "status": status, "why": why}


def check_findings(g: Gate) -> None:
    g.items = r_items(g.specs, g.roles.passed)
    g.rows = finding_rows(g)
    severe = [r["finding"] for r in g.rows if r["status"] == "unresolved" and r["severity"] in SEVERE]
    g.add("findings", not severe, ("unresolved: " + _join(severe)) if severe else "")


def finding_rows(g: Gate) -> list[dict]:
    """1 row per source finding with how it closes (7.1 step 2)."""
    fired = fired_rules(g.by_skill, g.rs["new"])
    present = {f["id"]: artifact_presence(g, f) for f in g.findings if f["rule"].startswith("OPQ-")}
    return [finding_row(f, *close(f, g.entries[f["id"]], fired, present, g.items)) for f in g.findings]


def check_handoff(g: Gate) -> None:
    integrity = handoff.verify_package(g.t)
    g.add("handoff-integrity", not integrity, _join(integrity))


def check_overlap(g: Gate) -> None:
    g.out_texts = [(rel, text) for rel, data in g.out_files if (text := sweep.as_text(data)) is not None]
    g.overlaps = overlap_hits(g.src, g.specs, g.out_texts)
    g.add("overlap", not g.overlaps, _join(
        sorted({f"{h['file']} shares {h['kind']} text with {h['source']}" for h in g.overlaps})))


def unpassed(specs: list[dict], passed: set[tuple[str, str]]) -> list[str]:
    """<spec id>/<item> of each requirement without a pass verdict."""
    return [m for s in specs for m in spec_unpassed(s, passed)] if specs else ["no handed-off spec"]


def spec_unpassed(spec: dict, passed: set[tuple[str, str]]) -> list[str]:
    wanted = [b["id"] for b in spec["behaviors"]] + [i["id"] for i in spec.get("replace_or_remove", [])]
    return [f"{spec['spec_id']}/{i}" for i in wanted if (spec["spec_id"], i) not in passed]


def without_item(entries: dict[str, dict], items: dict[str, dict]) -> list[str]:
    """Each SUP or OPQ entry to replace or remove that no spec has a replace_or_remove item for."""
    return [f"{e['finding']}: no replace_or_remove item" for e in entries.values()
            if e["finding"].split("-", 1)[0] in ("SUP", "OPQ") and e["disposition"] in ("replace", "remove")
            and e["finding"] not in items]


def check_coverage(g: Gate) -> None:
    missing = g.roles.review_problems + unpassed(g.specs, g.roles.passed) + without_item(g.entries, g.items)
    g.add("review-coverage", not missing, _join(missing))


def check_review_binding(g: Gate) -> None:
    """Each output skill, and K/persona.md, is what a done reviewer run judged (binding.py)."""
    single = "" in g.roles.reviews
    covered = {s: single or s in g.roles.reviews for s in out_skills(g.out)}
    found = binding.problems(g.t, domain.take(g.t)["files"], covered)
    g.add("review-binding", not found, _join(found))


def check_scripts(g: Gate) -> None:
    g.scripts = script_status(g.t, scripts_of(g.out, g.target), sandbox.kind())
    failed = [f"{s['path']}: fail" for s in g.scripts if s["status"] == "fail"]
    unverified = [f"{s['path']}: unverified" for s in g.scripts if s["status"] == "unverified"]
    g.add("scripts", "fail" if failed else ("unverified" if unverified else "pass"), _join(failed + unverified))


def rule_failures(g: Gate, rules: dict) -> tuple[list[str], list]:
    """(fails, flags) of the target rules over K/out."""
    skills = out_skills(g.out)
    results = [targets.check_skill(g.out / name, rules, g.budget_exempt.get(name)) for name in skills]
    return layout_fails(g, skills) + concat(r[0] for r in results), concat(r[1] for r in results)


def layout_fails(g: Gate, skills: list[str]) -> list[str]:
    """No skill folder, and each file directly in K/out."""
    fails = [] if skills else ["K/out holds no skill folder"]
    return fails + [f"{evidence.escape(rel)}: file outside a skill folder" for rel, _ in g.out_files if "/" not in rel]


def concat(parts) -> list:
    return [x for part in parts for x in part]


def check_target_rules(g: Gate) -> None:
    rules, why = target_rules(g.t, g.target)
    fails, g.flags = rule_failures(g, rules) if rules else ([], [])
    fails = ([why] if why else []) + fails
    g.add("target-rules", not fails, _join(fails))


def check_incidents(g: Gate) -> None:
    found = [inc["incident_id"] for p in sorted(handoff.incidents_dir(g.t).glob("inc-*.json"))
             if domain.CHECK in (inc := task.read_json(p)).get("checks", [])]
    g.add("domain-snapshot", not found, _join(found))


def check_persona(g: Gate) -> None:
    g.persona = persona_check(g.t, g.src, g.roles.reviews)
    if g.persona:
        g.checks.append(g.persona[0])


CHECKS = (check_spec_map, check_resweep, check_findings, check_handoff, check_overlap, check_coverage,
          check_review_binding, check_scripts, check_target_rules, check_incidents, check_persona)


def listed(g: Gate) -> dict:
    """The medium (or lower) unresolved findings and new hits, which do not abort."""
    return {"unresolved": [r["finding"] for r in g.rows if r["status"] == "unresolved" and r["severity"] not in SEVERE],
            "new_hits": [h["id"] for h in g.rs["new"] if h["severity"] not in SEVERE]}


def result_doc(g: Gate, gate: str) -> dict:
    """C/verify.json: the outcome, the hits, then the records of the output."""
    return {**outcome_part(g, gate), "accepted": g.rs["accepted"], "new_hits": g.rs["new"], "listed": listed(g),
            "overlap": g.overlaps, "flags": g.flags, **record_part(g)}


def outcome_part(g: Gate, gate: str) -> dict:
    reasons = [f"{ch['check']}: {ch.get('detail', 'failed')}" for ch in g.checks if ch["result"] == "fail"]
    return {"task_id": g.t.id, "target": g.target, "gate": gate, "reasons": reasons,
            "findings": g.rows, "checks": g.checks, "scripts": g.scripts}


def record_part(g: Gate) -> dict:
    return {"budget_exempt": {k: evidence.escape(v) for k, v in sorted(g.budget_exempt.items())},
            "spec_map": {k: [s["spec_id"] for s in v] for k, v in sorted(g.by_skill.items())},
            "removed": g.removed, "files": {rel: hashlib.sha256(data).hexdigest() for rel, data in g.out_files},
            "persona": g.persona[1] if g.persona else None}


def write_fixes(g: Gate, persona: dict | None) -> None:
    sizes = {rel: text.count("\n") + 1 for rel, text in g.out_texts}
    task.write_json(g.t.k / FIXES, fix_list(g.rs["new"], g.overlaps, persona, sizes))


def close_gate(g: Gate) -> dict:
    """Write C/verify.json, K/fixes.json and the gate2 result. Returns verify.json."""
    gate = ABORT if any(ch["result"] == "fail" for ch in g.checks) else PASS
    doc = result_doc(g, gate)
    task.write_json(g.t.c / "verify.json", doc)
    write_fixes(g, doc["persona"])
    g.t.manifest["gate2"] = gate
    task.set_phase(g.t, "verified" if gate == PASS else "aborted-gate-2")
    return doc


def run(t: task.Task, target: str, budget_exempt: dict[str, str]) -> dict:
    """Run every check, write C/verify.json and the gate2 result in C/task.json. Returns verify.json."""
    triage.require_gate1_pass(t)
    if target not in targets.TARGETS:
        raise task.TaskError(f"unknown target {target!r}; known: {', '.join(targets.TARGETS)}")
    g = open_gate(t, target, budget_exempt)
    for check in CHECKS:
        check(g)
    return close_gate(g)
