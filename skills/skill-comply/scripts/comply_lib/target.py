import hashlib
import os
import re
import shutil
import subprocess
from dataclasses import dataclass
from fnmatch import fnmatch
from functools import partial, reduce
from pathlib import Path

from comply_lib.rule_paths import rule_paths, rule_was_loaded
from comply_lib.text import explaining, json_object, read_text, redact, require, require_none

SKILL_ID = re.compile(r"[a-z0-9]+(-[a-z0-9]+)*")
PROJECT_SKILLS = ("skills", ".claude/skills")
PYTHON_CACHE = ("__pycache__", "*.pyc")
OPENING_LINES = 5
SIBLING_CALLS = tuple(re.compile(call) for call in (
    rb"horch skills (?:path|read|show) ([a-z0-9]+(?:-[a-z0-9]+)*)", rb"\.\./([a-z0-9]+(?:-[a-z0-9]+)*)/",
    rb"""/\s*["']([a-z0-9]+(?:-[a-z0-9]+)*)["']\s*/""", rb"""["']\.\.["'],\s*["']([a-z0-9]+(?:-[a-z0-9]+)*)["']""",
))
BROWSER_CALL = re.compile(rb"""\bhorch(?:\s+|["']?\s*,\s*\[?\s*["'])browser\b""")


@dataclass(frozen=True)
class Target:
    name: str
    kind: str
    path: Path
    digest: str
    paths: tuple | None = None

    @property
    def main_file(self):
        return self.path / "SKILL.md" if self.kind == "skill" else self.path


def resolve_target(argument):
    path = Path(argument)
    is_given = path.is_file() or (path / "SKILL.md").is_file()
    if not is_given and SKILL_ID.fullmatch(argument):
        path = project_skill(argument) or installed_skill(argument)
    path = path.parent if path.name == "SKILL.md" else path
    if path.is_dir():
        return folder_skill(path.resolve())
    require(path.is_file(), f"{argument}: not a skill id, a skill folder or a file")
    return single_file(path.resolve())


def project_skill(skill_id):
    folders = [Path(place, skill_id) for place in PROJECT_SKILLS]
    return next((folder for folder in folders if (folder / "SKILL.md").is_file()), None)


def installed_skill(skill_id):
    return Path(horch("skills", "path", skill_id).strip())


def horch(*arguments):
    shown = f"horch {' '.join(arguments)}"
    run = explaining((OSError, subprocess.TimeoutExpired), shown)(subprocess.run)
    done = run(["horch", *arguments], capture_output=True, encoding="utf-8", timeout=60)
    require(done.returncode == 0, f"{shown}: {done.stderr.strip()}")
    return done.stdout


def folder_skill(folder):
    fields = front_matter_fields(read_text(folder / "SKILL.md"))
    name = fields.get("name", folder.name)
    require(SKILL_ID.fullmatch(name), f"{folder / 'SKILL.md'}: the skill name {name!r} must be kebab-case")
    return Target(name, "skill", folder, content_digest(folder))


