import functools
import json
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

from host import limited_run

UI_PROP_TESTER = "ui-prop-tester"
PLANNED_KEYS = ("primary", "fallback", "fan_out", "skills", "artifacts", "gate", "step")
PLACEHOLDER = re.compile(r"\{(\w+)\}")
DECLARED_CHOICE = re.compile(r'QUESTION with the line "([^"?]+)\?"')


@dataclass(frozen=True)
class Cli:
    horch: Path
    env: dict

    def output(self, *args: str) -> str:
        done = limited_run([str(self.horch), *args], env=self.env)
        if done.returncode != 0:
            raise SystemExit(f"FAIL horch {' '.join(args[:3])}: {done.stderr.strip()}")
        return done.stdout


def word(value) -> str:
    text = {True: "yes", False: "no"}.get(value) if isinstance(value, bool) else value
    return str(text)


def read_yaml(text: str) -> dict:
    command = ["ruby", "-ryaml", "-rjson", "-e", "print JSON.generate(YAML.safe_load(STDIN.read))"]
    return json.loads(subprocess.run(command, input=text, check=True, capture_output=True, text=True).stdout)


def declared(cli: Cli, workflow: str) -> dict:
    found = read_yaml(cli.output("workflow", "show", workflow, "--yaml"))
    if "fire" not in found:
        raise SystemExit(f"FAIL {workflow} has no fire block")
    return found


def answers_of(found: dict) -> dict:
    return {key: word(value) for key, value in found["fire"].get("answers", {}).items()}


def answer_flags(found: dict) -> list:
    return [flag for key, value in answers_of(found).items() for flag in ("--answer", f"{key}={value}")]


def planned(cli: Cli, workflow: str, found: dict, repo) -> dict:
    fixed = ["workflow", "plan", workflow, "--repo", str(repo), "--check", "true", "--json"]
    return json.loads(cli.output(*fixed, *answer_flags(found)))


def declared_paths(artifact) -> list:
    return [artifact] if isinstance(artifact, str) else list(artifact or [])


def asks_before_approved_changes(rule: str) -> bool:
    sentences = re.split(r"(?<=\.)\s+", " ".join(rule.split()))
    return any("lowers security" in sentence and "send a QUESTION" in sentence for sentence in sentences)


def declared_choice(rule: str) -> list:
    found = DECLARED_CHOICE.search(" ".join(rule.split()))
    return re.split(r", | or ", found[1].lower()) if found else []


def skip_reason(phase: dict) -> str:
    when = phase.get("when")
    return f"skip: the condition '{when}' is false" if when else "skip: not included"


def phase_row(phase: dict, active: dict) -> dict:
    found = active.get(phase["id"])
    return {
        "id": phase["id"],
        "title": phase.get("title", ""),
        "active": bool(found),
        "reason": "active" if found else skip_reason(phase),
        "approval_rule": asks_before_approved_changes(phase.get("rule", "")),
        "choice": declared_choice(phase.get("rule", "")),
        **{key: (found or {}).get(key) for key in PLANNED_KEYS},
    }


def unlisted(listed: list, active: dict) -> list:
    known = {phase["id"] for phase in listed}
    return [{"id": key, "title": found.get("title", "")} for key, found in active.items() if key not in known]


def phase_rows(listed: list, planned_phases: list) -> list:
    active = {phase["id"]: phase for phase in planned_phases}
    every = listed + unlisted(listed, active)
    return [{**phase_row(phase, active), "declared": declared_paths(phase.get("artifact"))} for phase in every]


def demo_of(fire: dict, phases: list) -> str:
    has_demo = any((phase["gate"] or {}).get("default") for phase in phases)
    return word(fire.get("demo", "none")) if has_demo else "-"


def fire_fields(found: dict, phases: list) -> dict:
    fire = found["fire"]
    return {
        "fixture": fire["fixture"],
        "request": " ".join(fire["request"].split()),
        "answers": answers_of(found),
        "asks": {question["id"]: " ".join(question["ask"].split()) for question in found.get("questions", [])},
        "demo": demo_of(fire, phases),
    }


def answer_for(answers: dict, placeholder: re.Match) -> str:
    return answers.get(placeholder[1], placeholder[0])


def filled(paths: list, answers: dict) -> list:
    fill = functools.partial(answer_for, answers)
    return [PLACEHOLDER.sub(fill, path) for path in paths]


def spec_of(workflow: str, found: dict, plan: dict) -> dict:
    listed = phase_rows(found["phases"], plan["phases"])
    phases = [{**row, "declared": filled(row["declared"], plan["answers"])} for row in listed]
    return {
        "id": workflow,
        **fire_fields(found, phases),
        "toolchain": plan.get("toolchain") or [],
        "phases": phases,
        "final_review": found.get("final_review", ""),
        "deliverables": filled(found.get("deliverables", []), plan["answers"]),
    }


def naming_the_workflow(spec: dict) -> dict:
    return {**spec, "request": f"{spec['request']} Use the workflow {spec['id']} for this."}


def load(cli: Cli, workflow: str, repo) -> dict:
    found = declared(cli, workflow)
    return spec_of(workflow, found, planned(cli, workflow, found, repo))


def fixture_of(cli: Cli, workflow: str) -> str:
    return declared(cli, workflow)["fire"]["fixture"]


def uses_skill(spec: dict, skill: str) -> bool:
    return any(phase["active"] and skill in (phase.get("skills") or []) for phase in spec["phases"])
