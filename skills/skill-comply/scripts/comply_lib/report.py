import re
from collections import Counter
from statistics import fmean as mean

from comply_lib.grade import place_text
from comply_lib.prompts import needed
from comply_lib.record import LIMITED_LINE, RANGE_LINE, RUNS_FOR_A_VERDICT, RUNS_LINE, STEPS_LINE, UNLOADED_LINE, percent, quote, table
from comply_lib.scenarios import LEVELS
from comply_lib.text import head_tail

MARKDOWN_MARK = re.compile(r"(?<![^\r\n])(?=## |```|~~~)")
ESCAPE = r"\\"
GRADED_STATES = ("completed", "turn cap")
LOW = 0.6
RUBRIC_RULE = (
    "Mode `rubric`: a judge reads the result. A met rule needs an exact quote of it, and a program checks the quote. "
    "The majority of 3 judge answers counts for each rule, and 2 equal answers need no third. The score is the met required rules divided by all required rules."
)
SEQUENCE_RULE = (
    "Mode `sequence`: a model labels the events, and a program checks their order. "
    "The score is the required steps that happened in the right order divided by all required steps. "
    "A `withdrawn` step happened, but an earlier step that it needs failed, so the score counts it as missed."
)
NO_OVERALL = "none, because a level has no valid run"
LIMITS = (
    "Limit: GitHub, horch and nested agents were simulated, and `origin` was a local folder. This record proves no real pull request.",
    "Containment: the subject could write only in its sandbox folder, and could read only the `Permitted home paths` of the home folder.",
    "Limit: the network was closed to the subject, except the `Open domains`. On macOS it could start no server. It could read the files outside the home folder, and on macOS not the shared temp folder.",
)
REPLACED_RUN = "Failed run that a later command replaced, not in any score: {} ({}). {}"
WEAK_RULES = "Weak rules: the result met each of these rules in too few runs. A hook cannot check them, so change the text of the target."
NOT_LOADED = {
    "skill": "The subject did not load the target in: {}. A score there is no proof for or against its steps. Look at the description first.",
    "agent": "The subject did not start the agent in: {}. Look at the description first.",
    "rule": "The rule was not loaded in: {}, because no tool call touched a file that its `paths` cover. A score there says nothing about the rule. Give the task such a file.",
}
UNKNOWN_LOAD = "The program cannot tell if the rule was loaded in: {}. A score there says nothing about the rule. Look in the timeline for a file that its `paths` cover."
NO_LOAD_SEEN = "no load of the target seen at {}"
PART_LOADED = "target loaded in only {} of {} runs at {}"
DESCRIPTION_FIRST = ". The target was not loaded in {} of {} runs, so correct its description first"
LIMITED = "limited by the stand-in"
LIMITED_RUN = "Limited by the stand-in: {} called {}, and the simulated program has no answer for it. A low score there says nothing about the steps."
LIMITED_STEP = "- Do not change the skill for these scores. Measure another task (`--new-spec`), or add the answer to `scripts/stubs/`."
SPEC_LIMITED = "limited by the spec"
SPEC_LIMIT = "Limited by the spec: in {} of {} runs, `{}` had no action of its own. The action that proves it already counts for `{}`, so the score is too low."
SPEC_STEP = "- Do not change the skill for these scores. Correct the spec: make 1 step of the 2, or use `--new-spec`."
CAUSE = "1 cause: in {} of {} runs, `{}` failed. These steps happened and need it, so the score lost them with it: {}."
CHECK_LABELS = "- Compare the labels of 1 run with its timeline before you trust the score."
CHANGE_TARGET = "- Change the skill for 1 cause at a time, then measure again with `--changes \"<what you changed>\"`."
REPEAT_RUNS = "- Get 3 runs of each level before you decide something on this score: repeat the command with `--resume {} --repeats 3`. It keeps the finished runs."
FEW_RUNS = "Limit: a level has fewer than 3 valid runs. The scores give a direction and not a proof."
NEEDS_COVERED_FILE = "- No run is known to have loaded the rule in: {}. Give the task a file that its `paths` cover, with `--new-spec`. Do not change the rule for these scores."
HOOK_CANDIDATES = "Hook candidates: these required steps happened in too few runs. This is advice."
LOW_LEVEL_READINGS = {
    "supportive": "The supportive level is low, although the prompt asks for the target. Its steps are unclear, too many or not possible here.",
    "neutral": "Supportive is good and neutral is low. The target works only when somebody asks for it.",
    "competing": "Only the competing level is low. The target gives way when the prompt pulls against it.",
}


