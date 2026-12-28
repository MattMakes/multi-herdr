import json
import subprocess

UI_PROP_TESTER = "ui-prop-tester"
PLANNED_KEYS = ("primary", "fallback", "skills", "artifacts", "gate", "step")


def word(value) -> str:
    text = {True: "yes", False: "no"}.get(value) if isinstance(value, bool) else value
    return str(text)


def read_yaml(text: str) -> dict:
    command = ["ruby", "-ryaml", "-rjson", "-e", "print JSON.generate(YAML.safe_load(STDIN.read))"]
    return json.loads(subprocess.run(command, input=text, check=True, capture_output=True, text=True).stdout)


def horch_output(horch, env: dict, *args: str) -> str:
    done = subprocess.run([str(horch), *args], env=env, capture_output=True, text=True)
    if done.returncode != 0:
        raise SystemExit(f"FAIL horch {' '.join(args[:3])}: {done.stderr.strip()}")
    return done.stdout


def declared(horch, env: dict, workflow: str) -> dict:
    found = read_yaml(horch_output(horch, env, "workflow", "show", workflow, "--yaml"))
    if "fire" not in found:
        raise SystemExit(f"FAIL {workflow} has no fire block")
    return found


def planned(horch, env: dict, workflow: str, answers: dict, repo) -> dict:
    flags = [flag for key, value in answers.items() for flag in ("--answer", f"{key}={value}")]
    fixed = ["workflow", "plan", workflow, "--repo", str(repo), "--check", "true", "--json"]
    return json.loads(horch_output(horch, env, *fixed, *flags))


def phase_row(phase: dict, active: dict) -> dict:
    found = active.get(phase["id"])
    when = phase.get("when")
    skipped = f"skip: the condition '{when}' is false" if when else "skip: not included"
    return {
        "id": phase["id"],
        "title": phase.get("title", ""),
        "active": bool(found),
        "reason": "active" if found else skipped,
        **{key: (found or {}).get(key) for key in PLANNED_KEYS},
    }


def phase_rows(listed: list, planned_phases: list) -> list:
    active = {phase["id"]: phase for phase in planned_phases}
    known = {phase["id"] for phase in listed}
    added = [{"id": key, "title": found.get("title", "")} for key, found in active.items() if key not in known]
    return [phase_row(phase, active) for phase in listed + added]


def demo_of(fire: dict, phases: list) -> str:
    has_demo = any((phase["gate"] or {}).get("default") for phase in phases)
    return word(fire.get("demo", "none")) if has_demo else "-"


def spec_of(workflow: str, found: dict, answers: dict, plan: dict) -> dict:
    fire = found["fire"]
    phases = phase_rows(found["phases"], plan["phases"])
    return {
        "id": workflow,
        "fixture": fire["fixture"],
        "request": " ".join(fire["request"].split()),
        "answers": answers,
        "demo": demo_of(fire, phases),
        "toolchain": plan.get("toolchain") or [],
        "phases": phases,
        "final_review": found.get("final_review", ""),
        "deliverables": found.get("deliverables", []),
    }


def load(horch, env: dict, workflow: str, repo) -> dict:
    found = declared(horch, env, workflow)
    answers = {key: word(value) for key, value in found["fire"].get("answers", {}).items()}
    return spec_of(workflow, found, answers, planned(horch, env, workflow, answers, repo))


def fixture_of(horch, env: dict, workflow: str) -> str:
    return declared(horch, env, workflow)["fire"]["fixture"]


def uses_skill(spec: dict, skill: str) -> bool:
    return any(phase["active"] and skill in (phase.get("skills") or []) for phase in spec["phases"])
