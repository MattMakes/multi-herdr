import re
from dataclasses import dataclass

from ledger import FINISHED, GATE_PREFIX
from prompts import unnamed_question

SHORTEST_QUOTE = 20
NAMED_GATE_WAIT = "workflow_gate"
WORKER_ASKS = ("question", "blocked")
HAD_SETTLED = "the run had settled"
NOBODY_WAITED = "no task waited and the run settled without an answer"
ASKS_SOMEWHERE = re.compile(r"\?[*_`\"')\]]*(?:\s|$)")


def names_input(line: str, spec: dict) -> bool:
    asks = spec.get("asks", {})
    return "?" in line and any(
        is_written_as_input(line, key) or quotes_ask(line, asks.get(key, "")) for key in {*spec["answers"], *asks}
    )


def intake_lines(message: str) -> list:
    asking = (line for line in message.splitlines() if ASKS_SOMEWHERE.search(line))
    return [line for line in asking if not line.lstrip().startswith("|")]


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


def questions_in(message: str) -> list:
    found = (unnamed_question(line, []) for line in message.splitlines())
    return [question for question in found if question]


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
