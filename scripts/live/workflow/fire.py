import argparse
import contextlib
import json
import os
import re
import signal
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

import runfolder
from evidence import Facts, append, cells, collect_logs, newest_section, save_cost, section
from evidence import tables_of, verify_section, without_home
from host import EXIT_NO_ANSWER, Host, limited_run
from ledger import HELD_BY_QUOTA, Ledger
from player import IDLE_LIMIT_SECS, NOT_STARTED, SETTLED, START_LIMIT_SECS, WAIT_LIMIT_SECS
from player import Pace, Player, Script, operator_log
from quota import answer, claude_hold
from workflow_spec import UI_PROP_TESTER, Cli, fixture_of, load, naming_the_workflow, uses_skill

ROOT = Path(__file__).resolve().parents[3]
NEEDED = ("cargo", "claude", "git", "herdr", "ruby")
STOP_SIGNALS = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)
NO_PUSH_WORKFLOWS = ("wf-security-audit",)
STOPPED_BY_HAND = "stopped by hand"
SCREEN_QUESTIONS = {
    "folder trust": r"(?i)trust (this folder|the files)|one you trust",
    "development channels": r"(?i)development channels",
    "sign in": r"(?i)\b(sign|log) ?in\b",
}
DEFAULT_LIMIT_MINUTES = 600
EXIT_SKIP = 3
EXIT_BUSY = 4
EXIT_HELD = 5
EXIT_NOT_STARTED = 6
VERDICTS = {
    "pass": ("PASS", 0),
    "fail": ("FAIL", 1),
    HELD_BY_QUOTA: ("HELD", EXIT_HELD),
    NOT_STARTED: ("NOT STARTED", EXIT_NOT_STARTED),
}
USAGE = (
    "usage: scripts/live/workflow.sh <workflow id> [--trial] [--limit <minutes>]"
    " | --verify <id> | --score <run folder> | --self-test"
)
STOPS = {
    runfolder.Skip: ("SKIP", EXIT_SKIP),
    runfolder.Busy: ("BUSY", EXIT_BUSY),
    runfolder.Refused: ("REFUSED", 1),
    runfolder.Held: ("HELD", EXIT_HELD),
}


@dataclass(frozen=True)
class Job:
    places: runfolder.Places
    args: argparse.Namespace


@dataclass(frozen=True)
class Stage:
    run: runfolder.RunFolder
    env: dict
    spec: dict


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="scripts/live/workflow.sh", description="Fire 1 workflow for real.")
    parser.add_argument("workflow", nargs="?")
    parser.add_argument("--trial", action="store_true", help="write and read docs/live-checks/workflows/trial.md")
    parser.add_argument("--limit", type=float, default=DEFAULT_LIMIT_MINUTES, help="minutes")
    parser.add_argument("--verify", action="store_true", help="prove that the newest evidence is true")
    parser.add_argument("--score", metavar="RUN_FOLDER", help="score an ended run again, with no new run")
    parser.add_argument("--self-test", action="store_true", help="run the cases with a stub, with no model")
    return parser.parse_args()


def evidence_file(job: Job) -> Path:
    return job.places.evidence / ("trial.md" if job.args.trial else f"{job.args.workflow}.md")


def stub_spec() -> dict:
    given = os.environ.get("LIVE_WORKFLOW_SPEC")
    return json.loads(Path(given).read_text()) if given else {}


def cli_of(run: runfolder.RunFolder, env: dict) -> Cli:
    return Cli(run.horch, env)


def fixture_name(job: Job, run: runfolder.RunFolder) -> str:
    if job.places.stubbed:
        return stub_spec()["fixture"]
    cli = cli_of(run, runfolder.pane_environment(job.places, run))
    return fixture_of(cli, job.args.workflow)


def seeded_folder(job: Job, port: int) -> runfolder.RunFolder:
    run = runfolder.new_run_folder(job.places, job.args.workflow)
    runfolder.copy_horch(job.places, run)
    runfolder.copy_roster(job.places, run)
    runfolder.seed_project(job.places, run, job.args.workflow, fixture_name(job, run), port)
    runfolder.write_claude_settings(job.places, run)
    return run


def spec_for(job: Job, run: runfolder.RunFolder, env: dict) -> dict:
    found = stub_spec() if job.places.stubbed else load(cli_of(run, env), job.args.workflow, run.project)
    return naming_the_workflow(found)


def require_programs(names: list, path: str = "") -> None:
    absent = runfolder.absent_program(names, path)
    skipped = runfolder.Skip(absent)
    if absent:
        raise skipped


