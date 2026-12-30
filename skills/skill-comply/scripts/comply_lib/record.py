import re
from dataclasses import dataclass, replace
from fractions import Fraction

from comply_lib.text import explaining, read_text, write_new

FILE_NAME = re.compile(r"ER-(\d{3,})\.md")
LEVEL_KEYS = ("supportive", "neutral", "competing", "overall")
SETTING_LINES = ("Spec digest", "Scenarios digest", "Grader model", "Grading method", "Tools", "Turn cap", "Time limit", "Fixtures digest", "Containment", "Simulation digest", "Workflow answers", "Skills beside the target", "Claude Code version", "Grader model id")
RUNS_LINE, RANGE_LINE, STEPS_LINE = "Fewest valid runs of a level", "Range of the overall score", "Required steps met"
UNLOADED_LINE, LIMITED_LINE = "Levels with no load", "Limited runs"
STEP_COUNT = re.compile(r"`([^`]+)` (\d+) of (\d+)")
SAME_BELOW = 0.05
STEP_NOISE = Fraction(1, 3)
RUNS_FOR_A_VERDICT = 3


@dataclass(frozen=True)
class Measured:
    skill_digest: str
    model: str
    overall: float
    settings: dict
    runs: int
    spread: float
    steps: dict
    levels: dict
    unloaded: tuple
    limited: int


@dataclass(frozen=True)
class Record(Measured):
    er: str
    kind: str
    verdict: str


@dataclass(frozen=True)
class Comparison:
    kind: str
    previous: str | None
    delta: float | None
    verdict: str
    note: str
    direction_only: bool = False

    @property
    def label(self):
        return f"{self.verdict}, direction only" if self.direction_only else self.verdict


EARLIER_REFERENCE = " The delta covers each change after {}. A newer record has this same content, a change that regressed, or too few runs."
FIRST = "This is the first record. Later records compare with it."
DIRECTION = " A verdict needs 3 valid runs of each level in both records. The fewest here: {}."
STEPS = " Steps, there and here: {}. A step is better or worse when it moved by more than 1 third of its runs, which is its noise."
NO_LOAD = " This is no verdict: the score moved with no load of the target at {} {}, so the target is not the cause there."
LIMITED = " This is no verdict: the stand-in or the spec limited runs. Limited runs, there and here: {} and {}."
UNCHANGED = "The difference of {:+.3f} from {} is noise, because the content and the settings are the same."
CHANGED = f"The overall score changed by {{:+.3f}} from {{}}. The range is {{:.3f}} there and {{:.3f}} here. A change counts from {SAME_BELOW}, when it is larger than both ranges."


def load_records(folder):
    if not folder.is_dir():
        return []
    numbered = [(int(match[1]), path) for path in folder.iterdir() if (match := FILE_NAME.fullmatch(path.name))]
    return [load_record(path) for _, path in sorted(numbered)]


def load_record(path):
    text = read_text(path)
    read = explaining((KeyError, ValueError), f"{path}: not a valid evaluation record")(build_record)
    return read(path.stem, front_matter_values(text), context_values(text))


def front_matter_values(text):
    block = re.match(r"---\n(.*?)\n---\n", text, re.S)
    return dict(re.findall(r"^ *(\w+): *(.*)$", block[1], re.M)) if block else {}


def context_values(text):
    context = text.partition("\n## Context\n")[2].partition("\n## ")[0]
    return dict(re.findall(r"^- ([A-Z][\w ]+): (.*)$", context, re.M))


def build_record(er, fields, context):
    levels = {level: float(fields[level]) for level in LEVEL_KEYS[:-1]}
    return Record(fields["skill_digest"], fields["model"], float(fields["overall"]), levels=levels, **context_facts(context), er=er, kind=fields["kind"], verdict=fields["verdict"])


def context_facts(context):
    unloaded = context.get(UNLOADED_LINE, "").split(", ")
    return {
        "settings": {key: context[key] for key in SETTING_LINES if key in context}, "steps": step_counts(context.get(STEPS_LINE, "")),
        "runs": int(context.get(RUNS_LINE, 0)), "spread": float(context.get(RANGE_LINE, 0)),
        "unloaded": tuple(level for level in LEVEL_KEYS if level in unloaded), "limited": int(context.get(LIMITED_LINE, 0)),
    }


def next_id(records):
    return f"ER-{int(records[-1].er[3:]) + 1 if records else 1:03d}"


def compare(records, current):
    if not records:
        return with_direction(Comparison("baseline", None, None, "baseline", FIRST), current)
    previous = reference(records, current)
    changed = changed_settings(previous, current)
    result = new_baseline(previous, current, changed) if changed else judged(previous, current)
    return result if previous is records[-1] else replace(result, note=result.note + EARLIER_REFERENCE.format(previous.er))


