import json
import re
from dataclasses import asdict, dataclass, field, replace

from comply_lib.text import json_object, read_text, redact, require, write_new

TIMESTAMP = re.compile(r"T\d+")
TEXT_FIELDS = ("timestamp", "event", "tool", "session")


@dataclass
class Event:
    timestamp: str
    event: str
    tool: str
    session: str
    input: str = ""
    output: str = ""


@dataclass
class Session:
    events: list = field(default_factory=list)
    skills: list = field(default_factory=list)
    agents: list = field(default_factory=list)
    model: str = ""
    final_text: str = ""
    terminal_reason: str | None = None
    is_error: bool = False
    is_sandboxed: bool = False
    result: dict = field(default_factory=dict)
    loaded_files: tuple | None = None


def read_stream(stream, home=None):
    reader = StreamReader(home)
    for line in stream.split("\n"):
        reader.read(json_object(line))
    return reader.session


class StreamReader:
    def __init__(self, home):
        self.home, self.session, self.open_calls = home, Session(), {}

    def read(self, message):
        kind = str(message.get("type"))
        read = self.MESSAGE_READERS.get(kind)
        if read:
            read(self, message)

    def read_start(self, message):
        is_start = message.get("subtype") == "init"
        facts = start_facts(message) if is_start else {}
        self.session = replace(self.session, **facts)

    def read_result(self, message):
        self.session.result = message
        self.session.final_text = redact(message.get("result") or "", self.home)
        self.session.terminal_reason = message.get("terminal_reason") or message.get("subtype") or ""
        self.session.is_error = bool(message.get("is_error"))

    def read_blocks(self, message):
        readers = self.BLOCK_READERS[message["type"]]
        blocks = [block for block in content_blocks(message) if str(block.get("type")) in readers]
        for block in blocks:
            readers[block["type"]](self, block, message.get("session_id") or "")

    def add_call(self, block, session_id):
        value = json.dumps(redact(block.get("input") or {}, self.home), ensure_ascii=False)
        call = Event(self.next_timestamp(), "tool_complete", block.get("name") or "", session_id, value)
        self.open_calls[block.get("id")] = call
        self.session.events.append(call)

    def add_message(self, block, session_id):
        text = block.get("text", "")
        message = Event(self.next_timestamp(), "message", "", session_id, redact(text, self.home))
        if text.strip():
            self.session.events.append(message)

    def add_output(self, block, _session_id):
        call = self.open_calls.get(block.get("tool_use_id"))
        output = redact(result_text(block.get("content")), self.home)
        if call:
            call.output = output

    def next_timestamp(self):
        return f"T{len(self.session.events):04d}"

    MESSAGE_READERS = {"system": read_start, "result": read_result, "assistant": read_blocks, "user": read_blocks}
    BLOCK_READERS = {"assistant": {"tool_use": add_call, "text": add_message}, "user": {"tool_result": add_output}}


def start_facts(message):
    return {
        "skills": message.get("skills") or [], "agents": message.get("agents") or [], "model": message.get("model") or "",
        "is_sandboxed": message.get("sandbox_enabled") is True,
    }


def content_blocks(message):
    content = (message.get("message") or {}).get("content")
    return [block for block in content if isinstance(block, dict)] if isinstance(content, list) else []


def result_text(content):
    parts = content if isinstance(content, list) else []
    texts = [part.get("text", f"[{part.get('type')}]") for part in parts if isinstance(part, dict)]
    return content if isinstance(content, str) else "\n".join(texts)


def save_trace(path, events):
    write_new(path, "".join(json.dumps(asdict(event), ensure_ascii=False) + "\n" for event in events))


def load_trace(path):
    lines = enumerate(read_text(path).split("\n"), start=1)
    events = [parse_event(line, f"{path}: line {number}") for number, line in lines if line.strip()]
    return sorted(events, key=event_number)


def event_number(event):
    return int(event.timestamp[1:])


def parse_event(line, place):
    row = json_object(line)
    require(row, f"{place}: not a JSON object")
    faulty = [key for key in TEXT_FIELDS if not isinstance(row.get(key), str)]
    require(not faulty, f"{place}: {''.join(faulty[:1])} must be text")
    require(TIMESTAMP.fullmatch(row["timestamp"]), f"{place}: timestamp must be T and a number, such as T0001")
    return Event(row["timestamp"], row["event"], row["tool"], row["session"], row.get("input", ""), row.get("output", ""))
