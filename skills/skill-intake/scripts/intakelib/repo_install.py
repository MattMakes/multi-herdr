"""Stage 13, repo target: bundled skills and their bookkeeping in a multi-herdr
checkout (spec 8.2, 8.3, 8.4, 9.1).

Without a mapping, install writes only the answer-independent set of 8.2: the
skills, `skills/copied.json`, the skills README section, `docs/cleanroom/<name>/`
and `REPO_ORIGINAL` in the skills catalog test. With a mapping (`--mapping FILE`)
it also writes the files of the chosen option. Every write is idempotent: a
second run replaces its own sections, rows and list entries and never adds a
duplicate. C/repo-install.json records what an earlier run installed, so a
later run reuses those names instead of renaming them as collisions.

The tool leaves the Claude-teammate count assertions alone. The controller runs
the gate and updates the count tests that fail with "left: N, right: N+1".

Mapping file (JSON):
  {"option": 1 | 2 | 3,
   "teammate": "<new name>", "brief_description": "<= 120 chars",   (options 1, 2)
   "offer_when": ["<glob>", ...], "requires": ["godot", ...],      (optional, options 1, 2)
   "existing": ["<teammate>", ...],                                (options 2, 3)
   "field": "available_skills" | "skills"}                         (default available_skills)
The new teammate's persona body is K/persona.md, written by the writer role.
"""

from __future__ import annotations

import dataclasses
import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

from . import discover, evidence, install, roster, targets, task, verify

STATE = "repo-install.json"
PERSONA = "persona.md"
KIND = "own text (clean-room)"
FIELDS = ("available_skills", "skills")
REQUIRES = ("xcode", "blender", "godot", "git-lfs")
BRIEF_MAX = 120
PERSONA_MAX = 16 * 1024
MAX_SUFFIX = 99

CATALOG = "crates/horch-core/tests/skills_catalog.rs"
COPIED = "skills/copied.json"
SKILLS_README = "skills/README.md"
TEAMMATES_README = "teammates/README.md"
TEAMS_DOC = "docs/skills-and-teams.md"
CHANGELOG = "CHANGELOG.md"
TEAMMATES_BEFORE = "## The effort-matrix personas"
TEAMS_SECTION = "## The domain teams"


def plain(text: str) -> str:
    """Escape every code point that is not plain (spec 3.6) except newlines, with no cap."""
    return "".join(ch if ch == "\n" or evidence._plain(ord(ch)) else evidence._code(ord(ch)) for ch in text)


def one_line(text: str) -> str:
    return " ".join(plain(text).split())


def code_list(names: list[str]) -> str:
    q = [f"`{n}`" for n in names]
    return q[0] if len(q) == 1 else ", ".join(q[:-1]) + " and " + q[-1]


def _read(repo: Path, rel: str) -> str:
    return (repo / rel).read_text(encoding="utf-8")


class Changed(set):
    """The files a run changed. `touched` holds every file the run wrote or checked;
    `created` holds those that did not exist before this run wrote them."""

    def __init__(self, items=()):
        super().__init__(items)
        self.touched: set[str] = set()
        self.created: set[str] = set()


def _write(repo: Path, rel: str, text: str, changed: Changed) -> None:
    p = repo / rel
    changed.touched.add(rel)
    if p.is_file() and p.read_text(encoding="utf-8") == text:
        return
    if not p.exists():
        changed.created.add(rel)
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")
    changed.add(rel)


def add_rust_list(text: str, const: str, names: list[str]) -> str:
    """Add `names` to `const <const>: &[&str] = &[...]`, each at its sorted place."""
    lines = text.splitlines(keepends=True)
    head = next((i for i, ln in enumerate(lines) if ln.startswith(f"const {const}: &[&str] = &[")), None)
    if head is None:
        raise task.TaskError(f"no const {const} list")
    end = next(i for i in range(head + 1, len(lines)) if lines[i].startswith("];"))
    item = re.compile(r'^\s+"([^"]+)",\s*$')
    for name in sorted(set(names)):
        present = [item.match(lines[i]).group(1) for i in range(head + 1, end) if item.match(lines[i])]
        if name in present:
            continue
        at = next((i for i in range(head + 1, end) if item.match(lines[i]) and item.match(lines[i]).group(1) > name),
                  end)
        lines.insert(at, f'    "{name}",\n')
        end += 1
    return "".join(lines)


