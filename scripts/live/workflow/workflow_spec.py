import json
import subprocess

UI_PROP_TESTER = "ui-prop-tester"


def word(value) -> str:
    if isinstance(value, bool):
        return "yes" if value else "no"
    return str(value)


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
    args = ["workflow", "plan", workflow, "--repo", str(repo), "--check", "true", "--json"]
    return json.loads(horch_output(horch, env, *args, *flags))


def phase_row(phase: dict, active: dict) -> dict:
    found = active.get(phase["id"])
    when = phase.get("when")
    skipped = f"skip: the condition '{when}' is false" if when else "skip: not included"
    return {
        "id": phase["id"],
        "title": phase.get("title", ""),
        "active": bool(found),
        "reason": "active" if found else skipped,
        **{key: (found or {}).get(key) for key in ("primary", "fallback", "skills", "artifacts", "gate", "step")},
    }


def step_rows(active: dict, listed: set) -> list:
    return [
        phase_row({"id": key, "title": found.get("title", "")}, active)
        for key, found in active.items()
        if key not in listed
    ]


def demo_of(fire: dict, phases: list) -> str:
    has_demo = any((phase["gate"] or {}).get("default") for phase in phases)
    if not has_demo:
        return "-"
    return word(fire.get("demo", "none"))


def load(horch, env: dict, workflow: str, repo) -> dict:
    found = declared(horch, env, workflow)
    fire = found["fire"]
    answers = {key: word(value) for key, value in fire.get("answers", {}).items()}
    plan = planned(horch, env, workflow, answers, repo)
    active = {phase["id"]: phase for phase in plan["phases"]}
    listed = {phase["id"] for phase in found["phases"]}
    phases = [phase_row(phase, active) for phase in found["phases"]] + step_rows(active, listed)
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


def fixture_of(horch, env: dict, workflow: str) -> str:
    return declared(horch, env, workflow)["fire"]["fixture"]


def uses_skill(spec: dict, skill: str) -> bool:
    return any(phase["active"] and skill in (phase.get("skills") or []) for phase in spec["phases"])
