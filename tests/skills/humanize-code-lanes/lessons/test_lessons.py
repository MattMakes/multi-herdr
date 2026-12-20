import contextlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
LANE = Path(__file__).resolve().parents[4] / "skills/humanize-code/lanes/lessons"
spec = importlib.util.spec_from_file_location("lessons", LANE / "lessons.py")
lessons = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = lessons
spec.loader.exec_module(lessons)

START = "<!-- humanize-code:lessons:start -->"
END = "<!-- humanize-code:lessons:end -->"


def lesson(**changes):
    base = {
        "id": "one-job-per-function",
        "rule": "Give each function 1 job.",
        "kind": "do",
        "why": "A reader holds 1 idea at a time.",
        "bad": "fn save_and_notify() {}",
        "good": "fn save() {}\nfn notify() {}",
        "language": "rust",
        "lanes": ["S"],
        "candidates": ["S-004"],
        "seen": 2,
        "check": "guard row: a shared function gained a parameter",
    }
    base.update(changes)
    return base


def other_lesson(**changes):
    return lesson(
        id="no-flag-arguments",
        rule="Do not pass a boolean that picks the behavior.",
        kind="do-not",
        why="The caller cannot read what true means.",
        bad="draw(true)",
        good="draw_outline()",
        **changes,
    )