def put_section(text: str, heading: str, body: str, before: str | None = None, end_of: str | None = None) -> str:
    """Replace the section `heading` (to the next heading of its level or higher) with
    `heading` + `body`, or insert it before the line `before`, at the end of the section
    `end_of`, or at the end of the file."""
    level = len(heading.split(" ", 1)[0])
    lines = text.splitlines(keepends=True)
    section = [heading + "\n", "\n"] + [ln + "\n" for ln in body.rstrip("\n").split("\n")] + ["\n"]

    def next_heading(start: int, lvl: int) -> int:
        for i in range(start, len(lines)):
            m = re.match(r"^(#+) ", lines[i])
            if m and len(m.group(1)) <= lvl:
                return i
        return len(lines)

    if heading + "\n" in lines:
        start = lines.index(heading + "\n")
        lines[start:next_heading(start + 1, level)] = section
        return "".join(lines)
    at = len(lines)
    if before and before + "\n" in lines:
        at = lines.index(before + "\n")
    elif end_of and end_of + "\n" in lines:
        at = next_heading(lines.index(end_of + "\n") + 1, len(end_of.split(" ", 1)[0]))
    if at == len(lines):
        if lines and not lines[-1].endswith("\n"):
            lines[-1] += "\n"
        if lines and lines[-1].strip():
            lines.append("\n")
    lines[at:at] = section
    return "".join(lines)


def drop_section(text: str, heading: str) -> str:
    """Remove the section `heading` (to the next heading of its level or higher)."""
    level = len(heading.split(" ", 1)[0])
    lines = text.splitlines(keepends=True)
    if heading + "\n" not in lines:
        return text
    start = lines.index(heading + "\n")
    end = next((i for i in range(start + 1, len(lines))
                if (m := re.match(r"^(#+) ", lines[i])) and len(m.group(1)) <= level), len(lines))
    return "".join(lines[:start] + lines[end:])


def remove_from_list(text: str, key: str, names: list[str]) -> str:
    """Take `names` out of the frontmatter list `key`; a list left empty loses its line."""
    lines = text.splitlines(keepends=True)
    b = roster.bounds(lines)
    if b is None:
        return text
    for i in range(b[0], b[1]):
        m = roster._KEY.match(lines[i].rstrip("\n"))
        if not m or m.group(1) != key:
            continue
        items = roster.flow(m.group(2).strip())
        if items is not None:
            left = [x for x in items if x not in names]
            lines[i:i + 1] = [f"{key}: [{', '.join(left)}]\n"] if left else []
            return "".join(lines)
        j = i + 1
        while j < b[1] and roster._ITEM.match(lines[j].rstrip("\n")):
            j += 1
        block = [(ln, roster.unquote(roster._ITEM.match(ln.rstrip("\n")).group(1))) for ln in lines[i + 1:j]]
        left = [ln for ln, x in block if x not in names]
        lines[i:j] = ([lines[i]] + left) if left else []
        return "".join(lines)
    return text


def parse_mapping(path: Path, repo: Path) -> dict:
    """Read and check the mapping answer. Every error is a caller mistake (exit 2)."""
    try:
        doc = task.read_json(path)
    except (OSError, ValueError) as e:
        raise task.TaskError(f"--mapping {path}: not a readable JSON file") from e
    if not isinstance(doc, dict):
        raise task.TaskError("--mapping must be a JSON object")
    allowed = {"option", "teammate", "brief_description", "offer_when", "requires", "existing", "field"}
    extra = sorted(set(doc) - allowed)
    if extra:
        raise task.TaskError(f"--mapping has unknown keys: {evidence.escape(', '.join(extra))}")
    option = doc.get("option")
    if option not in (1, 2, 3):
        raise task.TaskError("--mapping option must be 1, 2 or 3")
    field = doc.get("field", "available_skills")
    if field not in FIELDS:
        raise task.TaskError("--mapping field must be available_skills or skills")
    out = {"option": option, "field": field, "teammate": None, "brief_description": None,
           "offer_when": [], "requires": [], "existing": []}
    if option in (1, 2):
        name, brief = doc.get("teammate"), doc.get("brief_description")
        if not isinstance(name, str) or not discover.NAME.match(name):
            raise task.TaskError("--mapping teammate must be a lower-case name with dashes")
        if (not isinstance(brief, str) or not 0 < len(brief) <= BRIEF_MAX or plain(brief) != brief
                or any(c in brief for c in "\"\\\n")):
            raise task.TaskError(f"--mapping brief_description must be 1 line of 1 to {BRIEF_MAX} plain characters"
                                 " with no quote or backslash")
        offer = doc.get("offer_when", [])
        if not isinstance(offer, list) or not all(isinstance(g, str) and re.fullmatch(r"[A-Za-z0-9._*?-]+", g)
                                                  for g in offer):
            raise task.TaskError("--mapping offer_when must be a list of file name globs")
        req = doc.get("requires", [])
        if not isinstance(req, list) or not all(r in REQUIRES for r in req):
            raise task.TaskError(f"--mapping requires takes only {', '.join(REQUIRES)}")
        out.update(teammate=name, brief_description=brief, offer_when=offer, requires=req)
    elif "teammate" in doc or "brief_description" in doc:
        raise task.TaskError("--mapping option 3 adds no new teammate: drop teammate and brief_description")
    existing = doc.get("existing", [])
    if not isinstance(existing, list) or not all(isinstance(n, str) for n in existing):
        raise task.TaskError("--mapping existing must be a list of teammate names")
    if option in (2, 3) and not existing:
        raise task.TaskError(f"--mapping option {option} needs existing teammates")
    if option == 1 and existing:
        raise task.TaskError("--mapping option 1 adds the skills to no existing teammate: drop existing")
    check_existing(repo, existing)
    out["existing"] = sorted(set(existing))
    return out


