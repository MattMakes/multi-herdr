import json
import tempfile
import threading
import time
from contextlib import ContextDecorator
from dataclasses import dataclass, replace

from comply_lib import sandbox
from comply_lib.containment import settings_text
from comply_lib.options import tool_names
from comply_lib.process import Agent
from comply_lib.session_file import closed_to_the_subject, take_loaded_files
from comply_lib.text import ComplyError, append_text, catching, head_tail, json_object, read_text, redact, require
from comply_lib.trace import read_stream

ONLY_GIVEN_SERVERS = "--strict-mcp-config"
ISOLATION = (ONLY_GIVEN_SERVERS, "--no-session-persistence")
ANSWER_ONLY = "You answer with 1 JSON document and no other text."
WAIT_ENDED = f"the answer counts, and the script ended the wait for background work after {sandbox.WAIT_SECONDS} seconds at most"
TOKEN_KEYS = {
    "input": "inputTokens", "output": "outputTokens", "cache_read": "cacheReadInputTokens",
    "cache_write": "cacheCreationInputTokens", "cost_usd": "costUSD",
}


class ModelError(ComplyError):
    pass


class OneAtATime(ContextDecorator):
    def __init__(self):
        self.lock = threading.Lock()

    def __enter__(self):
        self.lock.acquire()

    def __exit__(self, *_error):
        self.lock.release()


class Usage:
    one_at_a_time = OneAtATime()

    def __init__(self):
        self.began = time.monotonic()
        self.calls = []
        self.earlier = []
        self.path = None

    @one_at_a_time
    def add(self, purpose, result):
        call = {"purpose": purpose, **used_tokens(result)}
        self.calls.append(call)
        if self.path:
            append_text(self.path, call_lines([call]))

    @one_at_a_time
    def keep_in(self, folder):
        self.path = folder / "usage.jsonl"
        lines = read_text(self.path).splitlines() if self.path.exists() else []
        self.earlier = [row for line in lines if (row := json_object(line))]
        append_text(self.path, call_lines(self.calls))

    @property
    def all_calls(self):
        return self.earlier + self.calls

    @property
    def seconds(self):
        return time.monotonic() - self.began


def call_lines(calls):
    return "".join(json.dumps(call) + "\n" for call in calls)


def used_tokens(result):
    models = list((result.get("modelUsage") or {}).values())
    sums = {name: sum(model.get(key, 0) for model in models) for name, key in TOKEN_KEYS.items()}
    return {**sums, "is_known": bool(models)}


class GraderUsage:
    def __init__(self, usage):
        self.usage, self.models = usage, set()

    def add(self, purpose, result):
        self.usage.add(purpose, result)
        self.models |= main_model(result)


def main_model(result):
    models = result.get("modelUsage") or {}
    ranked = sorted((used.get("outputTokens", 0), name) for name, used in models.items())
    return {name for _, name in ranked[-1:]}


@dataclass
class SubjectRun:
    state: str
    reason: str
    seconds: float
    session: object


class Claude:
    one_at_a_time = OneAtATime()

    def __init__(self, program):
        self.program = program
        self.running = set()
        self.is_stopped = False

    def ask(self, prompt, model, timeout, purpose, usage):
        done = self.start_in_empty_folder(question_command(self.program, model), prompt, timeout)
        result = json_object(done.stdout)
        usage.add(purpose, result)
        require(not done.timed_out, f"the {purpose} call used its limit of {timeout} seconds; raise --gen-timeout", ModelError)
        answer = "" if done.has_failed or result.get("is_error") else result.get("result") or ""
        require(answer.strip(), f"the {purpose} call failed: {both_ends(done)}", ModelError)
        return answer

    def run_subject(self, prompt, box, options, usage, keeps_session=False):
        done = self.start(subject_command(self.program, box, options, keeps_session), prompt, box.work, box.env, options.timeout)
        done = without_path(done, str(box.root))
        session = replace(read_stream(done.stdout), loaded_files=take_loaded_files(box.work))
        usage.add("subject", session.result)
        state, reason = end_state(done, session, options.timeout)
        return SubjectRun(state, reason, done.seconds, session)

    def start_in_empty_folder(self, command, prompt, timeout):
        env = sandbox.host_environment()
        empty_folder = tempfile.TemporaryDirectory(prefix="skill-comply-ask-")
        with empty_folder as folder:
            return self.start(command, prompt, folder, env, timeout)

    def start(self, command, prompt, folder, env, timeout):
        require(not self.is_stopped, "all model runs were stopped", ModelError)
        content = prompt.encode("utf-8", "backslashreplace")
        agent = Agent(command, folder, env, content)
        self.keep(agent)
        try:
            done = agent.run(0 if self.is_stopped else timeout, sandbox.WAIT_SECONDS)
        finally:
            self.forget(agent)
        return done

    @one_at_a_time
    def keep(self, agent):
        self.running.add(agent)

    @one_at_a_time
    def forget(self, agent):
        self.running.discard(agent)

    @one_at_a_time
    def stop_all(self):
        self.is_stopped = True
        agents = list(self.running)
        self.running.clear()
        for agent in agents:
            agent.stop()


def question_command(program, model):
    return [program, "-p", "--model", model, "--tools", "", "--setting-sources", "", *ISOLATION, "--system-prompt", ANSWER_ONLY, "--output-format", "json"]


def subject_command(program, box, options, keeps_session=False):
    isolation = (ONLY_GIVEN_SERVERS, "--disallowedTools", *closed_to_the_subject()) if keeps_session else ISOLATION
    return [
        program, "-p", "--model", options.model, "--max-turns", str(options.max_turns), "--add-dir", str(box.work), str(box.temp),
        "--setting-sources", "project", *isolation, "--tools", ",".join(tool_names(options.allowed_tools)),
        "--allowedTools", options.allowed_tools, "--settings", settings_text(box), "--output-format", "stream-json", "--verbose",
    ]


def without_path(done, path):
    return replace(done, stdout=done.stdout.replace(path, "/sandbox"), stderr=done.stderr.replace(path, "/sandbox"))


def end_state(done, session, timeout):
    has_end = session.terminal_reason is not None
    ends = [
        (done.timed_out, "time limit", f"the subject used its time limit of {timeout} seconds"),
        (has_end and not session.is_sandboxed, "failed", "Claude Code did not report its sandbox as on, so this run does not count"),
        (session.terminal_reason == "max_turns", "turn cap", "the subject used all its turns"),
        (done.has_failed, "failed", f"exit code {done.exit_code}: {both_ends(done)}"),
        (session.is_error or not has_end, "failed", f"no good result: {both_ends(done)}"),
    ]
    return next(((state, reason) for holds, state, reason in ends if holds), ("completed", WAIT_ENDED if done.wait_ended else ""))


def both_ends(done):
    return f"stderr: {head_tail(redact(done.stderr.strip()), 500, 0)} | stdout: {redact(done.stdout.strip())[-500:]}"
