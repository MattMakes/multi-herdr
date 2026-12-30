import json
import re
from functools import partial
from pathlib import Path

from comply_lib.grade import FILES_MARK, GradeError, differ, majority
from comply_lib.scenarios import parse_scenarios
from comply_lib.spec import check_shortest_run, parse_spec
from comply_lib.text import ComplyError, catching, explaining, head_tail, parse_json, require, strip_fence

FOLDER = Path(__file__).resolve().parent.parent / "prompts"
EVIDENCE_LIMIT = (40_000, 20_000)
FILES_END = "\n</changed_files>"
PLACEHOLDER = re.compile(r"\{\{(\w+)\}\}")
SPEC_SOURCE = "the generated spec"
SCENARIO_SOURCE = "the generated scenarios"
TRIES = 3
GRADE_TRIES = 2
CALL_LIMIT = (700, 300)
MESSAGE_LIMIT = (8000, 4000)
MODE_RULES = {
    "auto": "First choose the mode. Use `sequence` when the text asks for actions that tool calls show. Use `rubric` when it asks for qualities of the result.",
    "sequence": 'Use the mode `sequence`: set "mode" to "sequence".',
    "rubric": 'Use the mode `rubric`: set "mode" to "rubric".',
}


def spec_prompt(target, text, mode):
    return fill("spec.md", kind=target.kind, name=target.name, source=target.main_file.name, target=text, mode_rule=MODE_RULES[mode], stand_ins=stand_ins())


def scenario_prompt(target, text, spec):
    steps = "\n".join(f"- `{s.id}` ({needed(s)}): {s.description}" for s in spec.steps)
    return fill("scenarios.md", kind=target.kind, name=target.name, target=text, steps=steps, file_limit=file_limit(target), stand_ins=stand_ins())


def stand_ins():
    return fill("stand_ins.md").strip()


def file_limit(target):
    patterns = ", ".join(f"`{pattern}`" for pattern in target.paths or ())
    rule = f" The rule applies only to files that match {patterns}. The task makes the agent read or change such a file, and `files` holds 1 or more of them."
    return rule if patterns else ""


def label_prompt(spec, events, evidence):
    files = head_tail(evidence.partition(FILES_MARK)[2], *EVIDENCE_LIMIT).removesuffix(FILES_END)
    return fill("label.md", steps=detectors(spec), events="\n".join(event_line(n, event) for n, event in enumerate(events)), files=files)


def judge_prompt(spec, request, evidence, start_files):
    return fill("judge.md", steps=detectors(spec), request=request, result=evidence, start_files=start_files or "(none)")


def evidence_of(session, box):
    said = [event.input for event in session.events if event.event == "message"]
    earlier = said[:-1] if said[-1:] == [session.final_text] else said
    parts = {"final_text": session.final_text, "messages": "\n\n".join(earlier), "changed_files": changed_files(box)}
    return "\n\n".join(f"<{name}>\n{text}\n</{name}>" for name, text in parts.items())


def changed_files(box):
    reading = catching(ComplyError)
    changes = reading(box.changes)()
    return changes if reading.error is None else f"(the changes could not be read: {reading.error})"


def detectors(spec):
    return "\n".join(f"- `{s.id}`: {s.description}. Proof: {s.detector}" for s in spec.steps)


def event_line(number, event):
    limit = MESSAGE_LIMIT if event.event == "message" else CALL_LIMIT
    row = {"number": number, "kind": event.event, "tool": event.tool, "input": head_tail(event.input, *limit), "output": head_tail(event.output, 400, 800)}
    return json.dumps(row, ensure_ascii=False)


def needed(step):
    return "required" if step.required else "optional"


def fill(file_name, /, **values):
    text = (FOLDER / file_name).read_text(encoding="utf-8")
    return PLACEHOLDER.sub(partial(placeholder_value, values), text)


def placeholder_value(values, match):
    return values[match[1]]


def ask_spec(ask, prompt):
    return ask_until_valid(ask, prompt, read_spec, TRIES)


def read_spec(answer):
    data = parse_json(strip_fence(answer), SPEC_SOURCE)
    spec = parse_spec(data, SPEC_SOURCE)
    require(not spec.domains, f"{SPEC_SOURCE}: leave domains out. Only a person opens a domain")
    if spec.mode == "sequence":
        explaining(ComplyError, SPEC_SOURCE)(check_shortest_run)(spec, data.get("shortest_run"))
    return spec


def ask_scenarios(ask, prompt, target_name):
    return ask_until_valid(ask, prompt, partial(read_scenarios, target_name), TRIES)


def read_scenarios(target_name, answer):
    return parse_scenarios(parse_json(strip_fence(answer), SCENARIO_SOURCE), target_name, SCENARIO_SOURCE)


def ask_judges(ask, prompt, parse):
    answers = [ask_grade(ask, prompt, parse) for _ in range(2)]
    decisive = [ask_grade(ask, prompt, parse)] if differ(*answers) else []
    return majority(answers + decisive)


def ask_grade(ask, prompt, parse):
    explained = explaining(GradeError, f"no valid grade after {GRADE_TRIES} answers", error=GradeError)
    return explained(ask_until_valid)(ask, prompt, parse, GRADE_TRIES)


def ask_until_valid(ask, prompt, parse, tries, refusal=""):
    answer = ask(prompt + refusal)
    with catching(ComplyError if tries > 1 else ()) as refused:
        return parse(answer)
    return ask_until_valid(ask, prompt, parse, tries - 1, correction(refused.error, answer))


def correction(refusal, answer):
    return f"\n\nYour last answer was refused: {refusal}\n\nCorrect it and answer again with the complete JSON document. Your last answer:\n\n{answer}"