INTAKE_BASE = "report-worker"


def check_existing(repo: Path, existing: list[str]) -> None:
    """Refuse a teammate that has no file, and an intake role. A teammate that exists is
    accepted, offered or not: `offered: false` keeps it out of the orchestrator's roster only."""
    known = dict(roster.registered(repo / "teammates"))
    for name in existing:
        if name not in known:
            raise task.TaskError(f"--mapping existing names a teammate that has no file under "
                                 f"teammates/: {evidence.escape(name)}")
        if known[name].get("base") == INTAKE_BASE:
            raise task.TaskError(f"--mapping existing: {name} is an intake role (base: {INTAKE_BASE}). "
                                 f"An imported skill is never attached to a role that judges imports")


def read_persona(t: task.Task, vdoc: dict) -> str:
    """K/persona.md: the writer role's persona body for the new teammate. GATE 2
    must have checked these exact bytes (the sha256 in verify.json `persona`)."""
    p = t.k / PERSONA
    if not p.is_file() or p.is_symlink():
        raise task.TaskError(f"no K/{PERSONA}: the writer role writes the new teammate's persona body")
    raw = p.read_bytes()
    rec = vdoc.get("persona")
    if not rec:
        raise task.TaskError(f"GATE 2 did not check K/{PERSONA}: run intake verify --target repo again")
    if hashlib.sha256(raw).hexdigest() != rec.get("sha256"):
        raise task.TaskError(f"K/{PERSONA} changed after GATE 2: run intake verify --target repo again")
    if len(raw) > PERSONA_MAX:
        raise task.TaskError(f"K/{PERSONA} is over {PERSONA_MAX} bytes")
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise task.TaskError(f"K/{PERSONA} is not UTF-8") from e
    if plain(text) != text:
        raise task.TaskError(f"K/{PERSONA} holds a character that is not plain text")
    if not text.strip() or any(ln.strip() == "---" for ln in text.splitlines()):
        raise task.TaskError(f"K/{PERSONA} is empty or holds a --- line")
    return text.strip("\n") + "\n"


def load_state(t: task.Task, repo: Path) -> dict:
    p = t.c / STATE
    if not p.is_file():
        return {"repo": str(repo), "skills": {}, "cleanroom": None, "teammate": None, "mapping": None,
                "created": [], "edits": {}, "removed": []}
    state = task.read_json(p)
    for key, empty in (("created", []), ("edits", {}), ("removed", [])):
        state.setdefault(key, empty)
    if state.get("repo") != str(repo):
        raise task.TaskError(f"this task installed into {state.get('repo')}, not {repo}")
    return state


def source_line(prov: dict) -> tuple[str, str, str]:
    """(source, licence, version) for the docs, escaped and without machine paths. The
    version is `commit <sha>` for git, else `sha256 <content hash>`."""
    src = prov["source"]
    if src["kind"] == "github" and src.get("url"):
        where = evidence.escape(src["url"].removesuffix(".git"))
    else:
        where = f"a {src['kind']} source named `{evidence.escape(Path(src['input'].rstrip('/')).name)}`"
    lic = prov.get("licence") or {}
    licence = evidence.escape(lic.get("spdx") or f"licence class {lic.get('class', 'none')}")
    if src.get("commit"):
        version = f"commit `{evidence.escape(src['commit'][:12])}`"
    else:
        version = f"sha256 `{evidence.escape((prov.get('archive_sha256') or prov.get('content_sha256') or '')[:12])}`"
    return where, licence, version


def write_copied(repo: Path, names: dict[str, str], exempt: dict[str, str], changed: Changed) -> None:
    doc = json.loads(_read(repo, COPIED))
    keep = [e for e in doc["skills"] if e["name"] not in names.values()]
    for skill, name in names.items():
        entry = {"name": name, "copied_files": [], "verbatim": False}
        if exempt.get(skill):
            entry["budget_exempt"] = exempt[skill]
        keep.append(entry)
    doc["skills"] = sorted(keep, key=lambda e: e["name"])
    _write(repo, COPIED, json.dumps(doc, indent=2, ensure_ascii=False) + "\n", changed)


