import time
from datetime import datetime, timezone

from ledger import GATE_PREFIX, moment
from player import ACCEPT_DEMO, REFUSE_DEMO, Memory, Player, named_files, operator_log, phase_of, reply_for
from prompts import Prompt

UNNAMED_QUESTION = "unnamed-question"
QUESTION_KINDS = (UNNAMED_QUESTION, "gate-question")
LIMITED_REPLIES = ("answers", "codex")
PROMPT_KINDS = ("blocked", "prompt")
DEMO_REPLIES = {ACCEPT_DEMO, REFUSE_DEMO}
LOGGED_ONCE = {
    "demo": ("demo", "task"),
    "file": ("files", "phase"),
    "env": ("env", "worker"),
    "long-wait": ("long-wait", "command"),
}


def recall(player: Player) -> None:
    log = operator_log(player.run)
    replies = [entry for entry in log if entry["kind"] in LIMITED_REPLIES]
    done = gates_in_log(player, log) | others_in_log(log)
    player.memory = Memory(replies=len(replies), done=done, asked=last_text(log, QUESTION_KINDS))
    recall_last_turn(player, log)
    recall_unlogged_replies(player)
    player.prompts.open.update(open_prompts(player, log))


def gates_in_log(player: Player, log: list) -> set:
    ids = {task["name"]: task["task_id"] for task in player.ledger.tasks()}
    answered = [entry for entry in log if entry["kind"] == "gate"]
    return {("gate", ids[entry["task"]], GATE_PREFIX + entry["question"]) for entry in answered}


def others_in_log(log: list) -> set:
    known = [(entry, *LOGGED_ONCE[entry["kind"]]) for entry in log if entry["kind"] in LOGGED_ONCE]
    return {(name, entry[field]) for entry, name, field in known}


def last_text(log: list, kinds: tuple) -> str:
    return next((entry["text"] for entry in reversed(log) if entry["kind"] in kinds), "")


def recall_last_turn(player: Player, log: list) -> None:
    turn = player.idle()
    since = entries_after_last_message(player, log) if turn else []
    heard = any(entry["kind"] in QUESTION_KINDS or entry.get("delivered") is False for entry in since)
    player.memory.seen_turn = turn[0] if heard else None
    player.memory.awaited = last_text(since, (UNNAMED_QUESTION,))


def entries_after_last_message(player: Player, log: list) -> list:
    last = player.host.transcript().messages()[-1]
    ended = moment(last["timestamp"]).replace(microsecond=0)
    return [entry for entry in log if moment(entry["time"]) >= ended]


def recall_unlogged_replies(player: Player) -> None:
    demos = [gate for gate in player.ledger.open_default_gates() if is_demo_answered(player, gate)]
    player.memory.done |= {("demo", gate["task_id"]) for gate in demos}
    held = player.fresh_gates(player.ledger.held_gates())
    replies = [(task, typed_reply(player, task)) for task in held]
    for task, reply in [found for found in replies if found[1]]:
        book_gate_reply(player, task, reply)


def is_demo_answered(player: Player, gate: dict) -> bool:
    return bool(DEMO_REPLIES & set(typed_since(player, gate["ready_at"])))


def typed_reply(player: Player, task: dict) -> str:
    asked = player.ledger.asked_at(f"QUESTION: {task['name']} waits at an operator gate:")
    typed = typed_since(player, asked) if asked else []
    return next((text for text in typed if answers_gate(player, task, text)), "")


def typed_since(player: Player, since: str) -> list:
    typed = [entry for entry in player.host.transcript().messages() if entry["type"] == "user"]
    later = [entry for entry in typed if moment(entry["timestamp"]) > moment(since)]
    return [text_of(entry["message"].get("content")) for entry in later]


def text_of(content) -> str:
    blocks = [{"text": content}] if isinstance(content, str) else content or []
    return "\n".join(block.get("text", "") for block in blocks).strip()


def answers_gate(player: Player, task: dict, text: str) -> bool:
    reply = reply_for(player.script.operator, phase_of(task))
    return text == reply or text.startswith(f"Answer to the gate of {task['name']} (")


def book_gate_reply(player: Player, task: dict, text: str) -> None:
    player.memory.once("gate", task["task_id"], task["held_reason"])
    question = task["held_reason"].removeprefix(GATE_PREFIX)
    files = named_files(player.script.spec, question)
    asked = {"task": task["name"], "phase": phase_of(task), "question": question, "files": files}
    player.log("gate", text=text, delivered=True, **asked)


def open_prompts(player: Player, log: list) -> dict:
    last = {entry["pane"]: entry for entry in log if entry["kind"] in PROMPT_KINDS}
    blocked = {pane: entry for pane, entry in last.items() if entry["kind"] == "blocked"}
    return {pane: open_prompt(player, pane, entry) for pane, entry in blocked.items()}


def open_prompt(player: Player, pane: str, entry: dict) -> Prompt:
    waited = datetime.now(timezone.utc) - moment(entry["time"])
    return Prompt(entry["command"], player.owner_of(pane), time.monotonic() - waited.total_seconds())