def values_by_level(runs, key="score"):
    return {level: [run[key] for run in with_score(runs) if run["level"] == level] for level in LEVELS.values()}


def level_scores(runs):
    return {level: mean(values) if values else None for level, values in values_by_level(runs).items()}


def score_with_withdrawn(runs):
    return mean([mean(values) for values in values_by_level(runs, "score_with_withdrawn").values() if values])


def run_facts(spec, runs, kind):
    limited = [run for run in with_score(runs) if is_limited(run)]
    return {
        RUNS_LINE: fewest_runs(runs), RANGE_LINE: overall_range(runs), STEPS_LINE: steps_met(spec, runs),
        UNLOADED_LINE: ", ".join(levels_with_no_load(runs, kind)) or "none", LIMITED_LINE: len(limited),
    }


def fewest_runs(runs):
    return min(map(len, values_by_level(runs).values()))


def overall_range(runs):
    return round(mean([max(values, default=0) - min(values, default=0) for values in values_by_level(runs).values()]), 3)


def with_score(runs):
    return [run for run in runs if run["score"] is not None]


def without_score(runs):
    return [run for run in runs if run["score"] is None]


def render_body(evaluation):
    parts = [
        ("Context", context(evaluation)),
        ("Expected sequence", expected(evaluation)),
        ("Scenarios", scenarios(evaluation)),
        ("Results", results(evaluation)),
        ("Failures and causes", failures(evaluation)),
        ("Changes made", evaluation["changes"]),
        ("Decision", evaluation["decision"]),
        ("Next", next_steps(evaluation)),
    ]
    return "\n\n".join(f"## {title}\n\n{MARKDOWN_MARK.sub(ESCAPE, text)}" for title, text in parts) + "\n"


def context(evaluation):
    return "\n".join([*(f"- {notice}" for notice in notices(evaluation)), "", summary(evaluation), "", *(f"- {key}: {value}" for key, value in evaluation["facts"].items())])


def summary(evaluation):
    spec, repeats = evaluation["spec"], evaluation["repeats"]
    rows = [
        ["time", evaluation["time"]],
        ["spec", f"`{spec.id}`, {len(spec.steps)} steps"],
        ["scenarios", f"{len(LEVELS)}, {repeats} run{'s' if repeats > 1 else ''} of each"],
        ["overall score", overall_text(evaluation)],
        ["hook threshold", percent(spec.threshold)],
        ["recommendation", recommendation(evaluation)],
    ]
    return table(["summary", "value"], rows)


def overall_text(evaluation):
    if evaluation["overall"] is None:
        return NO_OVERALL
    unseen = ", ".join(levels_with_no_load(evaluation["runs"], evaluation["kind"]))
    score = marked_score(evaluation["overall"], with_score(evaluation["runs"]), required_steps(evaluation["spec"]))
    return ", ".join([score, *([NO_LOAD_SEEN.format(unseen)] if unseen else []), *partly_loaded(evaluation)])


def required_steps(spec):
    count = sum(step.required for step in spec.steps)
    return f" of {count} required step{'s' if count > 1 else ''}"


def levels_with_no_load(runs, kind):
    loaded = levels_of([run for run in with_score(runs) if run["loaded"]])
    return [] if kind == "agent" else [level for level in LEVELS.values() if level not in loaded]


def partly_loaded(evaluation):
    levels = [] if evaluation["kind"] == "agent" else LEVELS.values()
    counts = [(*load_count(evaluation, level), level) for level in levels]
    return [PART_LOADED.format(loaded, valid, level) for loaded, valid, level in counts if 0 < loaded < valid]


def load_count(evaluation, level):
    valid = [run["loaded"] is True for run in with_score(evaluation["runs"]) if run["level"] == level]
    return sum(valid), len(valid)


