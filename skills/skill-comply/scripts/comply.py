#!/usr/bin/env python3
import sys

sys.dont_write_bytecode = True

import hashlib
import json
import math
import os
import re
import shlex
import shutil
import signal
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, nullcontext
from dataclasses import asdict, replace
from datetime import datetime, timezone
from functools import partial
from itertools import count
from pathlib import Path

from comply_lib import grade, prompts, record, report
from comply_lib.containment import SUMMARY as CONTAINMENT, check_domains, claude_version, check_protection, permitted_home_paths
from comply_lib.model import TOKEN_KEYS, Claude, Usage
from comply_lib.options import BASE_TOOLS, parse_options
from comply_lib.sandbox import STUBS, WAIT_SECONDS, build_sandbox, fixture_entries
from comply_lib.scenarios import LEVELS, load_scenarios, save_scenarios, scenarios_digest, start_files
from comply_lib.settings_guard import SettingsGuard
from comply_lib.spec import Spec, Step, load_spec, save_spec, spec_digest
from comply_lib.stand_in import unknown_calls
from comply_lib.target import files_that_call_the_browser, loads_on_demand, material, resolve_target, siblings_text, was_loaded, was_offered
from comply_lib.text import ComplyError, catching, explaining, head_tail, json_object, read_text, redact, require, require_none, system_reason, write_new
from comply_lib.trace import load_trace, save_trace
from comply_lib.workflows import find_workflows

MATERIAL_LIMIT = 120_000
START_FILES_LIMIT = 60_000
BROWSER = "{}: this calls `horch browser`, and no browser can start in the sandbox. For a task that needs no browser, use --without-browser"
HARNESS = "claude"
REPLACED = re.compile(rf"(?:{'|'.join(LEVELS.values())})-\d+\.\d+")
GRADER_SETTINGS = ("Grader model", "Grading method")
CALL_PURPOSES = ("spec", "scenarios", "subject", "grade")
STOP_SIGNALS = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)


def main(argv=None):
    arguments = sys.argv[1:] if argv is None else argv
    options = parse_options(arguments)
    usage = Usage()
    try:
        return exit_code(options, arguments, usage)
    finally:
        print(usage_text(usage))


def exit_code(options, arguments, usage):
    with catching(ComplyError) as stopped:
        return evaluate(options, arguments, usage)
    print(f"skill-comply: {redact(str(stopped.error))}", file=sys.stderr)
    return 1


def evaluate(options, arguments, usage):
    target = resolve_target(options.target)
    print(f"Target: {target_text(target)}")
    fill_defaults(options, target)
    claude = Claude(preflight(options, target))
    try:
        return follow_plan(Evaluation(options, target, claude, usage), arguments)
    finally:
        claude.stop_all()


def follow_plan(evaluation, arguments):
    evaluation.make_plan()
    return evaluation.show_plan() if evaluation.options.dry_run else evaluation.measure(arguments)


def fill_defaults(options, target):
    options.out = options.out or Path("eval-results") / target.name
    options.allowed_tools = options.allowed_tools or f"{BASE_TOOLS},{'Agent' if target.kind == 'agent' else 'Skill'}"


def preflight(options, target):
    program = shutil.which("claude")
    require(program, "the program claude is not on PATH")
    check_inputs(options)
    check_browser(options, target)
    check_output_folder(options.out, target)
    if not options.dry_run:
        check_protection(program)
        options.workflows = find_workflows(target, options.horch)
    return program


def check_inputs(options):
    given = [(check, path) for check, path in ((fixture_entries, options.fixtures), (load_spec, options.spec)) if path]
    for check, path in given:
        check(path)
    is_usable = not options.resume or (options.resume / "settings.json").is_file()
    require(is_usable, f"{options.resume}: not a run folder of skill-comply")


def check_browser(options, target):
    files = [] if options.without_browser else files_that_call_the_browser(target)
    warning = BROWSER.format(", ".join(files))
    require(options.dry_run or not files, warning)
    if files:
        print(f"      Warning: {warning}")


