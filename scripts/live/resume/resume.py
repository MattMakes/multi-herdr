import argparse
import contextlib
import fcntl
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from collections import Counter
from dataclasses import dataclass, replace
from datetime import datetime, timezone
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "workflow"))

import evidence
import fire
import runfolder
from host import Host, environments, listed_processes
from player import Player, Script, operator_log
from recall import recall
from workflow_spec import UI_PROP_TESTER

REPLACED = "script-replaced"
OPERATOR_SCRIPT = re.compile(r"\b(fire|resume)\.py\b")
STAMP = "%Y-%m-%dT%H:%M:%SZ"
STILL_WORKS = "ERROR: this script stops, and the fleet of the run still works. Start resume.py again.\n"


@dataclass(frozen=True)
class SeededRun(runfolder.RunFolder):
    seed: Path

    @property
    def project(self) -> Path:
        return self.seed


@dataclass(frozen=True)
class Clock:
    started: datetime
    old_limit: float
    limit: float
    idle: float | None = None

    def minutes(self) -> float:
        return (datetime.now(timezone.utc) - self.started).total_seconds() / 60

    def seconds_left(self) -> float:
        return (self.limit - self.minutes()) * 60

    def started_text(self) -> str:
        return self.started.strftime(STAMP)


def main() -> int:
    args = arguments()
    os.environ.pop("ANTHROPIC_API_KEY", None)
    fire.handle_stops(fire.interrupt)
    code = 1
    try:
        code = resume(run_of(args.run_folder.resolve()), args.limit, args.idle)
    except tuple(fire.STOPS) as why:
        code = fire.stopped(why)
    return code


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Take over a live workflow fire whose script is gone.")
    parser.add_argument("run_folder", type=Path)
    parser.add_argument("--limit", type=float, required=True, help="minutes from the first start of the fire")
    parser.add_argument("--idle", type=float, help="minutes with no progress that end the fire, instead of 20")
    return parser.parse_args()


def run_of(folder: Path) -> runfolder.RunFolder:
    tag = folder.name.rpartition("-")[2]
    return runfolder.RunFolder(folder, Path.home() / ".local/state/hwf" / tag, f"hwf{tag}")


def resume(run: runfolder.RunFolder, limit: float, idle: float | None) -> int:
    require_open_run(run)
    clock = Clock(started_at(run), limit_before(run), limit, idle)
    require_longer_limit(clock)
    port = port_of(run)
    job = job_of(run, port)
    evidence.WORKFLOWS = job.places.root / "workflows"
    held = slot_of(job, port)
    with held:
        return follow(job, stage_of(job, run, port, clock.started), clock)


def require_open_run(run: runfolder.RunFolder) -> None:
    asked = any(entry["kind"] == "request" for entry in operator_log(run))
    ended = (run.base / "fire.json").is_file()
    fault = "has a fire.json: the run has ended" if ended else "has no request in operator.jsonl"
    if ended or not asked:
        raise runfolder.Refused(f"{run.base} {fault}")


def started_at(run: runfolder.RunFolder) -> datetime:
    made = (run.logs / "herdr-server.log").stat()
    return datetime.fromtimestamp(int(made.st_birthtime), timezone.utc)


def replacements(run: runfolder.RunFolder) -> list:
    return [entry for entry in operator_log(run) if entry["kind"] == REPLACED]


def limit_before(run: runfolder.RunFolder) -> float:
    limits = [entry["limit"] for entry in replacements(run)]
    return limits[-1] if limits else fire.DEFAULT_LIMIT_MINUTES


def require_longer_limit(clock: Clock) -> None:
    passed = clock.minutes()
    bounds = f"the old limit {clock.old_limit:g} and the {passed:.0f} minutes that passed"
    refusal = runfolder.Refused(f"--limit {clock.limit:g} is not above {bounds}")
    if clock.limit <= max(clock.old_limit, passed):
        raise refusal


def port_of(run: runfolder.RunFolder) -> int:
    marked = [env for env in environments().values() if f" HORCH_STATE_DIR={run.state} " in env]
    named = [int(port) for env in marked for port in re.findall(r" PORT=(\d+) ", env)]
    ports = Counter(port for port in named if 0 <= port - runfolder.FIRST_PORT < len(runfolder.SLOTS))
    if not ports:
        raise runfolder.Refused(f"no process of {run.base} is left: the run has ended")
    return ports.most_common(1)[0][0]


