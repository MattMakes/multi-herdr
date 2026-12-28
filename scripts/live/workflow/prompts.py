import re
import time
from dataclasses import dataclass

PROMPT_LIMIT_SECS = 300.0
PROMPTS_PER_PHASE = 3
CLOSED_ITSELF = "closed by itself"
STILL_OPEN = "still open at the end"
TYPED_INTO = "typed into by the operator player"
QUESTION_END = re.compile(r"\?[*_`\"')\]]*[ \t]*$")


def is_named(line: str, asks: list) -> bool:
    return any(ask.lower() in line or line in ask.lower() for ask in asks)


def unnamed_question(text: str, asks: list) -> str:
    lines = [line.strip(" \t*_`>#-") for line in text.splitlines() if QUESTION_END.search(line)]
    return next((line for line in lines if not is_named(line.lower(), asks)), "")


@dataclass
class Prompt:
    command: str
    owner: dict
    since: float
    typed: bool = False

    def is_over(self, blocked: bool, now: str) -> bool:
        replaced = bool(now and self.command and now != self.command)
        return not blocked or replaced


class Prompts:
    def __init__(self):
        self.open = {}

    def add(self, pane: str, command: str, owner: dict) -> None:
        self.open[pane] = Prompt(command, owner, time.monotonic())

    def fresh(self, found: dict) -> list:
        return [pane for pane in found if pane not in self.open]

    def close(self, pane: str, how: str) -> dict:
        prompt = self.open.pop(pane)
        seconds = round(time.monotonic() - prompt.since)
        closed = TYPED_INTO if prompt.typed else how
        return {"pane": pane, **prompt.owner, "command": prompt.command, "seconds": seconds, "closed": closed}

    def ended(self, found: dict) -> list:
        gone = [pane for pane, prompt in self.open.items() if prompt.is_over(pane in found, found.get(pane))]
        return [self.close(pane, CLOSED_ITSELF) for pane in gone]

    def close_all(self) -> list:
        return [self.close(pane, STILL_OPEN) for pane in list(self.open)]

    def typed_into(self, pane: str) -> None:
        held = self.open.get(pane)
        if held:
            held.typed = True
