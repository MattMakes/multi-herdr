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
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "workflow"))

import evidence
import fire
import runfolder
from evidence import Facts, append, collect_logs, save_cost, section
from host import Host, environments, listed_processes
from ledger import GATE_PREFIX, Ledger, moment
from player import ACCEPT_DEMO, REFUSE_DEMO, Memory, Player, named_files, operator_log, phase_of, reply_for
from prompts import Prompt
from workflow_spec import UI_PROP_TESTER

REPLACED = "script-replaced"
QUESTION_KINDS = ("unnamed-question", "gate-question")
LIMITED_REPLIES = ("answers", "codex")
OPERATOR_SCRIPT = re.compile(r"\b(fire|resume)\.py\b")


@dataclass(frozen=True)
class Takeover:
    job: fire.Job
    stage: fire.Stage
    started: datetime


def main() -> int:
    args = arguments()
    os.environ.pop("ANTHROPIC_API_KEY", None)
    fire.handle_stops(fire.interrupt)
    try:
        return resume(args.run_folder.resolve(), args.limit)
    except tuple(fire.STOPS) as why:
        return fire.stopped(why)


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Take over a live workflow fire whose script is gone.")
    parser.add_argument("run_folder", type=Path)
    parser.add_argument("--limit", type=float, required=True, help="minutes from the first start of the fire")
    return parser.parse_args()


def resume(folder: Path, limit: float) -> int:
    run = run_of(folder)
    require_open_run(run)
    started = started_at(run)
    require_longer_limit(run, started, limit)
    port = port_of(run)
    places = runfolder.Places.of(root_of(run))
    evidence.WORKFLOWS = places.root / "workflows"
    job = job_of(places, run, port)
    with slot_of(job, port):
        env = environment_of(places, run, port)
        stage = fire.Stage(run, env, spec_at_start(job, run, env, started))
        return follow(Takeover(job, stage, started), limit)


def run_of(folder: Path) -> runfolder.RunFolder:
    tag = folder.name.rpartition("-")[2]
    return runfolder.RunFolder(folder, Path.home() / ".local/state/hwf" / tag, f"hwf{tag}")


def require_open_run(run: runfolder.RunFolder) -> None:
    if (run.base / "fire.json").is_file():
        raise runfolder.Refused(f"{run.base} has a fire.json: the run has ended")
    if not any(entry["kind"] == "request" for entry in operator_log(run)):
        raise runfolder.Refused(f"{run.base}/operator.jsonl has no request: there is no run to take over")


def port_of(run: runfolder.RunFolder) -> int:
    marked = [env for env in environments().values() if f" HORCH_STATE_DIR={run.state} " in env]
    named = [int(port) for env in marked for port in re.findall(r" PORT=(\d+) ", env)]
    ports = Counter(port for port in named if 0 <= port - runfolder.FIRST_PORT < len(runfolder.SLOTS))
    if not ports:
        raise runfolder.Refused(f"no process of {run.base} is left: the run has ended")
    return ports.most_common(1)[0][0]


def job_of(places: runfolder.Places, run: runfolder.RunFolder, port: int) -> fire.Job:
    workflow = run.base.parent.name.removeprefix("live-workflow-")
    held = runfolder.read_json(slot_file(places, port))
    trial = held.get("id") == workflow and held.get("record") == "trial.md"
    return fire.Job(places, argparse.Namespace(workflow=workflow, trial=trial))


def root_of(run: runfolder.RunFolder) -> Path:
    settings = json.loads((run.project / ".claude/settings.local.json").read_text())
    excluded = [Path(entry) for entry in settings["claudeMdExcludes"]]
    roots = [path.parent for path in excluded if path.name == "AGENTS.md"]
    return next((root for root in roots if (root / ".git").is_file()), roots[0])


def slot_file(places: runfolder.Places, port: int) -> Path:
    return places.scratch / "live-workflow-slots" / runfolder.SLOTS[port - runfolder.FIRST_PORT]


def started_at(run: runfolder.RunFolder) -> datetime:
    made = (run.logs / "herdr-server.log").stat()
    return datetime.fromtimestamp(int(made.st_birthtime), timezone.utc)


def stamp(at: datetime) -> str:
    return at.strftime("%Y-%m-%dT%H:%M:%SZ")


def environment_of(places: runfolder.Places, run: runfolder.RunFolder, port: int) -> dict:
    tester = run.horch.with_name(UI_PROP_TESTER)
    env = {**runfolder.pane_environment(places, run), "PORT": str(port)}
    if tester.is_file():
        env["UI_PROP_TESTER_BIN"] = str(tester)
    if not run.zsh.is_dir():
        del env["ZDOTDIR"]
    return env


def spec_at_start(job: fire.Job, run: runfolder.RunFolder, env: dict, started: datetime) -> dict:
    with tempfile.TemporaryDirectory(prefix="seed-", dir=run.base) as scratch:
        seed = Path(scratch) / "project"
        clone = ["git", "clone", "--quiet", "--no-hardlinks", "--no-checkout", str(run.project), str(seed)]
        subprocess.run(clone, check=True)
        runfolder.git(seed, "checkout", "--quiet", "--detach", commit_at(run.project, started))
        seeded = SeededRun(run.base, run.state, run.session, seed)
        return fire.spec_for(job, seeded, env)