def job_of(run: runfolder.RunFolder, port: int) -> fire.Job:
    places = runfolder.Places.of(root_of(run))
    workflow = run.base.parent.name.removeprefix("live-workflow-")
    held = runfolder.read_json(slot_file(places, port))
    trial = held.get("id") == workflow and held.get("record") == "trial.md"
    return fire.Job(places, argparse.Namespace(workflow=workflow, trial=trial))


def root_of(run: runfolder.RunFolder) -> Path:
    settings = json.loads((run.project / ".claude/settings.local.json").read_text())
    excluded = [Path(entry) for entry in settings["claudeMdExcludes"]]
    roots = [path.parent for path in excluded if path.name == "AGENTS.md"]
    worktrees = [root for root in roots if (root / ".git").is_file()]
    return (worktrees or roots)[0]


def slot_file(places: runfolder.Places, port: int) -> Path:
    return places.scratch / "live-workflow-slots" / runfolder.SLOTS[port - runfolder.FIRST_PORT]


@contextlib.contextmanager
def slot_of(job: fire.Job, port: int):
    cleanup = contextlib.ExitStack()
    own = slot_file(job.places, port)
    taken = guarded_locks(own, job)
    for lock in taken:
        cleanup.callback(lock.unlink, missing_ok=True)
    with cleanup:
        yield


def guarded_locks(own: Path, job: fire.Job) -> list:
    claim = {"id": job.args.workflow, "record": fire.evidence_file(job).name}
    guard = (own.parent / ".guard").open("w")
    fcntl.flock(guard, fcntl.LOCK_EX)
    with guard:
        return take_over_locks(own, claim)


def take_over_locks(own: Path, claim: dict) -> list:
    require_no_script(own.parent, claim)
    engines = [own.with_name(f"engine-{name}") for name in sorted(runfolder.ENGINES)]
    held = [lock for lock in engines if runfolder.read_json(lock).get("id") == claim["id"]]
    return [lock for lock in [own, *held] if took_over(lock, claim)]


def require_no_script(folder: Path, claim: dict) -> None:
    held = [script_of(folder / name) for name in runfolder.SLOTS]
    alive = [found["pid"] for found in held if found.get("record") == claim["record"]]
    if alive:
        raise runfolder.Refused(f"a script of {claim['id']} still lives and writes {claim['record']}: pid {alive[0]}")


def script_of(lock: Path) -> dict:
    held = runfolder.holder(lock)
    line = listed_processes("-axww").get(held["pid"], "") if held else ""
    return held if OPERATOR_SCRIPT.search(line) else {}


def took_over(lock: Path, claim: dict) -> bool:
    other = script_of(lock).get("id", "")
    note = f"NOTE {lock.name} went to {other} before the takeover; the run goes on without it\n"
    print(note if other else "", end="", flush=True)
    if not other:
        lock.write_text(json.dumps({"pid": os.getpid(), **claim}))
    return not other


def stage_of(job: fire.Job, run: runfolder.RunFolder, port: int, started: datetime) -> fire.Stage:
    env = environment_of(job.places, run, port)
    scratch = tempfile.TemporaryDirectory(prefix="seed-", dir=run.base)
    with scratch as folder:
        spec = fire.spec_for(job, seeded_run(run, Path(folder) / "project", started), env)
    return fire.Stage(run, env, spec)


def environment_of(places: runfolder.Places, run: runfolder.RunFolder, port: int) -> dict:
    tester = run.horch.with_name(UI_PROP_TESTER)
    built = {"UI_PROP_TESTER_BIN": str(tester)} if tester.is_file() else {}
    env = {**runfolder.pane_environment(places, run), "PORT": str(port), **built}
    absent = () if run.zsh.is_dir() else ("ZDOTDIR",)
    return {key: value for key, value in env.items() if key not in absent}


def seeded_run(run: runfolder.RunFolder, seed: Path, started: datetime) -> SeededRun:
    clone = ["git", "clone", "--quiet", "--shared", "--no-checkout", str(run.project), str(seed)]
    subprocess.run(clone, check=True)
    runfolder.git(seed, "checkout", "--quiet", "--detach", commit_at(run.project, started))
    return SeededRun(run.base, run.state, run.session, seed)