def write_skills_readme(repo: Path, cr: str, names: list[str], changed: Changed) -> None:
    text = put_section(_read(repo, SKILLS_README), f"## Clean-room intake: {cr}", skills_readme_body(cr, names))
    _write(repo, SKILLS_README, text, changed)


def skills_readme_body(cr: str, names: list[str]) -> str:
    belong, they = ("belongs", "It is") if len(names) == 1 else ("belong", "They are")
    return "\n".join([
        f"{code_list(names)} {belong} to no phase. {they} own text, written clean-room with `skill-intake`.",
        "",
        f"The specs the writer worked from and the sweep result are in [docs/cleanroom/{cr}/](../docs/cleanroom/{cr}/).",
        "",
        "| Skill | Kind |",
        "| --- | --- |",
        *[f"| [{n}]({n}/SKILL.md) | {KIND} |" for n in sorted(names)],
    ])


def render_spec(spec: dict) -> str:
    s = spec["skill"]
    out = [f"# {one_line(spec['title'])}", "", f"Spec `{spec['spec_id']}` for the skill `{s['name']}`.", "",
           plain(spec["summary"]), "", "## Purpose", "", plain(s["purpose"]), ""]

    def bullets(title: str, items: list[str]) -> None:
        if items:
            out.extend([f"## {title}", "", *[f"- {one_line(x)}" for x in items], ""])

    bullets("Triggers", s.get("triggers", []))
    bullets("Outputs", s.get("outputs", []))
    caps = spec.get("capabilities") or {}
    bullets("Capabilities", [f"{k}: {', '.join(v)}" for k, v in sorted(caps.items()) if v])
    bullets("Replaced or removed", [f"{r['id']} ({r['finding']}): {r['action']}. {r['behavior']}"
                                    for r in spec.get("replace_or_remove", [])])
    bullets("Public contract", [f"{c['kind']} `{c['name']}`: {c['description']}"
                                for c in spec.get("public_contract", [])])
    bullets("Behaviors", [f"{b['id']}. Given {b['given']}, when {b['when']}, then {b['then']}"
                          for b in spec["behaviors"]])
    bullets("Errors", spec.get("errors", []))
    bullets("Invariants", spec.get("invariants", []))
    bullets("Test scenarios", [f"{x['id']}. {x['description']} Expected: {x['expected']}"
                               for x in spec["test_scenarios"]])
    bullets("Open questions", spec.get("open_questions", []))
    return "\n".join(out).rstrip("\n") + "\n"


def write_cleanroom(t: task.Task, repo: Path, cr: str, installed: list[dict], prov: dict,
                    vdoc: dict, changed: Changed) -> None:
    rel = f"docs/cleanroom/{cr}"
    specs = verify.load_specs(t)
    files = []
    for n, spec in enumerate(sorted(specs, key=lambda s: s["spec_id"]), 1):
        fname = f"{n}-{spec['spec_id'].removeprefix('spec-')}.md"
        _write(repo, f"{rel}/{fname}", render_spec(spec), changed)
        files.append((fname, one_line(spec["title"])))
    where, licence, version = source_line(prov)
    names = [r["name"] for r in installed]
    readme = "\n".join([
        f"# Clean-room specs: {cr}", "",
        f"These specs are the only thing that crossed from the source to the writer of {code_list(names)}.", "",
        f"- **Source:** {where}, {licence}, {version}. Imported with `skill-intake`.",
        "- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own"
        " words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour"
        " and hold no text or code from the source.",
        f"- **Writer side:** a writer role worker that never opened the source built the"
        f" {'skill' if len(names) == 1 else 'skills'} from these files"
        " alone. A reviewer checked the skills against them.",
        "- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it."
        " [provenance.json](provenance.json) records the source.", "",
        "| Spec | What it covers |", "| --- | --- |",
        *[f"| [{f}]({f}) | {title} |" for f, title in files],
    ]) + "\n"
    _write(repo, f"{rel}/README.md", readme, changed)
    src = prov["source"]
    record = {
        "task_id": t.id, "fetched_at": prov.get("fetched_at"),
        "source": {"kind": src["kind"],
                   "name": evidence.escape(src["url"] if src["kind"] == "github" and src.get("url")
                                           else Path(src["input"].rstrip("/")).name),
                   "ref": evidence.escape(src["ref"]) if src.get("ref") else None,
                   "commit": evidence.escape(src["commit"]) if src.get("commit") else None,
                   "subdir": evidence.escape(src["subdir"]) if src.get("subdir") else None},
        "content_sha256": prov.get("content_sha256"), "archive_sha256": prov.get("archive_sha256"),
        "licence": {k: (evidence.escape(v) if isinstance(v, str) else v)
                    for k, v in (prov.get("licence") or {}).items() if k in ("spdx", "class", "flag")},
        "skills": [{"name": r["name"], "renamed_from": r["renamed_from"], "sha256": r["sha256"]} for r in installed],
        "gate2": vdoc.get("gate"),
    }
    _write(repo, f"{rel}/provenance.json", json.dumps(record, indent=2, ensure_ascii=False) + "\n", changed)
    _write(repo, f"{rel}/sweep.md", render_sweep(t, cr, vdoc), changed)