def run(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            code = lessons.main(list(argv))
        except SystemExit as exit_:
            code = exit_.code
    return code, out.getvalue(), err.getvalue()


class Workspace:
    def __init__(self, folder):
        self.folder = Path(folder)

    def lessons_file(self, *items):
        path = self.folder / "lessons.json"
        path.write_text(json.dumps({"lessons": list(items)}))
        return str(path)

    def agents_file(self, text):
        path = self.folder / "AGENTS.md"
        path.write_bytes(text.encode())
        return path

    def merge(self, agents, *items, maximum=None, include_seen_once=False):
        argv = ["merge", "--lessons", self.lessons_file(*items), "--agents", str(agents)]
        if maximum is not None:
            argv += ["--max", str(maximum)]
        if include_seen_once:
            argv.append("--include-seen-once")
        return run(*argv)


def with_workspace(test):
    def wrapper(self):
        with tempfile.TemporaryDirectory() as folder:
            test(self, Workspace(folder))

    wrapper.__name__ = test.__name__
    return wrapper


def section_of(text):
    return text[text.index(START) : text.index(END) + len(END)]


def outside_markers(text):
    return text[: text.index(START)] + text[text.index(END) + len(END) :]


class CheckRules(unittest.TestCase):
    def assert_names_rule(self, rule_name, *items):
        problems = lessons.check_lessons(list(items))
        self.assertTrue(any(rule_name in line for line in problems), problems)

    def test_a_good_lesson_has_no_problem(self):
        self.assertEqual(lessons.check_lessons([lesson(), other_lesson()]), [])

    def test_field_type_rejects_a_missing_field(self):
        broken = lesson()
        del broken["why"]
        self.assert_names_rule("field-type", broken)

    def test_field_type_rejects_a_seen_below_1(self):
        self.assert_names_rule("field-type", lesson(seen=0))

    def test_id_kebab_case_rejects_an_underscore(self):
        self.assert_names_rule("id-kebab-case", lesson(id="one_job"))

    def test_id_unique_rejects_a_repeated_id(self):
        self.assert_names_rule("id-unique", lesson(), lesson())

    def test_rule_one_sentence_rejects_2_sentences(self):
        self.assert_names_rule("rule-one-sentence", lesson(rule="Give each function 1 job. Name it."))

    def test_rule_max_words_rejects_21_words(self):
        self.assert_names_rule("rule-max-words", lesson(rule="Give " + "very " * 19 + "jobs."))

    def test_rule_starts_with_verb_rejects_an_article(self):
        self.assert_names_rule("rule-starts-with-verb", lesson(rule="The function has 1 job."))

    def test_rule_names_no_identifier_rejects_a_snake_case_name(self):
        self.assert_names_rule("rule-names-no-identifier", lesson(rule="Split save_and_notify in 2."))

    def test_rule_names_no_identifier_rejects_a_file_name(self):
        self.assert_names_rule("rule-names-no-identifier", lesson(rule="Split parse.rs in 2."))

    def test_rule_names_no_identifier_rejects_a_type_name(self):
        self.assert_names_rule("rule-names-no-identifier", lesson(rule="Split LessonWriter in 2."))

    def test_rule_matches_kind_rejects_a_do_rule_that_starts_with_do_not(self):
        self.assert_names_rule("rule-matches-kind", lesson(rule="Do not give a function 2 jobs."))

    def test_why_one_sentence_rejects_a_missing_full_stop(self):
        self.assert_names_rule("why-one-sentence", lesson(why="A reader holds 1 idea"))

    def test_why_max_words_rejects_21_words(self):
        self.assert_names_rule("why-max-words", lesson(why="A " + "very " * 19 + "reader."))

    def test_example_lines_rejects_13_lines(self):
        self.assert_names_rule("example-lines", lesson(bad="\n".join(["x();"] * 13)))

    def test_example_lines_rejects_an_empty_example(self):
        self.assert_names_rule("example-lines", lesson(good="  "))

    def test_example_no_fence_rejects_a_code_fence(self):
        self.assert_names_rule("example-no-fence", lesson(good="```\nfn save() {}"))

    def test_examples_differ_rejects_equal_examples(self):
        self.assert_names_rule("examples-differ", lesson(good="fn save_and_notify() {}"))

    def test_kind_value_rejects_an_unknown_kind(self):
        self.assert_names_rule("kind-value", lesson(kind="maybe"))

    def test_candidates_present_rejects_an_empty_list(self):
        self.assert_names_rule("candidates-present", lesson(candidates=[]))

    def test_candidates_present_rejects_a_word(self):
        self.assert_names_rule("candidates-present", lesson(candidates=["some"]))

    def test_field_type_rejects_a_lesson_without_a_check(self):
        broken = lesson()
        del broken["check"]
        self.assert_names_rule("field-type: check", broken)

    def test_check_present_rejects_an_empty_check(self):
        self.assert_names_rule("check-present", lesson(check=" "))

    def test_check_present_rejects_a_check_of_2_lines(self):
        self.assert_names_rule("check-present", lesson(check="clippy\nguard"))

    def test_check_none_is_accepted(self):
        self.assertEqual(lessons.check_lessons([lesson(check="none")]), [])

    def test_no_em_dash_rejects_an_em_dash(self):
        self.assert_names_rule("no-em-dash", lesson(why="A reader holds 1 idea \u2014 at a time."))

    def test_example_lessons_pass_check(self):
        code, out, _ = run("check", "--lessons", str(LANE / "example-lessons.json"))
        self.assertEqual((code, out), (0, ""))

    def test_example_lessons_hold_3_rust_lessons_with_1_do_not(self):
        items = json.loads((LANE / "example-lessons.json").read_text())["lessons"]
        self.assertEqual([item["language"] for item in items], ["rust"] * 3)
        self.assertEqual(sorted(item["kind"] for item in items), ["do", "do", "do-not"])


class CheckCommand(unittest.TestCase):
    @with_workspace
    def test_check_prints_1_line_per_problem_and_exits_1(self, workspace):
        path = workspace.lessons_file(lesson(id="Bad_Id", kind="maybe"))
        code, out, _ = run("check", "--lessons", path)
        self.assertEqual(code, 1)
        self.assertEqual(out.splitlines(), [
            "Bad_Id: id-kebab-case: id must be kebab-case",
            "Bad_Id: kind-value: kind must be do or do-not",
        ])

    @with_workspace
    def test_check_rejects_a_file_that_is_not_json(self, workspace):
        path = workspace.folder / "lessons.json"
        path.write_text("{")
        code, out, _ = run("check", "--lessons", str(path))
        self.assertEqual(code, 1)
        self.assertIn("file-format", out)

    def test_an_unknown_subcommand_exits_2(self):
        self.assertEqual(run("teach")[0], 2)

    def test_merge_without_agents_exits_2(self):
        self.assertEqual(run("merge", "--lessons", "lessons.json")[0], 2)


class Render(unittest.TestCase):
    @with_workspace
    def test_render_prints_the_section_block_of_each_lesson(self, workspace):
        code, out, _ = run("render", "--lessons", workspace.lessons_file(lesson(seen=3)))
        self.assertEqual(code, 0)
        self.assertIn(
            "### Give each function 1 job.\n\n"
            "A reader holds 1 idea at a time. (seen 3 times)\n\n"
            "Check: guard row: a shared function gained a parameter\n\n"
            "Bad:\n\n```rust\nfn save_and_notify() {}\n```\n\n"
            "Good:\n\n```rust\nfn save() {}\nfn notify() {}\n```\n",
            out,
        )
        self.assertTrue(out.startswith(START + "\n## Lessons\n"))
        self.assertTrue(out.endswith(END + "\n"))

    @with_workspace
    def test_render_says_1_time_for_a_lesson_seen_once(self, workspace):
        _, out, _ = run("render", "--lessons", workspace.lessons_file(lesson(seen=1)))
        self.assertIn("(seen 1 time)\n", out)

    @with_workspace
    def test_render_shows_none_when_no_check_enforces_the_lesson(self, workspace):
        _, out, _ = run("render", "--lessons", workspace.lessons_file(lesson(check="none")))
        self.assertIn("\n\nCheck: none\n\n", out)

    @with_workspace
    def test_render_refuses_a_lesson_that_fails_check(self, workspace):
        code, out, _ = run("render", "--lessons", workspace.lessons_file(lesson(kind="maybe")))
        self.assertEqual(code, 1)
        self.assertIn("kind-value", out)


class Merge(unittest.TestCase):
    @with_workspace
    def test_merge_appends_the_section_to_a_file_without_markers(self, workspace):
        agents = workspace.agents_file("# Title\n\nText.\n")
        self.assertEqual(workspace.merge(agents, lesson())[0], 0)
        text = agents.read_text()
        self.assertTrue(text.startswith("# Title\n\nText.\n\n" + START))
        self.assertTrue(text.endswith(END + "\n"))

    @with_workspace
    def test_merge_puts_the_section_before_the_child_keys_index(self, workspace):
        agents = workspace.agents_file("# Title\n\n## Child KEYS Index\n\n- None\n")
        workspace.merge(agents, lesson())
        text = agents.read_text()
        self.assertTrue(text.startswith("# Title\n\n" + START))
        self.assertTrue(text.endswith(END + "\n\n## Child KEYS Index\n\n- None\n"))

    @with_workspace
    def test_merge_keeps_every_original_byte_when_the_last_line_has_no_newline(self, workspace):
        original = "# Title\n\nLast line"
        agents = workspace.agents_file(original)
        workspace.merge(agents, lesson())
        text = agents.read_text()
        self.assertTrue(text.startswith(original))
        self.assertEqual(text[len(original) :].strip("\n")[: len(START)], START)

    @with_workspace
    def test_merge_changes_no_byte_outside_the_markers(self, workspace):
        agents = workspace.agents_file("# Title\n")
        workspace.merge(agents, lesson())
        before = agents.read_text() + "\n## After\n\nLast line"
        agents.write_text(before)
        workspace.merge(agents, other_lesson())
        after = agents.read_text()
        self.assertNotEqual(section_of(after), section_of(before))
        self.assertEqual(outside_markers(after), outside_markers(before))

    @with_workspace
    def test_merge_of_a_known_id_adds_to_seen_and_keeps_the_older_text(self, workspace):
        agents = workspace.agents_file("")
        workspace.merge(agents, lesson(seen=2))
        workspace.merge(agents, lesson(seen=1, why="Newer text.", candidates=["S-009"]))
        text = agents.read_text()
        self.assertIn("A reader holds 1 idea at a time. (seen 3 times)", text)
        self.assertNotIn("Newer text.", text)

    @with_workspace
    def test_a_second_merge_with_the_same_input_changes_no_byte(self, workspace):
        agents = workspace.agents_file("# Title\n")
        workspace.merge(agents, lesson(), other_lesson())
        first = agents.read_bytes()
        workspace.merge(agents, lesson(), other_lesson())
        self.assertEqual(agents.read_bytes(), first)

    @with_workspace
    def test_merge_max_keeps_the_highest_seen_then_id(self, workspace):
        agents = workspace.agents_file("")
        third = lesson(id="name-what-it-is-for", rule="Name a value for its purpose.", seen=2)
        workspace.merge(agents, lesson(seen=1), other_lesson(seen=1), third, maximum=2, include_seen_once=True)
        rules = [line for line in agents.read_text().splitlines() if line.startswith("### ")]
        self.assertEqual(rules, ["### Name a value for its purpose.", "### Do not pass a boolean that picks the behavior."])

    @with_workspace
    def test_merge_by_default_leaves_out_a_lesson_seen_once_and_names_it(self, workspace):
        agents = workspace.agents_file("# Title\n")
        code, out, _ = workspace.merge(agents, lesson(seen=1), other_lesson(seen=2))
        self.assertEqual(code, 0)
        self.assertEqual(out.splitlines(), ["one-job-per-function: seen-below-2: seen 1; --include-seen-once takes it"])
        rules = [line for line in agents.read_text().splitlines() if line.startswith("### ")]
        self.assertEqual(rules, ["### Do not pass a boolean that picks the behavior."])

    @with_workspace
    def test_merge_with_no_lesson_seen_twice_changes_no_byte(self, workspace):
        agents = workspace.agents_file("# Title\n")
        workspace.merge(agents, lesson(seen=1))
        self.assertEqual(agents.read_text(), "# Title\n")

    @with_workspace
    def test_the_operator_flag_takes_a_lesson_seen_once(self, workspace):
        agents = workspace.agents_file("# Title\n")
        code, out, _ = workspace.merge(agents, lesson(seen=1), include_seen_once=True)
        self.assertEqual((code, out), (0, ""))
        self.assertIn("(seen 1 time)", agents.read_text())

    @with_workspace
    def test_merge_refuses_lessons_that_fail_check_and_leaves_the_file(self, workspace):
        agents = workspace.agents_file("# Title\n")
        code, out, _ = workspace.merge(agents, lesson(kind="maybe"))
        self.assertEqual(code, 1)
        self.assertIn("kind-value", out)
        self.assertEqual(agents.read_text(), "# Title\n")

    @with_workspace
    def test_merge_refuses_an_end_marker_without_a_start_marker(self, workspace):
        agents = workspace.agents_file("# Title\n" + END + "\n")
        code, out, _ = workspace.merge(agents, lesson())
        self.assertEqual(code, 1)
        self.assertIn("markers", out)

    @with_workspace
    def test_merge_refuses_a_section_edited_by_hand(self, workspace):
        agents = workspace.agents_file("# Title\n")
        workspace.merge(agents, lesson())
        edited = agents.read_text().replace("Bad:", "Worse:")
        agents.write_text(edited)
        code, out, _ = workspace.merge(agents, lesson())
        self.assertEqual(code, 1)
        self.assertIn("section-format", out)
        self.assertEqual(agents.read_text(), edited)


if __name__ == "__main__":
    unittest.main()
