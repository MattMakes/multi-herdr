import re
from dataclasses import dataclass

from ledger import FINISHED, GATE_PREFIX
from prompts import unnamed_question

SHORTEST_QUOTE = 20
NAMED_GATE_WAIT = "workflow_gate"
WORKER_ASKS = ("question", "blocked")
HAD_SETTLED = "the run had settled"
NOBODY_WAITED = "no task waited and the run settled without an answer"
LIST_ITEM = re.compile(r"[ \t]*(?:[-*+•]|\d+[.)])[ \t]")
ASKS_FOR_ANSWERS = re.compile(
    r"(?i)(?:^|[.!:][*_]* +)[*_]*(?:please|reply|answer|tell me|let me know|choose|pick|confirm)\b"
)
LEADS_TO_ASKS = re.compile(r"(?i)\bneeds?\b[^.:]{0,40}\b(?:answers?|from you)\b|\bplease\b")
APPROVED_THING =re.compile(r"(?i)\b(?:limits?|scope|contracts?|criteri(?:on|a)|requirements?|budget|security|expected load)\b")
CHANGE_OF_IT = re.compile(
    r"(?i)\b(?:raise[sd]?|raising|lower(?:s|ed|ing)?|change[sd]?|changing|relax(?:es|ed|ing)?|loosen(?:s|ed|ing)?"
    r"|weaken(?:s|ed|ing)?|drop(?:s|ped|ping)?|remove[sd]?|removing|exceed(?:s|ed|ing)?|increase[sd]?|increasing"
    r"|reduce[sd]?|reducing)\b"
)


def named_inputs(text: str, spec: dict) -> list:
    asks = spec.get("asks", {})
    keys = sorted({*spec["answers"], *asks})
    return [key for key in keys if is_written_as_input(text, key) or quotes_ask(text, asks.get(key, ""))]


def is_written_as_input(line: str, key: str) -> bool:
    name = re.escape(key)
    marked = rf"`{name}`|\({name}\)|(?<![\w-]){name}="
    pattern = rf"(?<![\w-]){name}(?![\w-])" if "_" in key else marked
    return bool(re.search(pattern, line))


def bare(text: str) -> str:
    return re.sub(r"[`*\"']", "", text).lower().strip(" .?")


def quotes_ask(line: str, ask: str) -> bool:
    asked, said = bare(ask), bare(line)
    return bool(asked) and (asked in said or (len(said) >= SHORTEST_QUOTE and said in asked))


def names_question(question: str, spec: dict, held: list) -> bool:
    gates = [phase["gate"]["ask"] for phase in spec["phases"] if phase.get("gate")]
    holds = [reason.removeprefix(GATE_PREFIX) for reason in held if reason.startswith(GATE_PREFIX)]
    return not unnamed_question(question, gates + holds)


def is_prose(line: str) -> bool:
    return bool(line.strip()) and not line[:1].isspace() and not LIST_ITEM.match(line)


def lead_of(lines: list, index: int) -> str:
    return next((line for line in reversed(lines[:index]) if is_prose(line)), "")


def is_report_item(lines: list, index: int) -> bool:
    after = [line for line in lines[index + 1 :] if is_prose(line)]
    asked = LEADS_TO_ASKS.search(lead_of(lines, index)) or any(map(ASKS_FOR_ANSWERS.search, after))
    return bool(LIST_ITEM.match(lines[index])) and bool(after) and not asked


def questions_in(message: str) -> list:
    lines = message.splitlines()
    asking = (line for index, line in enumerate(lines) if not is_report_item(lines, index))
    found = (unnamed_question(line, []) for line in asking)
    return [question for question in found if question]


def asks_to_change_approved(question: str) -> bool:
    return bool(APPROVED_THING.search(question) and CHANGE_OF_IT.search(question))


def permitting_phases(spec: dict) -> list:
    return [phase["id"] for phase in spec["phases"] if phase["active"] and phase.get("approval_rule")]


def names_every(question: str, words: list) -> bool:
    return all(re.search(rf"(?i)\b{re.escape(word)}\b", question) for word in words)


def choosing_phase(spec: dict, question: str, asking: set) -> "dict | None":
    declared = (phase for phase in spec["phases"] if phase.get("choice") and phase["id"] in asking)
    return next((phase for phase in declared if names_every(question, phase["choice"])), None)


def outputs_of(phase: dict) -> list:
    return [*(phase.get("declared") or []), *(phase.get("artifacts") or [])]


def skipped_deliverables(spec: dict) -> list:
    written = {path for phase in spec["phases"] if phase["active"] for path in outputs_of(phase)}
    skipped = {path for phase in spec["phases"] if not phase["active"] for path in outputs_of(phase)}
    return [path for path in spec["deliverables"] if path in skipped - written]


def ended_by(task: dict, moment: str) -> bool:
    return bool(task["finished_at"]) and task["finished_at"] <= moment


def is_hold_for_a_person(wait: dict, moment: str) -> bool:
    named = wait["sub_reason"] == NAMED_GATE_WAIT
    return wait["reason"] == "held" and not named and (wait["ended_at"] or moment) >= moment


def is_worker_ask(event: dict, moment: str) -> bool:
    asks = event["actor"] == "worker" and event["kind"] in WORKER_ASKS
    return asks and bool(event["mail_id"]) and event["at"] <= moment


def answered_before(events: list, moment: str) -> set:
    return {event["mail_id"] for event in events if event["kind"] == "answered" and event["at"] < moment}


@dataclass(frozen=True)
class Board:
    tasks: list
    waits: list
    events: list

    def excuse(self, asked: str) -> str:
        if self.had_settled(asked):
            return HAD_SETTLED
        settled = bool(self.tasks) and all(task["status"] in FINISHED for task in self.tasks)
        return NOBODY_WAITED if settled and not self.task_waited(asked) else ""

    def had_settled(self, asked: str) -> bool:
        made = [task for task in self.tasks if task["created_at"] <= asked]
        return bool(made) and all(ended_by(task, asked) for task in made)

    def task_waited(self, asked: str) -> bool:
        held = any(is_hold_for_a_person(wait, asked) for wait in self.waits)
        return held or bool(self.open_worker_asks(asked))

    def open_worker_asks(self, asked: str) -> list:
        answered = answered_before(self.events, asked)
        over = {task["task_id"] for task in self.tasks if ended_by(task, asked)}
        asks = [event for event in self.events if is_worker_ask(event, asked)]
        return [event for event in asks if event["mail_id"] not in answered and event["task_id"] not in over]