def render_sweep(t: task.Task, cr: str, vdoc: dict) -> str:
    fpath, mpath = t.c / "sweep" / "findings.json", t.c / "mitigation.json"
    findings = task.read_json(fpath)["findings"] if fpath.is_file() else []
    plan = {e["finding"]: e for e in (task.read_json(mpath)["entries"] if mpath.is_file() else [])}
    status = {r["finding"]: r["status"] for r in vdoc.get("findings", [])}
    sev = ("critical", "high", "medium", "low", "info")
    out = [f"# Security sweep: {cr}", "", f"GATE 1: {t.manifest.get('gate1')}. GATE 2: {vdoc.get('gate')}.", "",
           "| Severity | Findings |", "| --- | --- |",
           *[f"| {s} | {sum(1 for f in findings if f['severity'] == s)} |" for s in sev], ""]
    if findings:
        out += ["| Finding | Severity | Skill | Disposition | Verify status |", "| --- | --- | --- | --- | --- |"]
        for f in sorted(findings, key=lambda f: (sev.index(f["severity"]), f["id"])):
            skill = evidence.escape(f["skill"]) if f.get("skill") else "-"
            disp = plan.get(f["id"], {}).get("disposition", "-")
            out.append(f"| `{f['id']}` | {f['severity']} | `{skill}` | {evidence.escape(str(disp))} |"
                       f" {status.get(f['id'], '-')} |")
        out.append("")
        ev = [f"{f['id']}: {f['evidence']['untrusted']}" for f in findings if (f.get("evidence") or {}).get("untrusted")]
        if ev:
            out.append(evidence.markdown(ev).rstrip("\n"))
            out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def sibling_lines(repo: Path) -> dict[str, list[str]]:
    """The shared read-only allowed_tools lines (#58) and the compaction amounts of the first
    visible claude/sonnet teammate, copied as they are."""
    for name, fm in roster.visible(repo / "teammates"):
        if fm.get("agent") != "claude" or fm.get("model") != "sonnet":
            continue
        lines = (repo / "teammates" / f"{name}.md").read_text(encoding="utf-8").splitlines()
        at = next((i for i, ln in enumerate(lines) if ln.startswith("allowed_tools: [") and ln != "allowed_tools: []"),
                  None)
        if at is None:
            continue
        tools = ([lines[at - 1]] if at and lines[at - 1].startswith("#") and "#58" in lines[at - 1] else []) + [lines[at]]
        compact = [ln for ln in lines if ln.startswith(("compact_window:", "compact_at:"))]
        return {"tools": tools, "compact": compact}
    raise task.TaskError("no claude/sonnet teammate with a shared allowed_tools list to copy (#58)")


def teammate_name(repo: Path, want: str, state: dict) -> str:
    if state.get("teammate") and (repo / "teammates" / f"{state['teammate']}.md").is_file():
        return state["teammate"]
    name, n = want, 2
    while os.path.lexists(repo / "teammates" / f"{name}.md"):
        if n > MAX_SUFFIX:
            raise install.Unresolvable(f"no free teammate name for {want} after {MAX_SUFFIX} tries")
        name = f"{want}-{n}"
        n += 1
    return name


def teammate_text(name: str, mapping: dict, skills: list[str], persona: str, sib: dict) -> str:
    fm = ["---", f"name: {name}", f'brief_description: "{mapping["brief_description"]}"', "base: fleet-worker",
          "agent: claude", *sib["tools"], "phase: implementation", "model: sonnet"]
    if mapping["offer_when"]:
        fm.append(f"offer_when: [{', '.join(json.dumps(g) for g in mapping['offer_when'])}]")
    else:
        fm.append("# Offered everywhere: the skills need no project marker.")
    if mapping["requires"]:
        fm.append(f"requires: [{', '.join(mapping['requires'])}]")
    fm += ["fallbacks: [codex-sol]",
           "# medium: the worker follows a written skill. tune-fleet can retune it.",
           "effort: medium", *sib["compact"], "permission_mode: auto", "inherit_plugins: false",
           "# Clean-room skills from skill-intake; see docs/cleanroom/.",
           f"skills: [{', '.join(sorted(skills))}]",
           "mcp_servers: {}",
           "# Fleet rule: no subagents. Ask the orchestrator for more workers.",
           "disallowed_tools: [Agent]",
           "# Stale external copies of the fleet briefing; the repo carries the real one.",
           "disabled_skills: [herdr-orchestrator, herdr-worker]", "---"]
    return "\n".join(fm) + "\n" + persona