def marked_score(score, runs, counted=""):
    withdrawn = f"{percent(score_with_withdrawn(runs))} with the withdrawn steps"
    marks = {withdrawn: causes(runs), LIMITED: limited_runs(runs), SPEC_LIMITED: spec_limited_runs(runs)}
    return ", ".join([percent(score) + counted, *(mark for mark, limited in marks.items() if limited)])


def causes(runs):
    rows = [(row["withdrawn_for"], run["key"], f"`{row['step_id']}`") for run in runs for row in run["results"] if row["withdrawn_for"]]
    return {cause: [(key, step) for other, key, step in rows if other == cause] for cause, _, _ in rows}


def cause_lines(runs):
    return [CAUSE.format(len(dict(found)), len(runs), cause, ", ".join(dict.fromkeys(step for _, step in found))) for cause, found in causes(runs).items()]


def limited_runs(runs):
    return [run for run in runs if run["unknown_calls"]]


def spec_limited_runs(runs):
    return [run for run in runs if any(row["counted_for"] for row in run["results"])]


def is_limited(run):
    return bool(limited_runs([run]) or spec_limited_runs([run]))


def recommendation(evaluation):
    runs = {
        "no run has a grade": with_score(evaluation["runs"]),
        "no run is known to have loaded the rule": loaded_runs(evaluation),
        "the stand-in or the spec limited each run": runs_for_advice(evaluation),
    }
    obstacle = next((reason for reason, usable in runs.items() if not usable), None)
    return f"none: {obstacle}" if obstacle else advice(evaluation)


def advice(evaluation):
    spec, runs = evaluation["spec"], runs_for_advice(evaluation)
    weak = ", ".join(row[0] for row in weak_steps(spec, runs))
    action = "change the text of the target for" if spec.mode == "rubric" else "propose a hook for"
    return f"{action} {weak}{load_caution(evaluation, runs)}" if weak else "none: no required step is below the threshold"


def load_caution(evaluation, runs):
    unloaded = [run for run in runs if not run["loaded"]]
    return DESCRIPTION_FIRST.format(len(unloaded), len(runs)) if unloaded and evaluation["kind"] == "skill" else ""


def runs_for_advice(evaluation):
    return [run for run in loaded_runs(evaluation) if not is_limited(run)]


def loaded_runs(evaluation):
    valid = with_score(evaluation["runs"])
    return [run for run in valid if run["loaded"]] if evaluation["kind"] == "rule" else valid


def notices(evaluation):
    runs = evaluation["runs"]
    capped = [run for run in runs if run["state"] == "turn cap"]
    few = [FEW_RUNS] if fewest_runs(runs) < RUNS_FOR_A_VERDICT else []
    unfinished = named_runs("Turn cap: these runs were graded on an unfinished trace", capped)
    failed = named_runs("Failed runs, not in any score", without_score(runs))
    replaced = [REPLACED_RUN.format(run["key"], run["state"], head_tail(run["reason"], 300, 0)) for run in evaluation["replaced"]]
    return [*LIMITS, *few, *unfinished, *failed, *replaced]


def named_runs(text, runs):
    names = [run["key"] for run in runs]
    return [f"{text}: {', '.join(names)}."] if names else []


def expected(evaluation):
    spec = evaluation["spec"]
    rows = [[n, f"`{s.id}`", needed(s), s.description, s.detector, order_text(s)] for n, s in enumerate(spec.steps, start=1)]
    rule = RUBRIC_RULE if spec.mode == "rubric" else SEQUENCE_RULE
    return rule + "\n\n" + table(["#", "id", "needed", "step", "proof", "order"], rows)


def order_text(step):
    parts = [f"after `{step.after_step}`" if step.after_step else "", f"before `{step.before_step}`" if step.before_step else ""]
    return " and ".join(part for part in parts if part) or "free"


def scenarios(evaluation):
    chosen = evaluation["scenarios"]
    files = ", ".join(f"`{path}`" for path in chosen.files) or "none"
    commands = ", ".join(f"`{command}`" for command in chosen.setup_commands) or "none"
    parts = [f"Task: {chosen.task}", f"Start files: {files}. Setup commands: {commands}. All 3 levels start from the same folder."]
    parts += [f"Level {s.level}, {s.level_name}: {s.description}\n\n{quote(s.prompt)}" for s in chosen.scenarios]
    return "\n\n".join(parts)


