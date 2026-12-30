import unittest

from support import TempCase
from comply_lib.record import Measured, compare, front_matter, load_records, quote, step_counts, table, write_record
from comply_lib.text import ComplyError

SETTINGS = {"Spec digest": "sha256:a", "Scenarios digest": "sha256:b", "Grader model": "sonnet"}
KEYS = ["er", "skill", "skill_digest", "date", "kind", "harness", "model", "spec", "scores", "previous", "delta", "verdict"]


def record(number=1, overall=0.5, digest="sha256:1", model="m", kind="baseline", verdict="baseline"):
    return {"er": f"ER-{number:03d}", "skill": "demo", "skill_digest": digest, "date": "2026-12-27", "kind": kind, "harness": "claude",
            "model": model, "spec": "eval-results/demo/spec.yaml",
            "scores": {"supportive": 1.0, "neutral": 0.5, "competing": 0.0, "overall": overall}, "previous": None, "delta": None, "verdict": verdict}


def body(settings, runs=3, spread=0.0, steps="", **facts):
    lines = {**settings, **{FACTS[name]: value for name, value in facts.items()}, "Fewest valid runs of a level": runs, "Range of the overall score": spread, "Required steps met": steps}
    return "## Context\n\n" + "".join(f"- {k}: {v}\n" for k, v in lines.items())


FACTS = {"unloaded": "Levels with no load", "limited": "Limited runs"}
LEVELS = {"supportive": 1.0, "neutral": 0.5, "competing": 0.0}


def measured(digest="sha256:2", model="m", overall=0.5, settings=SETTINGS, runs=3, spread=0.0, steps="", levels=LEVELS, unloaded=(), limited=0):
    return Measured(digest, model, overall, settings, runs, spread, step_counts(steps), levels, unloaded, limited)