@dataclasses.dataclass
class Intake:
    repo: Path
    state: dict
    changed: Changed
    vdoc: dict
    mapping: dict | None = None
    persona: str | None = None
    names: list[str] = dataclasses.field(default_factory=list)
    cr: str = ""

    def read(self, rel: str) -> str:
        return _read(self.repo, rel)

    def write(self, rel: str, text: str) -> None:
        _write(self.repo, rel, text, self.changed)


def write_mapping(intake: Intake) -> str | None:
    mapping = intake.mapping
    if mapping["option"] == 3 and intake.state.get("teammate"):
        retract_teammate(intake.repo, intake.state["teammate"], intake.state, intake.changed)
    new = write_new_teammate(intake) if mapping["option"] in (1, 2) else None
    update_existing(intake)
    write_intake_notes(intake, new)
    return new


def write_intake_notes(intake: Intake, new: str | None) -> None:
    text = teams_doc_text(new, intake.mapping, intake.names)
    intake.write(TEAMS_DOC, put_section(intake.read(TEAMS_DOC), f"### Clean-room intake: {intake.cr}", text,
                                        end_of=TEAMS_SECTION))
    line = changelog_line(new, intake.mapping["existing"], intake.names, intake.cr)
    intake.write(CHANGELOG, changelog(intake.read(CHANGELOG), line, f"`docs/cleanroom/{intake.cr}/`"))


def write_new_teammate(intake: Intake) -> str:
    new = teammate_name(intake.repo, intake.mapping["teammate"], intake.state)
    intake.state["teammate"] = new
    text = teammate_text(new, intake.mapping, intake.names, intake.persona, sibling_lines(intake.repo))
    intake.write(f"teammates/{new}.md", text)
    intake.write(TEAMMATES_README, put_section(intake.read(TEAMMATES_README), f"## The {new} teammate",
                                               teammates_readme_body(intake, new), before=TEAMMATES_BEFORE))
    return new


def teammates_readme_body(intake: Intake, new: str) -> str:
    offer_when = intake.mapping["offer_when"]
    offered = (f"It is offered only in a project with {code_list(offer_when)}."
               if offer_when else "It is offered in every project.")
    return "\n".join([
        "| teammate | phase | agent, model, effort | fallback | use for |", "|---|---|---|---|---|",
        f"| `{new}` | implementation | claude, sonnet, medium | `codex-sol` | {intake.mapping['brief_description']} |",
        "",
        f"It carries {code_list(intake.names)}, written clean-room with `skill-intake` (see"
        f" [docs/cleanroom/{intake.cr}/](../docs/cleanroom/{intake.cr}/)). {offered}"])


def revert_stale_edits(intake: Intake, targets_now: dict[str, str]) -> None:
    edits = intake.state["edits"]
    stale = [rel for rel, old in edits.items() if targets_now.get(rel) != old["field"]]
    for rel in stale:
        revert_edit(intake, rel)


def revert_edit(intake: Intake, rel: str) -> None:
    old = intake.state["edits"].pop(rel)
    if (intake.repo / rel).is_file():
        intake.write(rel, remove_from_list(intake.read(rel), old["field"], old["added"]))
    intake.state["removed"].append(f"{rel} (reverted: {old['field']} {', '.join(old['added'])})")


def update_existing(intake: Intake) -> None:
    field = intake.mapping["field"]
    rels = [f"teammates/{o}.md" for o in intake.mapping["existing"]]
    revert_stale_edits(intake, dict.fromkeys(rels, field))
    for rel in rels:
        add_names(intake, rel, field)


def add_names(intake: Intake, rel: str, field: str) -> None:
    text = intake.read(rel)
    record_added(intake, rel, field, text)
    intake.write(rel, roster.add_to_list(text, field, intake.names))


def record_added(intake: Intake, rel: str, field: str, text: str) -> None:
    absent = [n for n in intake.names if roster.add_to_list(text, field, [n]) != text]
    kept = intake.state["edits"].get(rel, {}).get("added", [])
    intake.state["edits"][rel] = {"field": field, "added": sorted(set(kept) | set(absent))}


def teams_doc_text(new: str | None, mapping: dict, names: list[str]) -> str:
    noun, was = ("skill", "was") if len(names) == 1 else ("skills", "were")
    parts = [f"`{new}` carries the clean-room {noun} {code_list(names)}."] if new else []
    if mapping["existing"]:
        parts.append(existing_sentence(new, mapping, names))
    parts.append(f"The {noun} {was} imported with `skill-intake` (see [skills/README.md](../skills/README.md)).")
    return " ".join(parts)