def check_output_folder(folder, target):
    is_inside = target.kind == "skill" and folder.resolve().is_relative_to(target.path.resolve())
    require(not is_inside, f"{folder}: the output folder must not be in the measured skill")
    explaining(OSError, f"{folder}: cannot be the output folder", system_reason)(folder.mkdir)(parents=True, exist_ok=True)
    record.load_records(folder)
    taken = [folder / name for name in ("spec.yaml", "scenarios.yaml") if os.path.lexists(folder / name)]
    require_none([f"{path}: a link to nothing or a folder is at this path. Remove it first" for path in taken if not path.is_file()])


class Evaluation:
    def __init__(self, options, target, claude, usage):
        self.options, self.target, self.claude, self.usage = options, target, claude, usage
        self.spec_path = options.spec or options.out / "spec.yaml"
        self.scenario_path = options.out / "scenarios.yaml"

    def make_plan(self):
        replaced = (self.spec_path, self.scenario_path) if self.options.new_spec else ()
        for path in replaced:
            archive(path)
        text = material(self.target, MATERIAL_LIMIT)
        self.spec = self.find_spec(text)
        print(f"      {len(self.spec.steps)} steps")
        self.scenarios = self.find_scenarios(text)
        print(f"      {len(self.scenarios.scenarios)} scenarios")

    def find_spec(self, text):
        if self.spec_path.exists():
            return self.reuse_spec()
        print("[1/4] Spec: make the list of expected steps")
        spec = agent_spec(self.target) if self.target.kind == "agent" else self.ask_spec(text)
        save_spec(self.spec_path, spec)
        return spec

    def reuse_spec(self):
        print(f"[1/4] Spec: reuse {redact(str(self.spec_path))}")
        spec = load_spec(self.spec_path)
        if spec.target_digest and spec.target_digest != self.target.digest:
            print("      The target changed after the spec was made. If its expected steps changed too, use --new-spec.")
        return spec

    def ask_spec(self, text):
        ask = partial(self.ask, self.options.gen_model, "spec")
        spec = prompts.ask_spec(ask, prompts.spec_prompt(self.target, text, self.options.mode))
        return replace(spec, target_digest=self.target.digest)

    def find_scenarios(self, text):
        if self.scenario_path.exists():
            print(f"[2/4] Scenarios: reuse {redact(str(self.scenario_path))}")
            return load_scenarios(self.scenario_path, self.target.name)
        print("[2/4] Scenarios: make 1 task at 3 levels")
        ask = partial(self.ask, self.options.gen_model, "scenarios")
        chosen = prompts.ask_scenarios(ask, prompts.scenario_prompt(self.target, text, self.spec), self.target.name)
        save_scenarios(self.scenario_path, chosen)
        return chosen

    def ask(self, model, purpose, prompt, heard=None):
        return self.claude.ask(prompt, model, self.options.gen_timeout, purpose, self.usage, heard)

    def show_plan(self):
        print(plan_text(self.spec, self.scenarios, self.options.out))
        return 0

    def measure(self, arguments):
        check_domains(self.spec.domains)
        self.folder = self.run_folder()
        self.repeats = max(self.options.repeats, saved_repeats(self.folder))
        self.usage.keep_in(self.folder)
        runs = self.guarded_runs()
        summary = self.summarize(arguments, runs)
        print("[4/4] Record")
        write = self.write_incomplete if summary["overall"] is None else self.write_record
        return write(summary)

    def guarded_runs(self):
        self.guard = SettingsGuard(self.folder)
        self.guard.start()
        try:
            return self.run_all()
        finally:
            self.claude.stop_all()
            self.guard.finish()

    def check_settings(self):
        checking = catching(ComplyError)
        checking(self.guard.check)()
        if checking.error:
            self.claude.stop_all()
            raise checking.error

    def run_folder(self):
        settings = {"skill digest": self.target.digest, "subject model": self.options.model, **self.conditions()}
        return self.resumed_folder(settings) if self.options.resume else new_run_folder(self.target.name, settings)

    def resumed_folder(self, settings):
        folder, path = self.options.resume, self.options.resume / "settings.json"
        saved = json_object(read_text(path))
        require(saved, f"{path}: this file is cut or damaged, so the run folder cannot be resumed. Start a new evaluation")
        free = GRADER_SETTINGS if self.options.regrade else ()
        changed = [key for key in settings if key not in free and saved.get(key) != settings[key]]
        require(not changed, f"{folder}: cannot resume, because these settings differ: {', '.join(changed)}")
        return folder

    def conditions(self):
        options = self.options
        return {
            "Spec digest": spec_digest(self.spec), "Scenarios digest": scenarios_digest(self.scenarios), "Grader model": options.grade_model,
            "Grading method": method_digest(),
            "Tools": options.allowed_tools, "Turn cap": str(options.max_turns), "Time limit": f"{options.timeout} seconds, {WAIT_SECONDS} for 1 command or for the wait at the end",
            "Fixtures digest": fixtures_digest(options.fixtures), "Containment": CONTAINMENT, "Simulation digest": simulation_digest(),
            "Claude Code version": claude_version(self.claude.program),
            "Workflow answers": options.workflows.text if options.workflows else "none", "Skills beside the target": siblings_text(self.target),
        }

    def run_all(self):
        todo = [(scenario, number) for scenario in self.scenarios.scenarios for number in range(1, self.repeats + 1)]
        print(f"[3/4] Runs: {len(todo)} subject runs. Run folder: {redact(str(self.folder))}")
        return run_in_pool(self.options.jobs, self.run_one, todo)

    def run_one(self, scenario, number):
        place = self.folder / f"{scenario.level_name}-{number}"
        saved = load_run(place) or self.start_run(scenario, place)
        run = {"key": place.name, "level": scenario.level_name, "unknown_calls": unknown_calls(saved["events"]), **saved, **self.grade_run(scenario, place, saved)}
        print(f"      {place.name}: {run['state']}, " + ("no score" if run["score"] is None else record.percent(run["score"])))
        return run

    def start_run(self, scenario, place):
        self.check_settings()
        place.mkdir()
        building = catching(ComplyError)
        box = building(build_sandbox)(self.scenarios, self.target, self.options.fixtures, self.spec.domains, self.options.workflows)
        if box is None:
            return save_run(place, run_facts("failed", str(building.error)), [], "")
        cleanup = nullcontext() if self.options.keep_sandbox else removing(box)
        with cleanup:
            saved = self.run_subject(scenario, place, box)
        self.check_settings()
        return saved

    def run_subject(self, scenario, place, box):
        done = self.claude.run_subject(scenario.prompt, box, self.options, self.usage, keeps_session=loads_on_demand(self.target))
        return save_run(place, self.subject_facts(done), done.session.events, prompts.evidence_of(done.session, box))

    def subject_facts(self, done):
        session = done.session
        is_missing = done.state in report.GRADED_STATES and not was_offered(self.target, session)
        end = ("failed", f"the harness did not offer {self.target.name} to the subject") if is_missing else (done.state, done.reason)
        return run_facts(*end, done.seconds, session.model, was_loaded(self.target, session))

    def grade_run(self, scenario, place, saved):
        path = place / "grade.json"
        if saved["state"] not in report.GRADED_STATES:
            return no_grade()
        is_reusable = path.exists() and not self.options.regrade
        graded = json_object(read_text(path)) if is_reusable else {}
        return graded or self.new_grade(scenario, path, saved)

    def new_grade(self, scenario, path, saved):
        archive(path)
        grading = catching(ComplyError)
        heard = set()
        outcome = grading(self.judge if self.spec.mode == "rubric" else self.label)(scenario, saved, partial(self.ask_grader, heard))
        if outcome is None:
            return {**no_grade(), "reason": f"not graded: {grading.error}"}
        return self.save_grade(path, *outcome, heard)

    def save_grade(self, path, labels, results, heard):
        scores = {"score": grade.score(self.spec, results), "score_with_withdrawn": grade.score_with_withdrawn(self.spec, results)}
        graded = {**scores, "results": redact([asdict(row) for row in results]), "labels": labels, "graders": sorted(heard)}
        write_new(path, json.dumps(graded, indent=2, ensure_ascii=False) + "\n")
        return graded

    def judge(self, scenario, saved, ask):
        evidence = head_tail(saved["evidence"], *prompts.EVIDENCE_LIMIT)
        prompt = prompts.judge_prompt(self.spec, scenario.prompt, evidence, start_files(self.scenarios.files, self.options.fixtures, START_FILES_LIMIT))
        parse = partial(grade.parse_judgement, spec=self.spec, evidence=evidence)
        return {}, prompts.ask_judges(ask, prompt, parse)

    def label(self, _scenario, saved, ask):
        events = saved["events"]
        parse = partial(grade.parse_labels, spec=self.spec, event_count=len(events))
        prompt = prompts.label_prompt(self.spec, events, saved["evidence"])
        labels, owners = prompts.ask_grade(ask, prompt, parse) if events else ({}, {})
        return labels, grade.grade_sequence(self.spec, labels, owners)

    def ask_grader(self, heard, prompt):
        return self.ask(self.options.grade_model, "grade", prompt, heard)

    def summarize(self, arguments, runs):
        scores = report.level_scores(runs)
        is_complete = all(score is not None for score in scores.values())
        return {
            "time": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"), "spec": self.spec, "scenarios": self.scenarios, "runs": runs, "kind": self.target.kind,
            "scores": scores, "overall": math.fsum(scores.values()) / len(LEVELS) if is_complete else None,
            "facts": {**self.facts(arguments, runs), **report.run_facts(self.spec, runs, self.target.kind)}, "repeats": self.repeats, "folder": redact(str(self.folder)),
            "changes": stated_changes(self.options.changes), "replaced": replaced_runs(self.folder),
        }

    def facts(self, arguments, runs):
        options, target = self.options, self.target
        return {
            "Command": f"`comply.py {redact(shlex.join(map(str, arguments)))}`",
            "Target": target_text(target),
            "Spec": f"`{display_path(self.spec_path)}`, mode {self.spec.mode}",
            "Subject model": f"{self.subject_model(runs)} (asked for: {options.model})",
            "Generation model": options.gen_model,
            **self.conditions(),
            "Grader model id": grader_ids(runs),
            "Permitted home paths": home_paths_text(),
            "Open domains": ", ".join(self.spec.domains) or "none",
            **usage_facts(self.usage),
            "Run folder": f"`{redact(str(self.folder))}`",
        }

    def subject_model(self, runs):
        return ", ".join(sorted({run["model"] for run in runs if run["model"]})) or self.options.model

    def write_record(self, summary):
        records = record.load_records(self.options.out)
        measured = self.measured_fields(summary)
        result = self.compare(records, measured, summary)
        summary["decision"] = f"Verdict: {result.label}. {result.note}"
        summary["changes"] = changes_text(summary["changes"], result.kind, self.options.changes)
        path = record.write_record(self.options.out, record_fields(records, measured, result), redact(report.render_body(summary)))
        print("\n".join([scores_text(summary), *report.notes_on_the_score(summary)]))
        print(f"Record: {redact(str(path))}\nOverall score: {report.overall_text(summary)}. Verdict: {result.label}")
        return 0

    def compare(self, records, measured, summary):
        facts = summary["facts"]
        settings = {key: facts[key] for key in record.SETTING_LINES}
        overall = measured["scores"]["overall"]
        unloaded = tuple(report.levels_with_no_load(summary["runs"], self.target.kind))
        return record.compare(records, record.Measured(
            self.target.digest, measured["model"], overall, settings, facts[record.RUNS_LINE], facts[record.RANGE_LINE], record.step_counts(facts[record.STEPS_LINE]),
            measured["scores"], unloaded, facts[record.LIMITED_LINE]))

    def measured_fields(self, summary):
        scores = {level: round(value, 3) for level, value in summary["scores"].items()}
        return {
            "skill": self.target.name, "skill_digest": self.target.digest, "date": datetime.now().strftime("%Y-%m-%d"), "kind": None,
            "harness": HARNESS, "model": self.subject_model(summary["runs"]), "spec": display_path(self.spec_path),
            "scores": {**scores, "overall": round(summary["overall"], 3)},
        }

    def write_incomplete(self, summary):
        summary["decision"] = "No decision. A level has no valid run, so this evaluation has no overall score and no ER number."
        path = self.folder / "incomplete.md"
        archive(path)
        write_new(path, f"# Incomplete evaluation of {self.target.name}\n\n" + redact(report.render_body(summary)))
        print(scores_text(summary))
        print(f"INCOMPLETE: a level has no valid run, so no record was written. Partial report: {redact(str(path))}")
        print(f"Repeat the same command with --resume {shlex.quote(str(self.folder))} to run only what failed.")
        return 1