@dataclass(frozen=True)
class SeededRun(runfolder.RunFolder):
    seed: Path

    @property
    def project(self) -> Path:
        return self.seed


def commit_at(repo: Path, at: datetime) -> str:
    return runfolder.git(repo, "rev-parse", f"HEAD@{{{stamp(at)}}}")


def require_longer_limit(run: runfolder.RunFolder, started: datetime, limit: float) -> None:
    old, passed = limit_before(run), minutes_since(started)
    if limit <= max(old, passed):
        raise runfolder.Refused(f"--limit {limit:g} is not above the old limit {old:g} and the {passed:.0f} minutes that passed")


def minutes_since(started: datetime) -> float:
    return (datetime.now(timezone.utc) - started).total_seconds() / 60


def replacements(run: runfolder.RunFolder) -> list:
    return [entry for entry in operator_log(run) if entry["kind"] == REPLACED]


def limit_before(run: runfolder.RunFolder) -> float:
    limits = [entry["limit"] for entry in replacements(run)]
    return limits[-1] if limits else fire.DEFAULT_LIMIT_MINUTES


@contextlib.contextmanager
def slot_of(job: fire.Job, port: int):
    cleanup = contextlib.ExitStack()
    for lock in guarded_locks(slot_file(job.places, port), job):
        cleanup.callback(lock.unlink, missing_ok=True)
    with cleanup:
        yield


def guarded_locks(own: Path, job: fire.Job) -> list:
    claim = {"id": job.args.workflow, "record": fire.evidence_file(job).name}
    with (own.parent / ".guard").open("w") as guard:
        fcntl.flock(guard, fcntl.LOCK_EX)
        require_no_script(own.parent, claim)
        engine = own.with_name("engine")
        engines = [engine] if runfolder.read_json(engine).get("id") == claim["id"] else []
        return [lock for lock in [own, *engines] if took_over(lock, claim)]


def require_no_script(folder: Path, claim: dict) -> None:
    held = [script_of(folder / name) for name in runfolder.SLOTS]
    alive = [found["pid"] for found in held if found.get("record") == claim["record"]]
    if alive:
        raise runfolder.Refused(f"a script of {claim['id']} still lives and writes {claim['record']}: pid {alive[0]}")


def script_of(lock: Path) -> dict:
    held = runfolder.holder(lock)
    return held if held and OPERATOR_SCRIPT.search(listed_processes("-axww").get(held["pid"], "")) else {}


def took_over(lock: Path, claim: dict) -> bool:
    other = script_of(lock)
    if other:
        print(f"NOTE {lock.name} went to {other['id']} before the takeover; the run goes on without it", flush=True)
        return False
    lock.write_text(json.dumps({"pid": os.getpid(), **claim}))
    return True


def follow(takeover: Takeover, limit: float) -> int:
    host = running_host(takeover.stage)
    facts = {**facts_of(takeover), "model": host.orchestrator_record().get("model")}
    player = Player(host, takeover.stage.run, fire.script_for(takeover.job, takeover.stage, facts["tester"]))
    player.memory = memory_of(player)
    log_replacement(player, takeover, limit)
    deadline = time.monotonic() + (limit - minutes_since(takeover.started)) * 60
    print(f"RESUMED {takeover.job.args.workflow}: the limit is {limit:g} minutes after {stamp(takeover.started)}", flush=True)
    with contextlib.suppress(KeyboardInterrupt):
        facts["outcome"] = outcome_at_the_end(player, deadline)
    fire.stop_fire(host, takeover.stage, facts)
    return record(takeover, facts)


def facts_of(takeover: Takeover) -> dict:
    job, stage = takeover.job, takeover.stage
    return {
        "codex": fire.codex_is_available(stage),
        "commit": commit_at(job.places.root, takeover.started),
        **fire.versions_of(stage),
        **fire.places_of(stage.run),
        "spec": stage.spec,
        "trial": job.args.trial,
        "prompt_limit": fire.pace_of(job.places).prompt,
        "started": stamp(takeover.started),
        "tester": stage.env.get("UI_PROP_TESTER_BIN", ""),
        "outcome": fire.STOPPED_BY_HAND,
    }


def running_host(stage: fire.Stage) -> Host:
    host = Host(stage.run, stage.env)
    found = host.orchestrator_record()
    host.workspace, host.session, host.pane = found["workspace_id"], found["session_id"], found["pane_id"]
    host.result("pane", "list", "--workspace", host.workspace)
    return host


def outcome_at_the_end(player: Player, deadline: float) -> str:
    try:
        player.until(deadline, player.step)
        return player.outcome_of(player.memory.ending)
    except Exception:
        print("ERROR: this script stops, and the fleet of the run still works. Start resume.py again.", flush=True)
        raise