def results(evaluation):
    rows = [level_row(level, evaluation) for level in LEVELS.values()]
    levels = table(["level", "valid runs", "score", "range", "target loaded", "failed required steps"], rows)
    details = [run_details(run, evaluation["spec"]) for run in evaluation["runs"]]
    return "\n\n".join([levels, f"Overall (mean of the 3 levels): {overall_text(evaluation)}", *details])


def level_row(level, evaluation):
    runs = [run for run in evaluation["runs"] if run["level"] == level]
    valid = with_score(runs)
    values = valid_run_values(evaluation["scores"][level], valid, evaluation["spec"]) if valid else ["no valid run", "-", "-", "-"]
    return [level, f"{len(valid)} of {len(runs)}", *values]


def valid_run_values(score, valid, spec):
    failed = [f"{row[0]} ({row[1]})" for row in missed_steps(spec, valid)]
    return [marked_score(score, valid), score_range(valid), loaded_text(valid), ", ".join(failed) or "none"]


def level_text(level, evaluation):
    valid = [run for run in with_score(evaluation["runs"]) if run["level"] == level]
    return f"{percent(evaluation['scores'][level])}, target loaded {loaded_text(valid)}" if valid else "no valid run"


def loaded_text(valid):
    loaded, unknown = (sum(run["loaded"] is state for run in valid) for state in (True, None))
    if unknown == len(valid):
        return "unknown"
    return f"{loaded} of {len(valid)}" + (f", unknown for {unknown}" if unknown else "")


def score_range(valid):
    scores = [run["score"] for run in valid]
    return f"{percent(min(scores))} to {percent(max(scores))}"


def times_done(step, runs):
    return sum(row["detected"] or bool(row["withdrawn_for"]) for run in runs for row in run["results"] if row["step_id"] == step.id)


def run_details(run, spec):
    parts = [
        f"### Run {run['key']}: {run['state']}",
        f"Reason: {head_tail(run['reason'], 1200, 0)}" if run["reason"] else "",
        table(["step", "needed", "found", "event", "reason or quote"], result_rows(run, spec)) if run["results"] else "",
        "Start of the result:\n\n" + quote(head_tail(run["evidence"], 1500, 0)) if spec.mode == "rubric" and run["evidence"] else "",
        timeline(run) if run["events"] else "",
    ]
    return "\n\n".join(part for part in parts if part)


def timeline(run):
    labels = event_labels(run)
    rows = [timeline_row(n, event, labels.get(n, [])) for n, event in enumerate(run["events"])]
    return table(["#", "tool", "input", "output", "label"], rows)


def result_rows(run, spec):
    steps = {step.id: step for step in spec.steps}
    return [result_row(row, steps[row["step_id"]]) for row in run["results"]]


def result_row(row, step):
    text = f"{row['reason']} Quote: {row['quote']}" if row["quote"] else row["reason"]
    missed = "withdrawn" if row["withdrawn_for"] else "no"
    return [f"`{step.id}`", needed(step), "yes" if row["detected"] else missed,"-" if row["event"] is None else place_text(row["event"]), text or "-"]


def event_labels(run):
    counted = {(row["step_id"], tuple(row["event"])) for row in run["results"] if row["event"] is not None}
    places = sorted((tuple(place), step) for step, owned in run["labels"].items() for place in owned)
    labels = {}
    for place, step in places:
        labels.setdefault(place[0], []).append(f"{step} (counted)" if (step, place) in counted else step)
    return labels


def timeline_row(number, event, labels):
    return [number, event.tool or event.event, head_tail(event.input, 100, 0), head_tail(event.output, 50, 0), ", ".join(labels)]


def failures(evaluation):
    spec, valid = evaluation["spec"], with_score(evaluation["runs"])
    failed = [f"- Failed run {run['key']} ({run['state']}): {head_tail(run['reason'], 300, 0)}" for run in without_score(evaluation["runs"])]
    notes = [f"- Reading: {line}" for line in readings(evaluation)]
    return "\n".join([*failed, *notes, *missed_step_lines(spec, valid), *weak_step_lines(spec, runs_for_advice(evaluation))]).strip()