def agent_spec(target):
    step = Step("invoke-agent", f"Start the agent {target.name}", True, f"A call of the Agent tool that starts {target.name}")
    return Spec(f"{target.name}-invocation", f"Invocation of {target.name}", target.main_file.name, 1, "sequence", (step,), 0.6, target.digest)


def archive(path):
    numbered = (path.with_name(f"{path.stem}.{number}{path.suffix}") for number in count(1))
    free = next(old for old in numbered if not os.path.lexists(old))
    if os.path.lexists(path):
        path.rename(free)


def new_run_folder(name, settings):
    state = Path(os.environ.get("HORCH_STATE_DIR") or Path.home() / ".local/state/horch")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    folder = state / "skill-comply" / f"{name}-{stamp}"
    folder.mkdir(parents=True, mode=0o700)
    write_new(folder / "settings.json", json.dumps(settings, indent=2) + "\n")
    return folder


def saved_repeats(folder):
    numbers = [path.name.rpartition("-")[2] for path in folder.iterdir()]
    return max((int(number) for number in numbers if number.isdigit()), default=0)


def method_digest():
    return digest_of((prompts.FOLDER / "label.md", prompts.FOLDER / "judge.md", Path(prompts.__file__), Path(grade.__file__)))


def simulation_digest():
    return digest_of(sorted(STUBS.glob("*.sh")))