def log_replacement(player: Player, takeover: Takeover, limit: float) -> None:
    old = limit_before(takeover.stage.run)
    text = (
        f"the script was replaced after {minutes_since(takeover.started):.0f} minutes, limit raised from {old:g} to {limit:g} minutes; "
        f"no other operator action. The fire started at {stamp(takeover.started)}, the new script at {runfolder.now()}."
    )
    player.log(REPLACED, text=text, limit=limit)


def record(takeover: Takeover, facts: dict) -> int:
    job, stage = takeover.job, takeover.stage
    if facts["outcome"] == fire.STOPPED_BY_HAND:
        return fire.record_stopped(job, stage, facts)
    collect_logs(stage.run.base, stage.run.state)
    save_cost(stage.run, stage.env, facts["started"])
    (stage.run.base / "fire.json").write_text(json.dumps(facts, indent=1) + "\n")
    verify = job.places.oracle(stage.spec["fixture"]) / "verify.sh"
    note = "\n\n".join(entry["text"] for entry in replacements(stage.run))
    text = fire.with_codex_note(section(Facts(facts), verify, note), facts)
    append(fire.evidence_file(job), job.args.workflow, text)
    return fire.announce(job, stage.run.base, facts, text)


def memory_of(player: Player) -> Memory:
    log = operator_log(player.run)
    memory = Memory(replies=sum(entry["kind"] in LIMITED_REPLIES for entry in log))
    memory.done = done_in_log(player, log)
    memory.asked = next((entry["text"] for entry in reversed(log) if entry["kind"] in QUESTION_KINDS), "")
    recall_last_turn(player, memory, log)
    recall_typed_answers(player, memory)
    recall_open_prompts(player, log)
    return memory


def done_in_log(player: Player, log: list) -> set:
    ids = {task["name"]: task["task_id"] for task in player.ledger.tasks()}
    keys = {
        "gate": lambda entry: ("gate", ids[entry["task"]], GATE_PREFIX + entry["question"]),
        "demo": lambda entry: ("demo", entry["task"]),
        "file": lambda entry: ("files", entry["phase"]),
        "env": lambda entry: ("env", entry["worker"]),
        "long-wait": lambda entry: ("long-wait", entry["command"]),
    }
    return {keys[entry["kind"]](entry) for entry in log if entry["kind"] in keys}


def recall_last_turn(player: Player, memory: Memory, log: list) -> None:
    turn = player.idle()
    if not turn:
        return
    ended = moment(player.host.transcript().messages()[-1]["timestamp"]).replace(microsecond=0)
    since = [entry for entry in log if moment(entry["time"]) >= ended]
    asked = [entry for entry in since if entry["kind"] in QUESTION_KINDS]
    heard = asked or any(entry.get("delivered") is False for entry in since)
    unnamed = [entry["text"] for entry in asked if entry["kind"] == "unnamed-question"]
    memory.seen_turn = turn[0] if heard else None
    memory.awaited = unnamed[-1] if unnamed else ""


def recall_typed_answers(player: Player, memory: Memory) -> None:
    typed = typed_messages(player)
    held = [task for task in player.ledger.held_gates() if ("gate", task["task_id"], task["held_reason"]) not in memory.done]
    for task in held:
        asked = player.ledger.asked_at(f"QUESTION: {task['name']} waits at an operator gate:")
        answered = [text for at, text in typed if asked and at > moment(asked) and answers_gate(player, task, text)]
        if answered:
            memory.once("gate", task["task_id"], task["held_reason"])
            log_unlogged_reply(player, task, answered[0])
    for gate in player.ledger.open_default_gates():
        if any(at > moment(gate["ready_at"]) and text in (ACCEPT_DEMO, REFUSE_DEMO) for at, text in typed):
            memory.once("demo", gate["task_id"])


def typed_messages(player: Player) -> list:
    sent = [entry for entry in player.host.transcript().messages() if entry["type"] == "user"]
    return [(moment(entry["timestamp"]), text_of(entry["message"].get("content"))) for entry in sent]


def text_of(content) -> str:
    blocks = [{"text": content}] if isinstance(content, str) else content or []
    return "\n".join(block.get("text", "") for block in blocks).strip()


def answers_gate(player: Player, task: dict, text: str) -> bool:
    reply = reply_for(player.script.operator, phase_of(task))
    return text == reply or text.startswith(f"Answer to the gate of {task['name']} (")


def log_unlogged_reply(player: Player, task: dict, text: str) -> None:
    question = task["held_reason"].removeprefix(GATE_PREFIX)
    asked = {"task": task["name"], "phase": phase_of(task), "question": question}
    player.log("gate", text=text, delivered=True, **asked, files=named_files(player.script.spec, question))


def recall_open_prompts(player: Player, log: list) -> None:
    last = {entry["pane"]: entry for entry in log if entry["kind"] in ("blocked", "prompt")}
    for pane, entry in last.items():
        if entry["kind"] == "blocked":
            waited = (datetime.now(timezone.utc) - moment(entry["time"])).total_seconds()
            player.prompts.open[pane] = Prompt(entry["command"], player.owner_of(pane), time.monotonic() - waited)


if __name__ == "__main__":
    sys.exit(main())