def with_direction(result, *compared):
    if not any(map(has_few_runs, compared)):
        return result
    note = result.note + DIRECTION.format(" and ".join(str(one.runs) for one in compared))
    return replace(result, verdict="baseline" if result.delta is None else "same", note=note, direction_only=True)


def new_baseline(previous, current, changed):
    note = f"The delta is null, because this run and {previous.er} differ in: {', '.join(changed)}. This record is a new baseline."
    return with_direction(Comparison(kind_of(previous, current), previous.er, None, "baseline", note), current)


def judged(previous, current):
    kind, delta = kind_of(previous, current), round(current.overall - previous.overall, 3)
    verdict = "same" if kind == "recheck" else verdict_of(delta, max(previous.spread, current.spread))
    note = (UNCHANGED if kind == "recheck" else CHANGED).format(delta, previous.er, previous.spread, current.spread)
    return with_direction(with_doubts(Comparison(kind, previous.er, delta, verdict, note), previous, current), previous, current)


def with_doubts(result, previous, current):
    doubt = "" if result.verdict == "same" else load_doubt(previous, current, result.verdict) + limit_doubt(previous, current)
    note = result.note + doubt + step_note(previous, current, doubt)
    return replace(result, verdict="same" if doubt else result.verdict, note=note, direction_only=bool(doubt))


def load_doubt(previous, current, verdict):
    better, worse, place = (current, previous, "here") if verdict == "improved" else (previous, current, "there")
    unloaded = [level for level in better.unloaded if better.levels[level] > worse.levels[level]]
    return NO_LOAD.format(", ".join(unloaded), place) if unloaded else ""


def limit_doubt(previous, current):
    return LIMITED.format(previous.limited, current.limited) if previous.limited or current.limited else ""


def step_counts(text):
    return {step: (int(met), int(runs)) for step, met, runs in STEP_COUNT.findall(text)}


def step_note(previous, current, doubt):
    has_verdict = not doubt and kind_of(previous, current) == "change" and not any(map(has_few_runs, (previous, current)))
    moves = [step_move(step, previous.steps[step], count, has_verdict) for step, count in current.steps.items() if step in previous.steps]
    return STEPS.format(", ".join(moves)) if moves else ""


def step_move(step, before, after, has_verdict):
    change = Fraction(*after) - Fraction(*before)
    verdict = f" ({'better' if change > 0 else 'worse'})" if has_verdict and abs(change) > STEP_NOISE else ""
    return f"`{step}` {before[0]} of {before[1]} to {after[0]} of {after[1]}{verdict}"


def kind_of(previous, current):
    return "recheck" if previous.skill_digest == current.skill_digest else "change"


def verdict_of(delta, noise):
    direction = "improved" if delta > 0 else "regressed"
    return direction if abs(delta) >= SAME_BELOW and abs(delta) > noise else "same"


def has_few_runs(measured):
    return measured.runs < RUNS_FOR_A_VERDICT


def reference(records, current):
    earlier = before_the_change(records, current.skill_digest)
    same_settings = [record for record in earlier if not changed_settings(record, current)]
    complete = [record for record in same_settings if not has_few_runs(record)]
    return records[-1] if changed_settings(earlier[-1], current) else (complete or same_settings)[-1]


def before_the_change(records, digest):
    others = [number for number, record in enumerate(records, start=1) if record.skill_digest != digest]
    last_verdicts = {record.skill_digest: record.verdict for record in records if record.kind == "change" and not has_few_runs(record)}
    kept = [record for record in records[:max(others, default=0)] if last_verdicts.get(record.skill_digest) != "regressed"]
    return kept or records


def changed_settings(previous, current):
    changed = [key for key, value in current.settings.items() if previous.settings.get(key) != value]
    return changed if previous.model == current.model else [*changed, "model"]


def front_matter(fields):
    lines = [front_matter_line(key, value) for key, value in fields.items()]
    return "\n".join(["---", *lines, "---", "", ""])


def front_matter_line(key, value):
    text = "null" if value is None else value
    return scores_line(value) if key == "scores" else f"{key}: {text}"


def scores_line(scores):
    return "\n".join(["scores:", *(f"  {name}: {scores[name]}" for name in LEVEL_KEYS)])


def write_record(folder, fields, body):
    path = folder / f"{fields['er']}.md"
    write_new(path, front_matter(fields) + body)
    return path


def table(headers, rows):
    lines = [headers, ["---"] * len(headers), *rows]
    return "\n".join("| " + " | ".join(cell(value) for value in line) + " |" for line in lines)


def cell(value):
    return " ".join(str(value).split()).replace("|", "\\|")


def quote(text):
    return "\n".join(f"> {line}".rstrip() for line in text.splitlines())


def percent(value):
    return f"{value * 100:.0f}%"