def digest_of(parts):
    return "sha256:" + hashlib.sha256(b"\0".join(part.read_bytes() for part in parts)).hexdigest()


def fixtures_digest(folder):
    if not folder:
        return "none"
    folders, files = fixture_entries(folder)
    lines = [f"{relative}/\n" for relative in folders]
    lines += [f"{relative}\0{hashlib.sha256((folder / relative).read_bytes()).hexdigest()}\n" for relative in files]
    return "sha256:" + hashlib.sha256("".join(lines).encode()).hexdigest()


def run_in_pool(jobs, run_one, todo):
    pool = ThreadPoolExecutor(max_workers=jobs)
    undo = ExitStack()
    undo.callback(pool.shutdown, wait=False, cancel_futures=True)
    with undo:
        runs = finished_runs(pool, run_one, todo)
        undo.pop_all()
    pool.shutdown()
    return runs


def finished_runs(pool, run_one, todo):
    waiting = [pool.submit(run_one, *item) for item in todo]
    return [job.result() for job in waiting]


def removing(box):
    cleanup = ExitStack()
    cleanup.callback(box.remove)
    return cleanup


def load_run(place):
    saved = saved_facts(place)
    has_result = saved.get("state") in report.GRADED_STATES
    if not has_result:
        archive(place)
    return {**saved, "events": load_trace(place / "trace.jsonl"), "evidence": read_text(place / "result.md")} if has_result else None