def existing_sentence(new: str | None, mapping: dict, names: list[str]) -> str:
    noun, it = ("skill", "it") if len(names) == 1 else ("skills", "them")
    what = it if new else f"the clean-room {noun} {code_list(names)}"
    also = "also " if new else ""
    who = code_list(mapping["existing"])
    return f"{who} {also}{name_verb(mapping['existing'])} {what} {load_clause(mapping, names)}."


def load_clause(mapping: dict, names: list[str]) -> str:
    it, loads = ("it", "it loads") if len(names) == 1 else ("them", "they load")
    if mapping["field"] == "available_skills":
        return f"under `available_skills`, so a worker loads {it} on demand"
    return f"under `skills`, so {loads} at launch"


def name_verb(existing: list[str]) -> str:
    return "names" if len(existing) == 1 else "name"


def changelog_line(new: str | None, existing: list[str], names: list[str], cr: str) -> str:
    noun = "skill" if len(names) == 1 else "skills"
    line = (f"- New teammate `{new}` carries the new clean-room {noun} {code_list(names)}" if new
            else f"- New clean-room {noun} {code_list(names)}, named by {code_list(existing)}")
    if new and existing:
        line += f", which {code_list(existing)} also {name_verb(existing)}"
    return line + f". Written clean-room with `skill-intake`; specs in `docs/cleanroom/{cr}/`."


def retract_teammate(repo: Path, old: str, state: dict, changed: Changed) -> None:
    """A later mapping adds no new teammate: remove the one an earlier run of this task created."""
    rel = f"teammates/{old}.md"
    if rel in state["created"] and (repo / rel).is_file():
        (repo / rel).unlink()
        changed.add(rel)
        state["created"].remove(rel)
        state["removed"].append(rel)
    _write(repo, TEAMMATES_README, drop_section(_read(repo, TEAMMATES_README), f"## The {old} teammate"), changed)
    state["teammate"] = None


def changelog(text: str, line: str, marker: str) -> str:
    """Put `line` under `## Unreleased`, replacing an earlier line that holds `marker`."""
    lines = text.splitlines(keepends=True)
    if "## Unreleased\n" not in lines:
        raise task.TaskError("CHANGELOG.md has no ## Unreleased section")
    start = lines.index("## Unreleased\n") + 1
    end = next((i for i in range(start, len(lines)) if lines[i].startswith("## ")), len(lines))
    for i in range(start, end):
        if marker in lines[i]:
            lines[i] = line + "\n"
            return "".join(lines)
    at = start
    while at < end and not lines[at].strip():
        at += 1
    if at < end:
        lines.insert(at, line + "\n")
    else:
        lines[start:end] = ["\n", line + "\n", "\n"]
    return "".join(lines)


def install_skills(t: task.Task, repo: Path, state: dict, prov: dict, vdoc: dict,
                   resolve_text: str | None) -> tuple[list[dict], list[str], list[str]]:
    """Install the K/out skills into repo/skills, reusing what an earlier run of this task
    installed. Returns (records of every skill in place, skipped skills, names installed now)."""
    skills = install.out_skills(t)
    skills_dir = repo / "skills"
    resolve = install.parse_resolve(resolve_text, skills)
    done, todo = [], []
    for skill in skills:
        rec = state["skills"].get(skill)
        if rec and (skills_dir / rec["name"]).is_dir() and install.tree_sha256(skills_dir / rec["name"]) == rec["sha256"]:
            done.append(rec)
        else:
            todo.append(skill)
    steps = install.plan(todo, skills_dir, install.owner(prov), {k: v for k, v in resolve.items() if k in todo},
                         t.c / "replaced")
    skipped, new = [], []
    for step in steps:
        if step["action"] == "skip":
            skipped.append(step["skill"])
            continue
        rec = install.install_one(t, prov, step, skills_dir, vdoc["files"], target="repo")
        install.log(t, prov, rec)
        rec = {"skill": step["skill"], "name": rec["name"], "renamed_from": rec["renamed_from"],
               "sha256": rec["sha256"]}
        state["skills"][step["skill"]] = rec
        done.append(rec)
        new.append(rec["name"])
        task.write_json(t.c / STATE, state)
    return sorted(done, key=lambda r: r["skill"]), skipped, new


class DefaultBranch(task.TaskError):
    """The repo is on its default branch: install writes nothing (exit 15)."""


def _git(repo: Path, *args: str) -> str | None:
    try:
        r = subprocess.run(["git", *args], cwd=str(repo), capture_output=True, text=True, timeout=30,
                           stdin=subprocess.DEVNULL)
    except (OSError, subprocess.SubprocessError):
        return None
    return r.stdout.strip() if r.returncode == 0 else None


def default_branch(repo: Path) -> str:
    """`main`, or the branch refs/remotes/origin/HEAD names when it exists."""
    head = _git(repo, "symbolic-ref", "refs/remotes/origin/HEAD")
    return head.removeprefix("refs/remotes/origin/") if head else "main"


