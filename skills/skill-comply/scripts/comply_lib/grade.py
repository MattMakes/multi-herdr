import re
from dataclasses import dataclass, replace
from functools import partial
from itertools import accumulate, combinations

from comply_lib.text import ComplyError, parse_json, strip_fence
from comply_lib.text import require as require_that

ALSO_FITS = "also_fits"
PLACE = re.compile(r"\s*(\d{1,9})([a-z]?)\s*")
FILES_MARK = "\n<changed_files>\n"
NO_EVENT = (-1, 0)
PART_MARK = re.compile(r"</?(?:final_text|messages|changed_files)>")
SHORTEST_QUOTE = 8


class GradeError(ComplyError):
    pass


require = partial(require_that, error=GradeError)


@dataclass
class StepResult:
    step_id: str
    detected: bool
    reason: str = ""
    event: tuple | None = None
    quote: str = ""
    counted_for: str = ""
    withdrawn_for: str = ""


def place_text(place):
    event, part = place
    return f"{event}{chr(96 + part) if part else ''}"


def score(spec, results):
    return share_of_required(spec, {row.step_id for row in results if row.detected})


def score_with_withdrawn(spec, results):
    return share_of_required(spec, {row.step_id for row in results if row.detected or row.withdrawn_for})


def share_of_required(spec, done):
    required = {step.id for step in spec.steps if step.required}
    return len(required & done) / len(required)


def grade_sequence(spec, labels, owners):
    results = {}
    for step in spec.steps:
        results[step.id] = grade_step(step, labels, results, spec)
    withdraw_unsupported(spec, labels, results)
    marked = with_causes(spec, labels, results)
    return [with_owner(marked[step.id], owners.get(step.id), step.required) for step in spec.steps]


def with_causes(spec, labels, results):
    blocked = [step for step in spec.steps if has_earlier_step(step, labels, spec) and not results[step.after_step].detected]
    causes = {step.id: step.after_step for step in blocked if happened_after(earliest_event(step, labels, spec), step, labels)}
    return {step_id: replace(result, withdrawn_for=first_cause(step_id, causes)) for step_id, result in results.items()}


def earliest_event(step, labels, spec):
    before_steps = {other.id: other.before_step for other in spec.steps}
    is_swapped = before_steps[step.after_step] == step.id
    return NO_EVENT if is_swapped else min(labels.get(step.after_step, []), default=NO_EVENT)


def happened_after(earliest, step, labels):
    return any(event > earliest and not before_problem(step, event, labels) for event in labels.get(step.id, []))


def first_cause(step_id, causes):
    cause = causes.get(step_id, "")
    return first_cause(cause, causes) if cause in causes else cause


def with_owner(result, owner, lowers_score):
    return replace(result, reason=f"the action that proves it already counts for {owner}", counted_for=owner if lowers_score else "") if owner else result


def grade_step(step, labels, results, spec):
    problems = {event: order_problem(step, event, labels, results, spec) for event in sorted(labels.get(step.id, []))}
    passed = [event for event, problem in problems.items() if not problem]
    if passed:
        return StepResult(step.id, True, event=passed[0])
    return StepResult(step.id, False, next(reversed(problems.values()), "no event has this label"))


def order_problem(step, event, labels, results, spec):
    return after_problem(step, event, labels, results, spec) or before_problem(step, event, labels)


def after_problem(step, event, labels, results, spec):
    if not has_earlier_step(step, labels, spec):
        return ""
    known = known_events(step.after_step, labels, results)
    return missing_problem(step.after_step, known, results) or early_problem(step.after_step, known, event)


def missing_problem(other, known, results):
    has_failed = other in results and not results[other].detected
    if has_failed:
        return f"{other} must come first, and it failed"
    return "" if known else f"{other} must come first, and no event has that label"


def early_problem(other, known, event):
    latest = max(known)
    return "" if event > latest else f"event {place_text(event)} is not later than event {place_text(latest)} of {other}"


def before_problem(step, event, labels):
    known = labels.get(step.before_step, [])
    if known and event >= min(known):
        return f"event {place_text(event)} is not earlier than event {place_text(min(known))} of {step.before_step}"
    return ""


def known_events(step_id, labels, results):
    result = results.get(step_id)
    is_known = result is not None and result.detected
    return [result.event] if is_known else labels.get(step_id, [])


def has_earlier_step(step, labels, spec):
    return step.after_step is not None and not absent_and_optional(step.after_step, labels, spec)


def absent_and_optional(step_id, labels, spec):
    return not labels.get(step_id) and any(step.id == step_id and not step.required for step in spec.steps)


def withdraw_unsupported(spec, labels, results):
    limited = [step for step in spec.steps if has_earlier_step(step, labels, spec)]
    unsupported = [step for step in limited if results[step.id].detected and not results[step.after_step].detected]
    results.update({step.id: StepResult(step.id, False, f"withdrawn, because {step.after_step} failed") for step in unsupported})
    if unsupported:
        withdraw_unsupported(spec, labels, results)


def parse_labels(text, spec, event_count):
    answer = answer_map(text)
    also = answer.pop(ALSO_FITS, {})
    require(isinstance(also, dict), f"{ALSO_FITS} must be a map of step ids")
    read = partial(place_map, known={step.id for step in spec.steps}, event_count=event_count)
    labels = read(answer)
    refuse_shared_places(labels)
    return labels, action_owners(read(also), labels)


def place_map(answer, known, event_count):
    return {step_id: step_places(step_id, numbers, known, event_count) for step_id, numbers in answer.items()}


def action_owners(also, labels):
    without_action = {step_id: places for step_id, places in also.items() if not labels.get(step_id)}
    owners = {step_id: owner_of(places, labels) for step_id, places in without_action.items()}
    return {step_id: owner for step_id, owner in owners.items() if owner}