def single_file(path):
    text = read_text(path)
    fields = front_matter_fields(text)
    paths = rule_paths(text)
    kind = "agent" if paths is None and {"name", "description"} <= set(fields) else "rule"
    name = fields["name"] if kind == "agent" else path.stem
    require(re.fullmatch(r"[\w-]+", name), f"{path}: the name {name!r} can hold only letters, digits, - and _")
    return Target(name, kind, path, "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest(), paths)


def front_matter_fields(text):
    block = re.match(r"---\r?\n(.*?)\n---", text, re.S)
    pairs = re.findall(r"^([A-Za-z_-]+):[ \t]*(.*)$", block[1], re.M) if block else []
    return {key: value.strip().strip("\"'") for key, value in pairs}


def content_digest(folder):
    names = sorted(content_files(folder), key=str.encode)
    lines = [digest_line(folder, relative) for relative in names]
    return "sha256:" + hashlib.sha256(b"".join(lines)).hexdigest()


def digest_line(folder, relative):
    path = folder / relative
    mark = b"\0x" if path.stat().st_mode & 0o111 else b""
    return relative.encode("utf-8") + b"\0" + hashlib.sha256(path.read_bytes()).hexdigest().encode() + mark + b"\n"


def content_files(folder, prefix=""):
    entries = visible_entries(folder / prefix)
    files = [prefix + entry.name for entry in entries if entry.is_file()]
    folders = [f"{prefix}{entry.name}/" for entry in entries if entry.is_dir()]
    return files + [name for inner in folders if inner != "graph/" for name in content_files(folder, inner)]


def visible_entries(folder):
    entries = [entry for entry in os.scandir(folder) if not is_left_out(entry.name)]
    require_none([f"{folder / entry.name}: not a regular file" for entry in entries if not is_regular(entry)])
    return entries


def is_left_out(name):
    return name.startswith(".") or any(fnmatch(name, pattern) for pattern in PYTHON_CACHE)


def is_regular(entry):
    return not entry.is_symlink() and (entry.is_dir() or entry.is_file())


def install_target(target, work):
    install = install_skills if target.kind == "skill" else install_file
    install(target, work / ".claude" / f"{target.kind}s")


def install_skills(target, installed):
    beside = {folder.name: folder for folder in siblings(target)}
    sources = {**beside, target.name: target.path}
    for name, source in sources.items():
        install_folder(source, installed / name)


def install_folder(source, goal):
    left_out = shutil.ignore_patterns(*PYTHON_CACHE)
    shutil.copytree(source, goal, ignore=left_out)
    copied = (goal, *goal.rglob("*"))
    for path in copied:
        path.chmod(path.stat().st_mode | (0o700 if path.is_dir() else 0o600))


def install_file(target, installed):
    installed.mkdir(parents=True)
    shutil.copyfile(target.path, installed / f"{target.name}.md")


def siblings(target):
    found = [target.path] if target.kind == "skill" else []
    for folder in found:
        found += [other for other in called_siblings(folder) if other not in found]
    return sorted(found[1:])


def called_siblings(folder):
    contents = [(folder / relative).read_bytes() for relative in content_files(folder)]
    names = {name.decode() for content in contents for call in SIBLING_CALLS for name in call.findall(content)}
    return [folder.parent / name for name in sorted(names) if (folder.parent / name / "SKILL.md").is_file()]


def siblings_text(target):
    return ", ".join(f"`{folder.name}` {content_digest(folder)}" for folder in siblings(target)) or "none"


def was_offered(target, session):
    offered = session.skills if target.kind == "skill" else session.agents
    return target.kind == "rule" or target.name in offered


def loads_on_demand(target):
    return target.kind == "rule" and target.paths is not None


def was_loaded(target, session):
    calls = [event for event in session.events if event.event == "tool_complete"]
    if loads_on_demand(target):
        return rule_was_loaded(target.paths, f".claude/rules/{target.name}.md", session, calls)
    return target.kind == "rule" or any(loads(target, call) for call in calls)


def loads(target, event):
    value = json_object(event.input)
    if target.kind == "agent":
        return event.tool in ("Agent", "Task") and value.get("subagent_type") == target.name
    if event.tool == "Bash":
        return shows_opening(target, event.output)
    is_skill_file = str(value.get("file_path", "")).endswith(f".claude/skills/{target.name}/SKILL.md")
    return value.get("skill") == target.name if event.tool == "Skill" else event.tool == "Read" and is_skill_file


def shows_opening(target, output):
    opening = opening_lines(target)
    return bool(opening) and all(line in output for line in opening)


def opening_lines(target):
    body = re.sub(r"\A---\r?\n.*?\n---", "", read_text(target.main_file), flags=re.S)
    lines = [redact(line.strip()) for line in body.splitlines() if line.strip()]
    return lines[:OPENING_LINES]


def material(target, limit):
    names = reading_order(target.path) if target.kind == "skill" else []
    return joined_files({name: read_text(target.path / name) for name in names}, limit) or read_text(target.path)


def joined_files(texts, limit, left_out=()):
    parts = {relative: f'<file path="{relative}">\n{text}\n</file>' for relative, text in texts.items()}
    kept = reduce(partial(add_if_it_fits, limit), parts.items(), {})
    missing = [*(relative for relative in parts if relative not in kept), *left_out]
    note = ["Files left out, because they are too long or hold no text: " + ", ".join(missing)] if missing else []
    return "\n\n".join([*kept.values(), *note])


def add_if_it_fits(limit, kept, item):
    relative, text = item
    size = sum(map(len, kept.values()))
    fits = relative == "SKILL.md" or size + len(text) <= limit
    return {**kept, relative: text} if fits else kept


def files_that_call_the_browser(target):
    return files_that_call(target, BROWSER_CALL)


def files_that_call(target, call):
    files = content_files(target.path) if target.kind == "skill" else [target.path.name]
    folder = target.path if target.kind == "skill" else target.path.parent
    return [relative for relative in sorted(files) if call.search((folder / relative).read_bytes())]


def reading_order(folder):
    references = [name for name in sorted(content_files(folder)) if name.endswith((".md", ".txt")) and name != "SKILL.md"]
    graph = ["graph/logic.yaml"] if (folder / "graph/logic.yaml").is_file() else []
    return ["SKILL.md", *graph, *references]