def current_branch(repo: Path) -> str | None:
    return _git(repo, "symbolic-ref", "--short", "-q", "HEAD")


def checked_repo(t: task.Task, repo: Path) -> Path:
    repo = task.resolve(repo)
    if not targets.is_multi_herdr(repo):
        raise task.TaskError(f"{repo} is not a multi-herdr checkout: it lacks a marker file of spec 8.1")
    if task.overlaps(repo, t.base):
        raise task.TaskError("the repo and the workspace base overlap")
    refuse_default_branch(repo)
    return repo


def refuse_default_branch(repo: Path) -> None:
    branch = current_branch(repo)
    if branch is None or branch != default_branch(repo):
        return
    raise DefaultBranch(f"refused: {repo} is on its default branch {evidence.escape(branch)}; "
                        "make a feature branch first")


def open_intake(t: task.Task, repo: Path, mapping_path: str | None) -> Intake:
    repo = checked_repo(t, repo)
    vdoc = install.load_verify(t, "repo")
    mapping = parse_mapping(Path(mapping_path), repo) if mapping_path else None
    persona = read_persona(t, vdoc) if mapping and mapping["option"] in (1, 2) else None
    return Intake(repo, load_state(t, repo), Changed(), vdoc, mapping, persona)


def take_installed(intake: Intake, result: tuple[list[dict], list[str], list[str]]) -> tuple[list[dict], list[str]]:
    installed, skipped, fresh = result
    if not installed:
        raise task.TaskError("every skill was skipped: nothing to install")
    intake.changed.update(f"skills/{n}" for n in fresh)
    return installed, skipped


def install_into(t: task.Task, intake: Intake, resolve_text: str | None) -> tuple[list[dict], list[str]]:
    prov = task.read_json(t.c / "provenance.json")
    installed, skipped = take_installed(intake, install_skills(t, intake.repo, intake.state, prov, intake.vdoc,
                                                               resolve_text))
    intake.cr = intake.state["cleanroom"] = intake.state.get("cleanroom") or installed[0]["name"]
    write_answer_independent(t, intake, installed, prov)
    return installed, skipped


def write_answer_independent(t: task.Task, intake: Intake, installed: list[dict], prov: dict) -> None:
    names = {r["skill"]: r["name"] for r in installed}
    intake.names = sorted(names.values())
    write_copied(intake.repo, names, intake.vdoc.get("budget_exempt") or {}, intake.changed)
    intake.write(CATALOG, add_rust_list(intake.read(CATALOG), "REPO_ORIGINAL", intake.names))
    write_skills_readme(intake.repo, intake.cr, intake.names, intake.changed)
    write_cleanroom(t, intake.repo, intake.cr, installed, prov, intake.vdoc, intake.changed)


def record_created(intake: Intake) -> None:
    old_created = set(intake.state["created"])
    stale = old_created - intake.changed.touched if intake.mapping else set()
    intake.state["created"] = sorted(old_created | intake.changed.created)
    for rel in sorted(stale):
        drop_created(intake, rel)


def drop_created(intake: Intake, rel: str) -> None:
    intake.state["created"].remove(rel)
    p = intake.repo / rel
    if not (task.is_within(p.resolve(), intake.repo) and p.is_file()):
        return
    p.unlink()
    intake.changed.add(rel)
    intake.state["removed"].append(rel)


def save_state(t: task.Task, intake: Intake) -> None:
    if intake.mapping:
        intake.state["mapping"] = intake.mapping
    record_created(intake)
    gone = set(intake.state["removed"])
    intake.state["written"] = sorted((set(intake.state.get("written", [])) | set(intake.changed)) - gone)
    task.write_json(t.c / STATE, intake.state)
    task.set_phase(t, "installed" if intake.mapping else "installed-awaiting-mapping")


def report(intake: Intake, rule: str, installed: list[dict], skipped: list[str], new: str | None) -> dict:
    return {"target": "repo", "target_rule": rule, "repo": str(intake.repo), "cleanroom": f"docs/cleanroom/{intake.cr}",
            "installed": [{"name": r["name"], "renamed_from": r["renamed_from"]} for r in installed],
            "skipped": skipped, "mapping": intake.mapping["option"] if intake.mapping else None, "teammate": new,
            "changed": sorted(intake.changed), "removed": list(intake.state["removed"])}


def run(t: task.Task, repo: Path, mapping_path: str | None, resolve_text: str | None, rule: str) -> dict:
    intake = open_intake(t, repo, mapping_path)
    installed, skipped = install_into(t, intake, resolve_text)
    intake.state["target_rule"] = rule
    new = write_mapping(intake) if intake.mapping else None
    save_state(t, intake)
    return report(intake, rule, installed, skipped, new)