def commit_at(repo: Path, at: datetime) -> str:
    return runfolder.git(repo, "rev-parse", f"HEAD@{{{at.strftime(STAMP)}}}")


def follow(job: fire.Job, stage: fire.Stage, clock: Clock) -> int:
    host = running_host(stage)
    facts = {**facts_of(job, stage, clock), "model": host.orchestrator_record().get("model")}
    player = Player(host, stage.run, takeover_script(job, stage, facts["tester"], clock.idle))
    recall(player)
    announce_takeover(player, clock)
    with contextlib.suppress(KeyboardInterrupt):
        facts["outcome"] = outcome_at_the_end(player, time.monotonic() + clock.seconds_left())
    fire.stop_fire(host, stage, facts)
    return record(job, stage, facts)


def takeover_script(job: fire.Job, stage: fire.Stage, tester: str, minutes: float | None) -> Script:
    script = fire.script_for(job, stage, tester)
    return replace(script, pace=replace(script.pace, idle=minutes * 60)) if minutes else script


def running_host(stage: fire.Stage) -> Host:
    host = Host(stage.run, stage.env)
    found = host.orchestrator_record()
    host.workspace, host.session, host.pane = found["workspace_id"], found["session_id"], found["pane_id"]
    host.result("pane", "list", "--workspace", host.workspace)
    return host


def facts_of(job: fire.Job, stage: fire.Stage, clock: Clock) -> dict:
    measured = {**fire.versions_of(stage), **fire.places_of(stage.run), "codex": fire.codex_is_available(stage)}
    at_start = {"commit": commit_at(job.places.root, clock.started), "started": clock.started_text()}
    given = {"spec": stage.spec, "trial": job.args.trial, "tester": stage.env.get("UI_PROP_TESTER_BIN", "")}
    prompt_limit = fire.pace_of(job.places).prompt
    return {**measured, **at_start, **given, "prompt_limit": prompt_limit, "outcome": fire.STOPPED_BY_HAND}


def outcome_at_the_end(player: Player, deadline: float) -> str:
    watch = contextlib.ExitStack()
    watch.push(say_what_still_works)
    with watch:
        player.until(deadline, player.step)
    return player.outcome_of(player.memory.ending)


def say_what_still_works(kind, *_) -> None:
    failed = kind is not None and issubclass(kind, Exception)
    print(STILL_WORKS if failed else "", end="", flush=True)


def announce_takeover(player: Player, clock: Clock) -> None:
    idle = f", idle limit {clock.idle:g} minutes" if clock.idle else ""
    limits = f"limit raised from {clock.old_limit:g} to {clock.limit:g} minutes{idle}"
    times = f"The fire started at {clock.started_text()}, the new script at {runfolder.now()}."
    said = f"the script was replaced after {clock.minutes():.0f} minutes, {limits}; no other operator action. {times}"
    player.log(REPLACED, text=said, limit=clock.limit)
    workflow = player.script.spec["id"]
    print(f"RESUMED {workflow}: the limit is {clock.limit:g} minutes after {clock.started_text()}", flush=True)


def record(job: fire.Job, stage: fire.Stage, facts: dict) -> int:
    recorder = fire.record_stopped if facts["outcome"] == fire.STOPPED_BY_HAND else record_end
    return recorder(job, stage, facts)


def record_end(job: fire.Job, stage: fire.Stage, facts: dict) -> int:
    base = stage.run.base
    evidence.collect_logs(base, stage.run.state)
    evidence.save_cost(stage.run, stage.env, facts["started"])
    (base / "fire.json").write_text(json.dumps(facts, indent=1) + "\n")
    text = section_of(job, stage, facts)
    evidence.append(fire.evidence_file(job), job.args.workflow, text)
    return fire.announce(job, base, facts, text)


def section_of(job: fire.Job, stage: fire.Stage, facts: dict) -> str:
    verify = job.places.oracle(stage.spec["fixture"]) / "verify.sh"
    note = "\n\n".join(entry["text"] for entry in replacements(stage.run))
    return fire.with_codex_note(evidence.section(evidence.Facts(facts), verify, note), facts)


if __name__ == "__main__":
    sys.exit(main())