def tester_variables(job: Job, run: runfolder.RunFolder, spec: dict) -> dict:
    needed = uses_skill(spec, UI_PROP_TESTER)
    tester = str(runfolder.build_ui_prop_tester(job.places, run)) if needed else ""
    return {"UI_PROP_TESTER_BIN": tester} if needed else {}


def prepare(job: Job, port: int) -> Stage:
    require_programs([] if job.places.stubbed else list(NEEDED))
    run = seeded_folder(job, port)
    env = {**runfolder.pane_environment(job.places, run), "PORT": str(port)}
    spec = spec_for(job, run, env)
    env.update(tester_variables(job, run, spec))
    require_programs(spec["toolchain"], env["PATH"])
    return Stage(run, env, spec)


def require_claude_pool(stage: Stage) -> None:
    limit = json.loads(stage.run.policy.read_text())["auto_spawn_max_pace"]
    held = claude_hold(cli_of(stage.run, stage.env), stage.spec, limit)
    refusal = runfolder.Held(f"{stage.spec['id']}: held by quota, no fire started. {held}")
    if held:
        raise refusal


def pace_of(places: runfolder.Places) -> Pace:
    if not places.stubbed:
        return Pace()
    given = os.environ.get
    timing = {"poll": float(given("LIVE_WORKFLOW_POLL", "5")), "quiet": float(given("LIVE_WORKFLOW_QUIET", "30"))}
    limits = {
        "prompt": float(given("LIVE_WORKFLOW_PROMPT_LIMIT", "300")),
        "waiting": float(given("LIVE_WORKFLOW_WAIT_LIMIT", WAIT_LIMIT_SECS)),
        "start": float(given("LIVE_WORKFLOW_START_LIMIT", START_LIMIT_SECS)),
        "idle": float(given("LIVE_WORKFLOW_IDLE_LIMIT", IDLE_LIMIT_SECS)),
    }
    return Pace(**timing, **limits)


def version_of(command: list, env: dict) -> str:
    done = limited_run(command, env=env)
    return done.stderr.strip() if done.returncode == EXIT_NO_ANSWER else done.stdout.strip()


def commit_of(root: Path) -> str:
    dirty = "-dirty" if runfolder.git(root, "status", "--porcelain", "--untracked-files=no") else ""
    return runfolder.git(root, "rev-parse", "HEAD") + dirty


def versions_of(stage: Stage) -> dict:
    claude = stage.env.get("HORCH_CLAUDE_BIN") or "claude"
    return {
        "horch_version": version_of([str(stage.run.horch), "--version"], stage.env),
        "harness": f"claude {version_of([claude, '--version'], stage.env)}",
    }


def codex_is_available(stage: Stage) -> bool:
    pools = answer(cli_of(stage.run, stage.env), "quota", "--refresh")["pools"]
    return "codex" in pools and not pools["codex"].get("error")


def codex_for_the_fire(stage: Stage) -> bool:
    available = codex_is_available(stage)
    if not available:
        runfolder.turn_pool_off(stage.run, "codex", "no Codex login at the start of the fire")
    return available


def places_of(run: runfolder.RunFolder) -> dict:
    return {"base": str(run.base), "state": str(run.state), "session": run.session}


def facts_of_run(job: Job, stage: Stage) -> dict:
    return {
        "codex": codex_for_the_fire(stage),
        "commit": commit_of(job.places.root),
        **versions_of(stage),
        **places_of(stage.run),
        "spec": stage.spec,
        "trial": job.args.trial,
        "prompt_limit": pace_of(job.places).prompt,
        "limit": job.args.limit,
        "started": runfolder.now(),
    }


def make_run_without_push(host: Host, workflow: str) -> None:
    env = {**host.env, "HORCH_WORKSPACE_ID": host.workspace, "HERDR_PANE_ID": host.pane}
    command = [str(host.run.horch), "ledger", "run", "new", workflow, "--no-push"]
    done = limited_run(command, env=env, cwd=host.run.project)
    if done.returncode != 0:
        raise runfolder.Refused(f"horch ledger run new --no-push exits {done.returncode}: {done.stderr.strip()}")


def start_orchestrator(host: Host, tester: str, workflow: str) -> str:
    host.start_server()
    host.probe(tester)
    host.start_fleet()
    if workflow in NO_PUSH_WORKFLOWS:
        make_run_without_push(host, workflow)
    return host.orchestrator_record().get("model")


def script_for(job: Job, stage: Stage, tester: str) -> Script:
    operator = job.places.oracle(stage.spec["fixture"]) / "operator" / stage.spec["id"]
    return Script(stage.spec, operator, tester, pace_of(job.places))