class RecordFileTest(TempCase):
    def put(self, number, settings=SETTINGS, runs=3, spread=0.0, steps="", unloaded="none", limited=0, **changes):
        self.write(f"ER-{number:03d}.md", front_matter(record(number, **changes)) + body(settings, runs, spread, steps, unloaded=unloaded, limited=limited))

    def test_a_line_of_a_later_section_is_not_a_setting(self):
        self.write("ER-001.md", front_matter(record()) + body(SETTINGS) + "\n## Changes made\n\n- Grader model: opus\n")
        self.assertEqual(load_records(self.tmp)[0].settings, SETTINGS)

    def test_the_front_matter_has_the_contract_keys_in_order(self):
        lines = front_matter(record()).splitlines()
        self.assertEqual([line.split(":")[0] for line in lines if line.strip("-") and not line.startswith(" ")], KEYS)
        self.assertIn("previous: null", lines)
        self.assertIn("  overall: 0.5", lines)

    def test_records_load_in_number_order_with_their_settings(self):
        for number in (10, 9):
            self.put(number)
        self.write("ER-0011.md.bak", "x")
        records = load_records(self.tmp)
        self.assertEqual([r.er for r in records], ["ER-009", "ER-010"])
        self.assertEqual((records[-1].overall, records[-1].model, records[-1].settings["Grader model"]), (0.5, "m", "sonnet"))
        self.assertEqual((records[-1].runs, records[-1].spread), (3, 0.0))

    def test_an_older_record_with_no_count_of_runs_can_give_only_a_direction(self):
        self.write("ER-001.md", front_matter(record()) + "## Context\n\n" + "".join(f"- {k}: {v}\n" for k, v in SETTINGS.items()))
        self.assertEqual((compare(load_records(self.tmp), measured(overall=0.9)).label), "same, direction only")

    def test_an_existing_record_is_never_replaced(self):
        self.put(1)
        old = (self.tmp / "ER-001.md").read_bytes()
        with self.assertRaises(ComplyError):
            write_record(self.tmp, record(1), "new")
        self.assertEqual((self.tmp / "ER-001.md").read_bytes(), old)

    def compare_with(self, overall, digest="sha256:2", model="m", settings=SETTINGS):
        self.put(1)
        return compare(load_records(self.tmp), measured(digest, model, overall, settings))

    def test_the_verdict_follows_the_delta(self):
        for overall, delta, verdict in ((0.7, 0.2, "improved"), (0.52, 0.02, "same"), (0.5, 0.0, "same"), (0.3, -0.2, "regressed")):
            with self.subTest(overall):
                result = self.compare_with(overall)
                self.assertEqual((result.previous, result.delta, result.verdict, result.kind), ("ER-001", delta, verdict, "change"))

    def test_a_change_counts_only_above_the_range_of_both_records(self):
        cases = ((0.0, 0.0, "improved"), (0.1, 0.19, "improved"), (0.2, 0.0, "same"), (0.0, 0.2, "same"), (0.4, 0.1, "same"))
        for before, after, verdict in cases:
            with self.subTest((before, after)):
                self.put(1, spread=before)
                result = compare(load_records(self.tmp), measured(overall=0.7, spread=after))
                self.assertEqual((result.delta, result.verdict, result.label), (0.2, verdict, verdict))

    def note_on_the_steps(self, before, after, **changes):
        self.put(1, steps=before)
        return compare(load_records(self.tmp), measured(**{"steps": after, **changes})).note.partition(" Steps, ")[2]

    def test_a_step_that_moved_by_more_than_the_noise_is_better_or_worse(self):
        note = self.note_on_the_steps("`order` 0 of 9, `names` 9 of 9, `tests` 3 of 9", "`order` 7 of 9, `names` 5 of 9, `tests` 6 of 9")
        self.assertIn("`order` 0 of 9 to 7 of 9 (better), `names` 9 of 9 to 5 of 9 (worse), `tests` 3 of 9 to 6 of 9.", note)

    def test_a_step_gets_no_verdict_from_few_runs_or_from_the_same_text(self):
        for changes in ({"runs": 1}, {"digest": "sha256:1"}):
            with self.subTest(changes):
                self.assertIn("`order` 0 of 9 to 7 of 9.", self.note_on_the_steps("`order` 0 of 9", "`order` 7 of 9", **changes))

    def test_a_record_with_no_step_counts_gives_no_note_on_the_steps(self):
        self.assertEqual(self.note_on_the_steps("", "`order` 7 of 9"), "")

    def test_fewer_than_3_runs_in_1_of_the_records_give_a_direction_and_no_verdict(self):
        for before, after in ((1, 3), (3, 1), (2, 2)):
            with self.subTest((before, after)):
                self.put(1, runs=before)
                result = compare(load_records(self.tmp), measured(overall=0.9, runs=after))
                self.assertEqual((result.delta, result.verdict, result.label), (0.4, "same", "same, direction only"))
                self.assertIn("+0.400", result.note)

    def test_a_gain_in_a_level_that_never_loaded_the_target_is_no_verdict(self):
        self.put(1, steps="`order` 0 of 9")
        better = {**LEVELS, "competing": 0.9}
        for unloaded, verdict, label, step in ((("competing",), "same", "same, direction only", "`order` 0 of 9 to 7 of 9."), (("neutral",), "improved", "improved", "(better)"), ((), "improved", "improved", "(better)")):
            with self.subTest(unloaded):
                result = compare(load_records(self.tmp), measured(overall=0.8, levels=better, unloaded=unloaded, steps="`order` 7 of 9"))
                self.assertEqual((result.delta, result.verdict, result.label), (0.3, verdict, label))
                self.assertIn(step, result.note)
        self.assertNotIn("no load", result.note)
        self.assertRegex(compare(load_records(self.tmp), measured(overall=0.8, levels=better, unloaded=("competing",))).note, r"no load of the target at competing here")

    def test_a_loss_counts_only_when_the_older_version_was_loaded_there(self):
        worse = {**LEVELS, "supportive": 0.1}
        for unloaded, verdict in (("supportive", "same"), ("neutral, competing", "regressed"), ("none", "regressed")):
            with self.subTest(unloaded):
                self.put(1, unloaded=unloaded)
                result = compare(load_records(self.tmp), measured(overall=0.2, levels=worse, unloaded=("supportive",)))
                self.assertEqual((result.delta, result.verdict), (-0.3, verdict))

    def test_a_limited_run_in_1_of_the_records_gives_a_direction_and_no_verdict(self):
        for before, after in ((1, 0), (0, 2)):
            with self.subTest((before, after)):
                self.put(1, limited=before)
                result = compare(load_records(self.tmp), measured(overall=0.9, limited=after))
                self.assertEqual((result.verdict, result.label), ("same", "same, direction only"))
                self.assertIn(f"Limited runs, there and here: {before} and {after}.", result.note)

    def test_equal_content_with_equal_settings_is_always_the_same(self):
        for overall in (0.0, 0.5, 1.0):
            result = self.compare_with(overall, digest="sha256:1")
            self.assertEqual((result.kind, result.verdict, result.label), ("recheck", "same", "same"))

    def test_the_first_record_is_a_baseline(self):
        result = compare([], measured("d", overall=0.4))
        self.assertEqual((result.kind, result.previous, result.delta, result.label), ("baseline", None, None, "baseline"))
        self.assertEqual(compare([], measured("d", runs=2)).label, "baseline, direction only")

    def test_another_spec_or_model_gives_no_delta_and_names_the_reason(self):
        changed = {**SETTINGS, "Spec digest": "sha256:z"}
        for result, reason in ((self.compare_with(0.9, settings=changed), "Spec digest"), (self.compare_with(0.9, model="n"), "model")):
            self.assertEqual((result.previous, result.delta, result.verdict), ("ER-001", None, "baseline"))
            self.assertIn(reason, result.note)

    def chosen(self, *earlier, digest, settings=SETTINGS):
        for old in self.tmp.glob("ER-*.md"):
            old.unlink()
        for number, (old_digest, verdict, *old_settings) in enumerate(earlier, start=1):
            self.put(number, *old_settings, digest=old_digest, kind="baseline" if verdict == "baseline" else "change", verdict=verdict)
        result = compare(load_records(self.tmp), measured(digest, settings=settings))
        return result.previous, result.kind, result.delta

    def reference_of(self, *earlier, digest):
        for number, (old_digest, verdict, runs) in enumerate(earlier, start=1):
            self.put(number, digest=old_digest, kind="baseline" if verdict == "baseline" else "change", verdict=verdict, runs=runs)
        previous = compare(load_records(self.tmp), measured(digest)).previous
        for old in self.tmp.glob("ER-*.md"):
            old.unlink()
        return previous

    def test_the_last_record_with_3_runs_is_the_reference(self):
        cases = {
            "a try with 1 run is no reference": ([("A", "baseline", 3), ("B", "same", 1)], "C", "ER-001"),
            "a later run of the same content with fewer runs": ([("A", "baseline", 3), ("A", "same", 1)], "B", "ER-001"),
            "a record that got 3 runs": ([("A", "baseline", 1), ("A", "same", 3)], "B", "ER-002"),
            "no record has 3 runs": ([("A", "baseline", 1), ("B", "same", 2)], "C", "ER-002"),
            "a change that regressed after its first try": ([("A", "baseline", 3), ("B", "same", 1), ("B", "regressed", 3)], "C", "ER-001"),
            "a change that regressed and got 1 more run": ([("A", "baseline", 3), ("B", "regressed", 3), ("B", "same", 1)], "C", "ER-001"),
        }
        for name, (earlier, digest, previous) in cases.items():
            with self.subTest(name):
                self.assertEqual(self.reference_of(*earlier, digest=digest), previous)

    def test_the_reference_is_the_last_record_before_the_change(self):
        good, bad = ("A", "baseline"), ("B", "regressed")
        cases = {
            "a repeat of a regressed change": ([good, bad], "B", "ER-001", "change"),
            "a 2nd repeat": ([good, bad, bad], "B", "ER-001", "change"),
            "a repeat of an improved change": ([good, ("B", "improved")], "B", "ER-001", "change"),
            "the change is taken back": ([good, bad], "A", "ER-001", "recheck"),
            "the change is taken back and an older version exists": ([("Z", "baseline"), ("A", "improved"), bad], "A", "ER-002", "recheck"),
            "another try after a regressed change": ([good, bad, bad], "C", "ER-001", "change"),
            "a repeat showed that the change is no regression": ([good, bad, ("B", "same")], "C", "ER-003", "change"),
            "a recheck of the same content": ([good], "A", "ER-001", "recheck"),
        }
        for name, (earlier, digest, previous, kind) in cases.items():
            with self.subTest(name):
                self.assertEqual(self.chosen(*earlier, digest=digest), (previous, kind, 0.0))

    def test_a_repeat_with_a_new_spec_compares_with_the_record_that_has_it(self):
        changed = {**SETTINGS, "Spec digest": "sha256:z"}
        self.assertEqual(self.chosen(("A", "baseline"), ("B", "baseline", changed), digest="B", settings=changed), ("ER-002", "recheck", 0.0))
        self.assertEqual(self.chosen(("A", "baseline"), ("A", "baseline", changed), digest="B"), ("ER-002", "change", None))


class MarkdownTest(unittest.TestCase):
    def test_a_pipe_or_a_line_break_does_not_change_the_columns(self):
        rows = table(["a", "b"], [["x | y\nz", "1"]]).splitlines()
        self.assertEqual(rows[2], "| x \\| y z | 1 |")

    def test_each_line_of_a_prompt_is_quoted(self):
        self.assertEqual(quote("a\n\nb"), "> a\n>\n> b")


if __name__ == "__main__":
    unittest.main()