def owner_of(places, labels):
    owned = [(place, step_id) for step_id, own in labels.items() for place in own]
    return next((step_id for place, step_id in owned if any(overlap(place, other) for other in places)), "")


def step_places(step_id, numbers, known, event_count):
    require(step_id in known, f"unknown step {step_id!r}")
    require(isinstance(numbers, list), f"{step_id}: the value must be a list of event numbers")
    places = sorted({event_place(value, step_id) for value in numbers})
    outside = [str(event) for event, _ in places if not 0 <= event < event_count]
    require(not outside, f"{step_id}: event {''.join(outside[:1])} does not exist")
    return places


def refuse_shared_places(labels):
    owned = [(step_id, place) for step_id, places in labels.items() for place in places]
    pairs = [(one, other) for (step, one), (rival, other) in combinations(owned, 2) if step != rival]
    shared = "".join([str(other[0]) for one, other in pairs if overlap(one, other)][:1])
    require(not shared, f"event {shared} has 2 steps with no order between them; use letters, such as {shared}a and {shared}b")


def overlap(one, other):
    return one[0] == other[0] and (one[1] == other[1] or 0 in (one[1], other[1]))


def event_place(value, step_id):
    match = PLACE.fullmatch(value) if isinstance(value, str) else None
    if match:
        return int(match[1]), ord(match[2]) - 96 if match[2] else 0
    whole = isinstance(value, int) or (isinstance(value, float) and value.is_integer())
    require(whole and not isinstance(value, bool), f"{step_id}: {value!r} is not an event number")
    return int(value), 0


def parse_judgement(text, spec, evidence):
    rows = answer_map(text).get("rules")
    require(isinstance(rows, list) and all(isinstance(row, dict) for row in rows), "rules must be a list of maps")
    expected = [step.id for step in spec.steps]
    require(sorted(str(row.get("id")) for row in rows) == sorted(expected), f"rules must hold each rule 1 time: {', '.join(expected)}")
    by_id = {str(row["id"]): row for row in rows}
    return [judged_rule(step_id, by_id[step_id], Passages(evidence)) for step_id in expected]


def judged_rule(step_id, row, passages):
    require(isinstance(row.get("met"), bool), f"{step_id}: met must be true or false")
    reason, quote = str(row.get("reason") or ""), str(row.get("quote") or "")
    fault = passages.fault_of(quote) if row["met"] else ""
    if fault:
        return StepResult(step_id, False, f"not met, because {fault}. Judge: {reason}", quote=quote)
    return StepResult(step_id, row["met"], reason, quote=quote)


class Passages:
    def __init__(self, evidence):
        rows = evidence_rows(evidence)
        kept = [(line, is_new) for line, is_new, is_removed in rows if not is_removed]
        self.complete = Passage([(line, is_new) for line, is_new, _ in rows], "\n")
        self.marked = Passage([(squeeze(line), is_new) for line, is_new in kept if line.strip()], " ")
        self.plain = Passage([(squeeze(without_mark(line)), is_new) for line, is_new in kept if without_mark(line).strip()], " ")

    def fault_of(self, quote):
        plain = squeeze(re.sub(r"^\+", "", quote, flags=re.M))
        if len(plain) < SHORTEST_QUOTE:
            return f"the quote has fewer than {SHORTEST_QUOTE} characters"
        return "" if self.hold(quote, plain) else "the result does not hold the quote, or only unchanged lines hold it"

    def hold(self, quote, plain):
        names_removed_line = re.search(r"^-", quote, re.M)
        is_exact = self.complete.proves(with_removed(quote)) if names_removed_line else self.marked.proves(exactly(squeeze(quote)))
        return is_exact or self.plain.proves(exactly(plain))


class Passage:
    def __init__(self, rows, separator):
        self.text = separator.join(line for line, _ in rows)
        ends = list(accumulate(len(line) + 1 for line, _ in rows))
        self.new = [(end - len(line) - 1, end - 1) for (line, is_new), end in zip(rows, ends) if is_new]

    def proves(self, pattern):
        found = [match.span("quote") for match in re.finditer(pattern, self.text, re.M)]
        return any(start < last and first < end for start, end in found for first, last in self.new)


def evidence_rows(evidence):
    said, mark, diff = evidence.partition(FILES_MARK)
    rows = [(line, not PART_MARK.fullmatch(line), False) for line in said.split("\n")]
    changes = [(line, line.startswith(("+", "-")) and not line.startswith("--- "), line.startswith("-")) for line in diff.split("\n")]
    return [*rows, (mark.strip(), False, False), *changes]


def without_mark(line):
    return re.sub(r"^[+ ]", "", line)


def exactly(words):
    return f"(?P<quote>{re.escape(words)})"


def with_removed(quote):
    return rf"^(?:[^-\n].*)?(?P<quote>{r'\s+'.join(map(re.escape, quote.split()))})"


def squeeze(text):
    return " ".join(text.split())


def differ(one, other):
    return [row.detected for row in one] != [row.detected for row in other]


def majority(answers):
    return [chosen_answer(rows) for rows in zip(*answers)]


def chosen_answer(rows):
    votes = sum(row.detected for row in rows)
    is_met = votes * 2 > len(rows)
    chosen = next(row for row in rows if row.detected == is_met)
    is_split = 0 < votes < len(rows)
    return replace(chosen, reason=f"{max(votes, len(rows) - votes)} of {len(rows)} answers. {chosen.reason}") if is_split else chosen


def answer_map(text):
    data = parse_json(strip_fence(text), "the grader answer", GradeError)
    require(isinstance(data, dict), "the answer must be a JSON object")
    return data