def go_on(*_) -> None:
    pass


def handle_stops(handler) -> dict:
    return {sent: signal.signal(sent, handler) for sent in STOP_SIGNALS}


def stop_fire(host: Host, stage: Stage, fire: dict) -> None:
    before = handle_stops(go_on)
    fire["stopped_pids"] = host.stop(Ledger(stage.run.ledger))
    for sent, handler in before.items():
        signal.signal(sent, handler)


def observe(job: Job, stage: Stage, fire: dict, host: Host) -> None:
    fire["model"] = start_orchestrator(host, fire["tester"], stage.spec["id"])
    player = Player(host, stage.run, script_for(job, stage, fire["tester"]))
    fire["outcome"] = player.play(job.args.limit * 60)


def play(job: Job, stage: Stage, fire: dict) -> None:
    fire["tester"] = stage.env.get("UI_PROP_TESTER_BIN", "")
    host = Host(stage.run, stage.env)
    cleanup = contextlib.ExitStack()
    cleanup.callback(stop_fire, host, stage, fire)
    with cleanup:
        observe(job, stage, fire, host)


def verdict_of(text: str) -> str:
    return text.rstrip().rpartition("Verdict: ")[2]


def how_it_ran(job: Job, fire: dict) -> str:
    ended = "" if fire["outcome"] == SETTLED else f"{fire['outcome']}; "
    limit = f"; limit {fire['limit']:g} minutes" if "limit" in fire else ""
    return f"{ended}{evidence_file(job)}{limit}"


def announce(job: Job, base: Path, fire: dict, text: str) -> int:
    word, code = VERDICTS[verdict_of(text)]
    print(f"{word} {job.args.workflow}: {how_it_ran(job, fire)}; raw logs in {base}")
    return code


def question_on(screen: str) -> str:
    return next((name for name, pattern in SCREEN_QUESTIONS.items() if re.search(pattern, screen)), "none known")


def not_started_section(stage: Stage) -> str:
    screens = [entry["screen"] for entry in operator_log(stage.run) if entry["kind"] == NOT_STARTED]
    raw = f"Raw log with the screen: {stage.run.base / 'operator.jsonl'}"
    matched = f"Matched question: {question_on(screens[-1])}"
    return "\n\n".join([f"## {runfolder.now()}", raw, matched, f"Verdict: {NOT_STARTED}"]) + "\n"


def section_of(job: Job, stage: Stage, fire: dict) -> str:
    verify = job.places.oracle(stage.spec["fixture"]) / "verify.sh"
    not_started = fire["outcome"] == NOT_STARTED
    return not_started_section(stage) if not_started else section(Facts(fire), verify)


def with_codex_note(text: str, fire: dict) -> str:
    body, mark, verdict = text.rpartition("Verdict: ")
    note = "" if fire["codex"] else "Codex: not available\n\n"
    return f"{body}{note}{mark}{verdict}"


def record(job: Job, stage: Stage, fire: dict) -> int:
    collect_logs(stage.run.base, stage.run.state)
    save_cost(stage.run, stage.env, fire["started"])
    (stage.run.base / "fire.json").write_text(json.dumps(fire, indent=1) + "\n")
    text = with_codex_note(section_of(job, stage, fire), fire)
    append(evidence_file(job), job.args.workflow, text)
    return announce(job, stage.run.base, fire, text)


def stopped_section(stage: Stage) -> str:
    raw = f"Run folder with the raw logs: {stage.run.base}"
    return "\n\n".join([f"## {runfolder.now()}", f"Reason: {STOPPED_BY_HAND}", raw, "Verdict: fail"]) + "\n"


def record_stopped(job: Job, stage: Stage, fire: dict) -> int:
    collect_logs(stage.run.base, stage.run.state)
    save_cost(stage.run, stage.env, fire["started"])
    (stage.run.base / "fire.json").write_text(json.dumps(fire, indent=1) + "\n")
    text = stopped_section(stage)
    append(evidence_file(job), job.args.workflow, text)
    return announce(job, stage.run.base, fire, text)


def fired(job: Job, stage: Stage) -> int:
    fire = facts_of_run(job, stage)
    fire["outcome"] = STOPPED_BY_HAND
    with contextlib.suppress(KeyboardInterrupt):
        play(job, stage, fire)
    recorder = record_stopped if fire["outcome"] == STOPPED_BY_HAND else record
    return recorder(job, stage, fire)


def fire_in_slot(job: Job, stage: Stage) -> int:
    runfolder.wait_for_load(job.places, job.args.workflow, pace_of(job.places).poll)
    require_claude_pool(stage)
    return fired(job, stage)


