import json
import unittest

from support import TempCase, init, result, said, tool_result, tool_use
from comply_lib.text import ComplyError
from comply_lib.trace import load_trace, read_stream, save_trace


def stream(*events):
    return "\n".join(e if isinstance(e, str) else json.dumps(e) for e in events)


class StreamTest(unittest.TestCase):
    def test_pairs_calls_with_results_in_start_order(self):
        text = stream(init(), "not json", tool_use("1", "Read", {"file_path": "a"}), tool_use("2", "Bash", {"command": "ls"}),
                      tool_result("2", [{"type": "text", "text": "a.py"}]), tool_result("1", "code"), result())
        events = read_stream(text, "/home/alice").events
        self.assertEqual([(e.tool, e.output) for e in events], [("Read", "code"), ("Bash", "a.py")])
        self.assertEqual([e.timestamp for e in events], ["T0000", "T0001"])

    def test_several_calls_in_1_message_are_several_events(self):
        message = {"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "1", "name": "Read", "input": {}}, {"type": "tool_use", "id": "2", "name": "Glob", "input": {}}]}}
        self.assertEqual([e.tool for e in read_stream(stream(message), "/h/a").events], ["Read", "Glob"])

    def test_a_call_with_no_result_stays_with_an_empty_output(self):
        events = read_stream(stream(tool_use("1", "Bash", {"command": "sleep 99"})), "/home/alice").events
        self.assertEqual([(e.tool, e.output) for e in events], [("Bash", "")])

    def test_a_message_of_the_subject_is_an_event_in_its_place(self):
        events = read_stream(stream(tool_use("1", "Bash", {}), said("Which one?"), tool_use("2", "Bash", {})), "/home/alice").events
        self.assertEqual([e.event for e in events], ["tool_complete", "message", "tool_complete"])
        self.assertEqual(events[1].input, "Which one?")

    def test_an_answer_with_a_unicode_line_separator_is_1_event(self):
        for mark in ("\u2028", "\u0085"):
            with self.subTest(mark):
                line = json.dumps(result(f"1{mark}2"), ensure_ascii=False)
                self.assertEqual(read_stream(line + "\n", "/home/alice").final_text, f"1{mark}2")

    def test_the_text_of_a_loaded_skill_is_not_a_message_of_the_subject(self):
        loaded = {"type": "user", "message": {"content": [{"type": "text", "text": "Base directory for this skill"}]}}
        self.assertEqual(read_stream(stream(loaded), "/home/alice").events, [])

    def test_the_home_folder_never_reaches_the_trace(self):
        text = stream(tool_use("1", "Read", {"file_path": "/home/alice/é"}), tool_result("1", "at /home/alice/x"), said("see /home/alice"))
        self.assertNotIn("/home/alice", repr(read_stream(text, "/home/alice").events))
        self.assertIn("~/é", read_stream(text, "/home/alice").events[0].input)

    def test_reads_the_start_and_the_end_of_the_session(self):
        info = read_stream(stream(init(skills=["demo"]), result("bye")), "/home/alice")
        self.assertEqual((info.skills, info.model, info.final_text), (["demo"], "claude-sonnet-5-6", "bye"))
        self.assertEqual(info.terminal_reason, "completed")
        self.assertIsNone(read_stream(stream(init()), "/home/alice").terminal_reason)


class TraceFileTest(TempCase):
    def test_save_and_load_give_equal_events(self):
        events = read_stream(stream(tool_use("1", "Bash", {"command": "é"}), said("ok")), "/home/alice").events
        save_trace(self.tmp / "t.jsonl", events)
        self.assertEqual(load_trace(self.tmp / "t.jsonl"), events)

    def test_sorts_by_number_after_9999_calls(self):
        rows = [{"timestamp": t, "event": "tool_complete", "tool": t, "session": "s"} for t in ("T10000", "T9999")]
        path = self.write("t.jsonl", "\n".join(map(json.dumps, rows)))
        self.assertEqual([e.tool for e in load_trace(path)], ["T9999", "T10000"])
        self.assertEqual(load_trace(path)[0].output, "")

    def test_an_empty_file_gives_no_events(self):
        self.assertEqual(load_trace(self.write("t.jsonl", "")), [])

    def test_a_bad_line_and_a_missing_field_name_the_line(self):
        good = json.dumps({"timestamp": "T0000", "event": "tool_complete", "tool": "a", "session": "s"})
        for bad in ("{", json.dumps({"timestamp": "T0001", "event": "tool_complete", "tool": "a"}), "[]"):
            with self.subTest(bad), self.assertRaisesRegex(ComplyError, "line 2"):
                load_trace(self.write("t.jsonl", good + "\n" + bad))

    def test_a_missing_file_is_named(self):
        with self.assertRaisesRegex(ComplyError, "none.jsonl"):
            load_trace(self.tmp / "none.jsonl")


if __name__ == "__main__":
    unittest.main()
