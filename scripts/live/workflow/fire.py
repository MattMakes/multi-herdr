import argparse
import json
import os
import signal
import subprocess
import sys
from pathlib import Path

import runfolder
from evidence import Facts, append, collect_logs, save_cost, section, verify_section
from host import Host
from ledger import Ledger
from player import Pace, Player
from workflow_spec import UI_PROP_TESTER, fixture_of, load, uses_skill

ROOT = Path(__file__).resolve().parents[3]
NEEDED = ("claude", "git", "herdr", "ruby")
NO_PUSH_WORKFLOWS = ("wf-security-audit",)
DEFAULT_LIMIT_MINUTES = 240
EXIT_SKIP = 3
EXIT_BUSY = 4


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="scripts/live/workflow.sh", description="Fire 1 workflow for real.")
    parser.add_argument("workflow", nargs="?")
    parser.add_argument("--trial", action="store_true", help="write and read docs/live-checks/workflows/trial.md")
    parser.add_argument("--limit", type=float, default=DEFAULT_LIMIT_MINUTES, help="minutes")
    parser.add_argument("--verify", action="store_true", help="prove that the newest evidence is true")
    parser.add_argument("--self-test", action="store_true", help="run the cases with a stub, with no model")
    return parser.parse_args()


def evidence_file(places: runfolder.Places, args) -> Path:
    return places.evidence / ("trial.md" if args.trial else f"{args.workflow}.md")


def stub_spec() -> dict:
    given = os.environ.get("LIVE_WORKFLOW_SPEC")
    return json.loads(Path(given).read_text()) if given else {}


def fixture_name(places: runfolder.Places, run: runfolder.RunFolder, workflow: str) -> str:
    if places.stubbed:
        return stub_spec()["fixture"]
    return fixture_of(run.horch, runfolder.pane_environment(places, run), workflow)


def prepare(places: runfolder.Places, workflow: str) -> tuple:
    if not places.stubbed:
        runfolder.require_programs(list(NEEDED))
    run = runfolder.new_run_folder(places, workflow)
    runfolder.copy_horch(places, run)
    runfolder.copy_roster(places, run)
    fixture = fixture_name(places, run, workflow)
    runfolder.seed_project(places, run, workflow, fixture)
    runfolder.write_claude_settings(places, run)
    env = runfolder.pane_environment(places, run)
    spec = stub_spec() if places.stubbed else load(run.horch, env, workflow, run.project)
    runfolder.require_programs(spec["toolchain"])
    return run, env, spec


def pace_of(places: runfolder.Places) -> Pace:
    if not places.stubbed:
        return Pace()
    given = os.environ.get
    return Pace(poll=float(given("LIVE_WORKFLOW_POLL", "5")), quiet=float(given("LIVE_WORKFLOW_QUIET", "30")))


def version_of(command: list, env: dict) -> str:
    done = subprocess.run(command, env=env, capture_output=True, text=True)
    return done.stdout.strip()


def facts_of_run(places: runfolder.Places, run: runfolder.RunFolder, env: dict, spec: dict, args) -> dict:
    claude = env.get("HORCH_CLAUDE_BIN") or "claude"
    dirty = "-dirty" if runfolder.git(places.root, "status", "--porcelain", "--untracked-files=no") else ""
    return {
        "commit": runfolder.git(places.root, "rev-parse", "HEAD") + dirty,
        "horch_version": version_of([str(run.horch), "--version"], env),
        "harness": f"claude {version_of([claude, '--version'], env)}",
        "base": str(run.base),
        "state": str(run.state),
        "session": run.session,
        "spec": spec,
        "trial": args.trial,
        "started": runfolder.now(),
    }


def make_run_without_push(host: Host, workflow: str) -> None:
    env = {**host.env, "HORCH_WORKSPACE_ID": host.workspace, "HERDR_PANE_ID": host.pane}
    command = [str(host.run.horch), "ledger", "run", "new", workflow, "--no-push"]
    done = subprocess.run(command, env=env, cwd=host.run.project, capture_output=True, text=True)
    if done.returncode != 0:
        raise runfolder.Refused(f"horch ledger run new --no-push exits {done.returncode}: {done.stderr.strip()}")


def play(places: runfolder.Places, run: runfolder.RunFolder, env: dict, fire: dict, args) -> None:
    spec = fire["spec"]
    tester = runfolder.build_ui_prop_tester(places) if uses_skill(spec, UI_PROP_TESTER) else None
    if tester:
        env["UI_PROP_TESTER_BIN"] = str(tester)
    fire["tester"] = str(tester) if tester else ""
    host = Host(run, env)
    try:
        host.start_server()
        host.probe(tester)
        host.start_fleet()
        fire["model"] = host.orchestrator_record().get("model")
        if spec["id"] in NO_PUSH_WORKFLOWS:
            make_run_without_push(host, spec["id"])
        operator = places.oracle(spec["fixture"]) / "operator" / spec["id"]
        player = Player(host, run, spec, operator, fire["tester"], pace_of(places))
        fire["outcome"] = player.play(args.limit * 60)
    finally:
        fire["stopped_pids"] = host.stop(Ledger(run.ledger))


def record(places: runfolder.Places, run: runfolder.RunFolder, env: dict, fire: dict, args) -> bool:
    collect_logs(run.base, run.state)
    save_cost(run, env, fire["started"])
    (run.base / "fire.json").write_text(json.dumps(fire, indent=1) + "\n")
    verify = places.oracle(fire["spec"]["fixture"]) / "verify.sh"
    text = section(Facts(fire), verify)
    target = evidence_file(places, args)
    append(target, args.workflow, text)
    passed = text.rstrip().endswith("Verdict: pass")
    print(f"{'PASS' if passed else 'FAIL'} {args.workflow}: {target}; raw logs in {run.base}")
    return passed


def fire_workflow(places: runfolder.Places, args) -> int:
    run, env, spec = prepare(places, args.workflow)
    with runfolder.slot(places, args.workflow, spec["toolchain"]):
        fire = facts_of_run(places, run, env, spec, args)
        play(places, run, env, fire, args)
        return 0 if record(places, run, env, fire, args) else 1


def verify_workflow(places: runfolder.Places, args) -> int:
    target = evidence_file(places, args)
    found = verify_section(target, lambda fixture: places.oracle(fixture) / "verify.sh", args.trial)
    for fault in found:
        print(f"FAIL {args.workflow}: {fault}")
    if not found:
        print(f"PASS {args.workflow}: the newest section of {target} is true")
    return 1 if found else 0


def self_test() -> int:
    suite = Path(__file__).with_name("selftest.py")
    return subprocess.run([sys.executable, str(suite)]).returncode


def interrupt(*_) -> None:
    raise KeyboardInterrupt


def main() -> int:
    args = arguments()
    if args.self_test:
        return self_test()
    if not args.workflow:
        print("usage: scripts/live/workflow.sh <workflow id> [--trial] [--limit <minutes>] | --verify <id> | --self-test")
        return 2
    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)
    places = runfolder.Places.of(ROOT)
    try:
        return verify_workflow(places, args) if args.verify else fire_workflow(places, args)
    except runfolder.Skip as absent:
        print(f"SKIP {absent}")
        return EXIT_SKIP
    except runfolder.Busy as busy:
        print(f"BUSY {busy}")
        return EXIT_BUSY
    except runfolder.Refused as why:
        print(f"REFUSED {why}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