def fire_with_engine(job: Job, stage: Stage) -> int:
    lock = runfolder.engine(job.places, job.args.workflow, evidence_file(job).name, stage.spec["toolchain"])
    with lock:
        code = fire_in_slot(job, stage)
    return code


def fire_workflow(job: Job) -> int:
    held = runfolder.slot(job.places, job.args.workflow, evidence_file(job).name)
    with held as port:
        code = fire_with_engine(job, prepare(job, port))
    return code


def held_answer(job: Job) -> int:
    print(f"HELD {job.args.workflow}: the newest fire of {evidence_file(job)} was held by quota; run it again")
    return EXIT_HELD


def checked_answer(job: Job) -> int:
    target = evidence_file(job)
    oracle = job.places.oracle
    found = verify_section(target, lambda fixture: oracle(fixture) / "verify.sh", job.args.trial)
    lines = [f"FAIL {job.args.workflow}: {fault}" for fault in found]
    print("\n".join(lines or [f"PASS {job.args.workflow}: the newest section of {target} is true"]))
    return 1 if found else 0


def not_started_answer(job: Job) -> int:
    print(f"NOT STARTED {job.args.workflow}: the newest fire of {evidence_file(job)} did not start; run it again")
    return EXIT_NOT_STARTED


def verify_workflow(job: Job) -> int:
    verdict = verdict_of(newest_section(evidence_file(job)))
    answers = {HELD_BY_QUOTA: held_answer, NOT_STARTED: not_started_answer}
    return answers.get(verdict, checked_answer)(job)


def ended_run(folder: Path) -> dict:
    saved = folder / "fire.json"
    if not saved.is_file():
        raise runfolder.Refused(f"{folder} has no fire.json: the run still works, or it is not a run folder")
    return json.loads(saved.read_text())


def scored_section(places: runfolder.Places, fire: dict) -> str:
    verify = places.oracle(fire["spec"]["fixture"]) / "verify.sh"
    note = f"scored again on {runfolder.now()} with {commit_of(places.root)}, no new run"
    return with_codex_note(section(Facts(fire), verify, note), fire)


def earlier_section(record: Path, base: str) -> str:
    text = record.read_text() if record.is_file() else ""
    sections = re.split(r"(?m)^(?=## )", text)[1:]
    return next((found for found in reversed(sections) if f"| {without_home(base)} |" in without_home(found)), "")


def results_of(section: str) -> dict:
    rows = map(cells, tables_of(section).get("Pass rules", "").splitlines())
    return {row[0]: row[1] for row in rows if row and row[0][:1].isdigit()}


def change_note(earlier: str, text: str) -> str:
    if not earlier:
        return "This record has no earlier section of this run."
    old, new = results_of(earlier), results_of(text)
    changed = [f"rule {name}, {old.get(name, '-')} to {new[name]}" for name in new if old.get(name) != new[name]]
    return f"Old verdict: {verdict_of(earlier)}. Changed: {'; '.join(changed) or 'no rule'}."


def score_again(job: Job) -> int:
    folder = Path(job.args.score).resolve()
    fire = ended_run(folder)
    workflow = fire["spec"]["id"]
    scored = Job(job.places, argparse.Namespace(workflow=workflow, trial=fire["trial"]))
    text = scored_section(job.places, fire)
    compared = change_note(earlier_section(evidence_file(scored), fire["base"]), text)
    text = text.replace("no new run\n", f"no new run\n\n{compared}\n", 1)
    append(evidence_file(scored), workflow, text)
    return announce(scored, folder, fire, text)


def self_test() -> int:
    suite = Path(__file__).with_name("selftest.py")
    return subprocess.run([sys.executable, str(suite)]).returncode


def interrupt(*_) -> None:
    raise KeyboardInterrupt


def stopped(why: Exception) -> int:
    word, code = STOPS[type(why)]
    print(f"{word} {why}")
    return code


def run_job(args: argparse.Namespace) -> int:
    handle_stops(interrupt)
    job = Job(runfolder.Places.of(ROOT), args)
    action = score_again if args.score else verify_workflow if args.verify else fire_workflow
    code = 1
    try:
        code = action(job)
    except tuple(STOPS) as why:
        code = stopped(why)
    return code


def usage() -> int:
    print(USAGE)
    return 2


def main() -> int:
    args = arguments()
    if args.self_test:
        return self_test()
    return run_job(args) if args.workflow or args.score else usage()


if __name__ == "__main__":
    sys.exit(main())
