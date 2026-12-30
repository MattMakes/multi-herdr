import hashlib
import json
import re
import shlex
import unicodedata
from dataclasses import asdict, dataclass
from operator import attrgetter
from pathlib import Path, PurePosixPath

from comply_lib.sandbox import STAND_INS, check_command, fixture_entries, safe_path
from comply_lib.target import joined_files
from comply_lib.text import ComplyError, catching, explaining, parse_json, read_text, require, require_none, write_new

LEVELS = {1: "supportive", 2: "neutral", 3: "competing"}
KEBAB = re.compile(r"[a-z0-9]+(-[a-z0-9]+)*")
SANDBOX_ROOT = Path("/sandbox")
PROGRAM_ENDINGS = ("", ".sh", ".bash", ".zsh", ".py", ".js")
FLEETS = ("open", "settled")
FILE_MAKERS = (["cp"], ["mv"], ["touch"], ["git", "mv"])


@dataclass(frozen=True)
class Scenario:
    id: str
    level: int
    level_name: str
    description: str
    prompt: str


@dataclass(frozen=True)
class ScenarioSet:
    task: str
    files: dict
    setup_commands: list
    scenarios: list
    fleet: str = "open"


def load_scenarios(path, target_name):
    return parse_scenarios(parse_json(read_text(path), path), target_name, path)


def save_scenarios(path, scenario_set):
    write_new(path, json.dumps(scenario_data(scenario_set), indent=2, ensure_ascii=False) + "\n")


def scenario_data(scenario_set):
    return {key: value for key, value in asdict(scenario_set).items() if (key, value) != ("fleet", "open")}


def start_files(files, fixtures, limit):
    found = {**fixture_texts(fixtures), **files}
    texts = {relative: text for relative, text in found.items() if text is not None}
    shortest_first = sorted(texts, key=lambda relative: (len(texts[relative]), relative))
    return joined_files({relative: texts[relative] for relative in shortest_first}, limit, sorted(found.keys() - texts.keys()))


def fixture_texts(fixtures):
    relatives = fixture_entries(fixtures)[1] if fixtures else []
    return {str(relative): catching(ComplyError)(read_text)(fixtures / relative) for relative in relatives}


def scenarios_digest(scenario_set):
    return "sha256:" + hashlib.sha256(json.dumps(scenario_data(scenario_set), ensure_ascii=False).encode("utf-8", "backslashreplace")).hexdigest()


def parse_scenarios(data, target_name, source):
    build = explaining((ValueError, ComplyError), source)(build_set)
    return build(data, target_name)


def build_set(data, target_name):
    require(isinstance(data, dict), "the document must be a map")
    files, commands = build_start_state(data)
    scenarios = build_scenarios(data.get("scenarios"))
    fleet = data.get("fleet", "open")
    require(fleet in FLEETS, f"fleet must be 1 of {', '.join(FLEETS)}")
    require(not names_target(scenarios[1].prompt, target_name), f"the neutral prompt must not name {target_name}")
    return ScenarioSet(text_field(data, "task", "the document"), files, commands, scenarios, fleet)


def build_start_state(data):
    files = data.get("files") or {}
    commands = data.get("setup_commands") or []
    require(isinstance(files, dict), "files must be a map from a path to its text")
    require(isinstance(commands, list) and all(isinstance(c, str) for c in commands), "setup_commands must be a list of text")
    check_start_files(files)
    for command in commands:
        check_command(command, SANDBOX_ROOT)
    require_none([replacement_text(path) for path in [*files, *made_paths(commands)] if replaces_stand_in(path)])
    return files, commands


def made_paths(commands):
    split = [shlex.split(command) for command in commands]
    return [word for words in split if words[:1] in FILE_MAKERS or words[:2] in FILE_MAKERS for word in words[1:]]


def replaces_stand_in(path):
    name = PurePosixPath(path.casefold())
    return name.stem in STAND_INS and name.suffix in PROGRAM_ENDINGS


def replacement_text(path):
    return f"{path!r} replaces the simulated program {PurePosixPath(path.casefold()).stem}. Leave it out, because the simulation is on PATH"


def check_start_files(files):
    for path, content in files.items():
        check_start_file(path, content)
    taken = claimed_paths(files)
    blocked = [(taken[parts[:length]], path) for parts, path in taken.items() for length in range(1, len(parts)) if parts[:length] in taken]
    require_none([f"the start file {blocker!r} is also the folder of {path!r}" for blocker, path in blocked])


def check_start_file(path, content):
    safe_path(SANDBOX_ROOT, path)
    require(isinstance(content, str), f"files[{path!r}] must be text")


def claimed_paths(files):
    taken = {}
    for path in files:
        claim_path(taken, path)
    return taken


def claim_path(taken, path):
    parts = PurePosixPath(unicodedata.normalize("NFC", path).casefold()).parts
    require(parts not in taken, f"the start files {taken.get(parts)!r} and {path!r} have the same path")
    taken[parts] = path


def build_scenarios(rows):
    require(isinstance(rows, list) and len(rows) == len(LEVELS), "scenarios must be a list of exactly 3 entries")
    scenarios = sorted(map(build_scenario, rows), key=attrgetter("level"))
    require([s.level for s in scenarios] == list(LEVELS), "the levels must be 1, 2 and 3")
    require(len({s.id for s in scenarios}) == len(LEVELS), "each scenario id must be unique")
    return scenarios


def build_scenario(row):
    require(isinstance(row, dict), "each scenario must be a map")
    name = text_field(row, "id", "a scenario")
    require(KEBAB.fullmatch(name), f"the scenario id {name!r} must be kebab-case")
    level = row.get("level")
    is_number = isinstance(level, (int, float)) and not isinstance(level, bool)
    require(is_number and level in LEVELS, f"scenario {name}: level must be 1, 2 or 3")
    require(row.get("level_name") == LEVELS[level], f"scenario {name}: the name of level {level} must be {LEVELS[level]}")
    return Scenario(name, level, LEVELS[level], text_field(row, "description", name), text_field(row, "prompt", name))


def text_field(row, key, place):
    value = row.get(key)
    require(isinstance(value, str) and value.strip(), f"{place}: {key} must be text that is not blank")
    return value.strip()


def names_target(prompt, name):
    word = re.escape(name)
    pattern = rf"(/|horch:){word}\b|\b{word}[`'\"]?\s+(skill|rule|agent)\b|\b(skill|rule|agent)\s+[`'\"]?{word}\b"
    if "-" in name:
        pattern += rf"|\b{word}\b"
    return re.search(pattern, prompt, re.I) is not None