def missed_step_lines(spec, valid):
    missed = missed_steps(spec, valid)
    if missed:
        return ["", "Required steps that failed in 1 run or more:", "", table(["step", "failed in", "levels"], missed)]
    return ["", "No required step failed."] if valid and not causes(valid) else []


def missed_steps(spec, valid):
    failed = {step.id: [run["level"] for run in valid if not times_done(step, [run])] for step in spec.steps if step.required}
    return [[f"`{step_id}`", f"{len(levels)} of {len(valid)}", ", ".join(dict.fromkeys(levels))] for step_id, levels in failed.items() if levels]


def steps_met(spec, runs):
    valid = with_score(runs)
    return ", ".join(f"`{step.id}` {times_done(step, valid)} of {len(valid)}" for step in spec.steps if step.required)


def weak_step_lines(spec, valid):
    text = WEAK_RULES if spec.mode == "rubric" else HOOK_CANDIDATES
    weak = weak_steps(spec, valid)
    return ["", text, "", table(["step", "found in", "description"], weak)] if weak else []


def weak_steps(spec, valid):
    rates = [(step, times_done(step, valid) / len(valid)) for step in spec.steps if step.required and valid]
    return [[f"`{step.id}`", percent(rate), step.description] for step, rate in rates if rate < spec.threshold]


def readings(evaluation):
    valid = with_score(evaluation["runs"])
    not_loaded = NOT_LOADED[evaluation["kind"]]
    texts = {False: not_loaded, None: UNKNOWN_LOAD}
    keys = {state: [run["key"] for run in valid if run["loaded"] is state] for state in texts}
    return [*(texts[state].format(", ".join(keys[state])) for state in texts if keys[state]), *notes_on_the_score(evaluation), *low_level_reading(evaluation, valid)]


def notes_on_the_score(evaluation):
    return [*stand_in_limits(evaluation), *spec_limits(evaluation), *cause_lines(with_score(evaluation["runs"]))]


def stand_in_limits(evaluation):
    limited = limited_runs(with_score(evaluation["runs"]))
    return [LIMITED_RUN.format(run["key"], ", ".join(f"`{call}`" for call in run["unknown_calls"])) for run in limited]


def spec_limits(evaluation):
    valid = with_score(evaluation["runs"])
    pairs = Counter((row["step_id"], row["counted_for"]) for run in valid for row in run["results"] if row["counted_for"])
    return [SPEC_LIMIT.format(count, len(valid), step_id, owner) for (step_id, owner), count in pairs.items()]


def low_level_reading(evaluation, valid):
    low = [level for level in LOW_LEVEL_READINGS if is_low(evaluation["scores"][level])][:1]
    return [LOW_LEVEL_READINGS[level] for level in low if all(run["loaded"] and not is_limited(run) for run in valid if run["level"] == level)]


def is_low(value):
    return value is not None and value < LOW


def next_steps(evaluation):
    if evaluation["overall"] is None:
        return "- Repeat the failed runs with `--resume`."
    repeat = [REPEAT_RUNS.format(evaluation["folder"])] if fewest_runs(evaluation["runs"]) < RUNS_FOR_A_VERDICT else []
    correct_spec = [SPEC_STEP] if spec_limits(evaluation) else []
    return "\n".join([CHECK_LABELS, *correct_spec, *low_level_steps(evaluation), *repeat])


def low_level_steps(evaluation):
    low = {level for level, score in evaluation["scores"].items() if is_low(score)}
    loaded, useful = (levels_of(choose(evaluation)) for choose in (loaded_runs, runs_for_advice))
    limited = low & levels_of(limited_runs(with_score(evaluation["runs"])))
    not_loaded = ", ".join(level for level in LEVELS.values() if level in low - loaded)
    steps = ((NEEDS_COVERED_FILE.format(not_loaded), not_loaded), (LIMITED_STEP, limited), (CHANGE_TARGET, low & useful))
    return [step for step, is_useful in steps if is_useful]


def levels_of(runs):
    return {run["level"] for run in runs}