def replaced_runs(folder):
    places = sorted(path for path in folder.iterdir() if REPLACED.fullmatch(path.name))
    return [{"key": place.name, "state": "stopped", "reason": "It left no result.", **saved_facts(place)} for place in places]


def saved_facts(place):
    path = place / "run.json"
    return json_object(read_text(path)) if path.is_file() else {}


def grader_ids(runs):
    return ", ".join(sorted({model for run in runs for model in run.get("graders", [])})) or "unknown"


def run_facts(state, reason, seconds=0.0, model="", loaded=False):
    return {"state": state, "reason": reason, "seconds": round(seconds, 1), "model": model, "loaded": loaded}


def save_run(place, facts, events, evidence):
    save_trace(place / "trace.jsonl", events)
    write_new(place / "result.md", evidence)
    write_new(place / "run.json", json.dumps(facts, indent=2, ensure_ascii=False) + "\n")
    return {**facts, "events": events, "evidence": evidence}


def no_grade():
    return {"score": None, "results": [], "labels": {}, "graders": []}


def target_text(target):
    return f"{target.kind} `{target.name}` at `{redact(str(target.path))}`, {target.digest}"


def display_path(path):
    path = path.resolve()
    here = Path.cwd().resolve()
    return str(path.relative_to(here)) if path.is_relative_to(here) else redact(str(path))


def home_paths_text():
    return ", ".join(f"`{path}`" for path in redact(permitted_home_paths())) or "none"


def record_fields(records, measured, result):
    compared = {"kind": result.kind, "previous": result.previous, "delta": result.delta, "verdict": result.verdict}
    return {"er": record.next_id(records), **measured, **compared}


def stated_changes(text):
    return redact(text) if text else "None stated."


def changes_text(text, kind, stated):
    is_unstated = kind == "change" and not stated
    return "The content of the target changed after the previous record. No text was given with `--changes`." if is_unstated else text


def plan_text(spec, chosen, out):
    scenarios = [f"  {scenario.level_name}: {scenario.description[:60]}" for scenario in chosen.scenarios]
    steps = [f"  {'*' if step.required else ' '} {step.id}: {step.description}" for step in spec.steps]
    heading = f"Spec {spec.id}, mode {spec.mode}, {len(spec.steps)} steps:"
    return "\n".join([*scenarios, heading, *steps, f"Steps with * are required. Files: {redact(str(out))}"])


def scores_text(summary):
    return "\n".join(f"      {level}: {report.level_text(level, summary)}" for level in LEVELS.values())


def usage_text(usage):
    lines = [f"Model runs: {calls_text(usage.calls)}", f"Tokens: {tokens_text(usage.calls)}", f"Time: {usage.seconds:.0f} seconds"]
    total = [f"Model runs of all commands of this run folder: {calls_text(usage.all_calls)}"] if usage.earlier else []
    return "\n".join(lines + total)


def usage_facts(usage):
    return {
        "Model runs": calls_text(usage.all_calls),
        "Tokens": tokens_text(usage.all_calls),
        "Time of the last command": f"{usage.seconds:.0f} seconds",
    }


def calls_text(calls):
    counts = Counter(call["purpose"] for call in calls)
    detail = ", ".join(f"{counts[name]} {name}" for name in CALL_PURPOSES if counts[name])
    return f"{len(calls)} ({detail})" if calls else "0"


def tokens_text(calls):
    sums = {name: sum(call[name] for call in calls) for name in TOKEN_KEYS}
    unknown = sum(not call["is_known"] for call in calls)
    text = f"input {sums['input']}, cache write {sums['cache_write']}, cache read {sums['cache_read']}, output {sums['output']}. List price: {sums['cost_usd']:.2f} USD"
    return text + (f". Unknown for {unknown} runs that gave no usage" if unknown else "")


def leave(number, _frame):
    code = 128 + number
    for other in STOP_SIGNALS:
        signal.signal(other, signal.SIG_IGN)
    raise SystemExit(code)


def start():
    heard = [number for number in STOP_SIGNALS if signal.getsignal(number) != signal.SIG_IGN]
    for number in heard:
        signal.signal(number, leave)
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace", line_buffering=True)
    sys.stderr.reconfigure(encoding="utf-8", errors="backslashreplace")
    raise SystemExit(main())


if __name__ == "__main__":
    start()
