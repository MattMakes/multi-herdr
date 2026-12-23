from __future__ import annotations

import argparse
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from base import APP_SKILL, RECREATE, load_schema
from intakelib.recreate import app_domain, app_roles, cmd_standin, cmd_status, export, gate2

sys.path.insert(0, str(RECREATE.parent))
import recreate  # noqa: E402

CLI = recreate.parser(recreate.commands())
TASK_CHECKED_AT_RUN = {"recreate observe-run"}
CLEAN_ROLES = ("writer", "reviewer")


def flat(text: str) -> str:
    return " ".join(text.split())


def doc(rel: str) -> str:
    return (APP_SKILL / rel).read_text(encoding="utf-8")


def section(rel: str, heading: str) -> str:
    _, found, rest = doc(rel).partition(f"\n{heading}\n")
    if not found:
        raise AssertionError(f"{rel} has no section {heading}")
    return rest.partition("\n## ")[0]


def every_doc() -> list[Path]:
    return sorted(APP_SKILL.rglob("*.md"))


def code_spans(text: str) -> list[str]:
    return [flat(span) for span in flat(text).split("`")[1::2]]


def every_code_span() -> list[tuple[str, str]]:
    return [(p.name, span) for p in every_doc() for span in code_spans(p.read_text(encoding="utf-8"))]


def subcommands(parser: argparse.ArgumentParser) -> dict[str, argparse.ArgumentParser]:
    groups = [a.choices for a in parser._actions if isinstance(a, argparse._SubParsersAction)]
    return groups[0] if groups else {}


def leaves(parser: argparse.ArgumentParser) -> list[argparse.ArgumentParser]:
    return [leaf for child in subcommands(parser).values() for leaf in leaves(child)] or [parser]


def named_parser(words: list[str]) -> argparse.ArgumentParser:
    parser = CLI
    for word in words:
        if word not in subcommands(parser):
            break
        parser = subcommands(parser)[word]
    return parser


def flags(parser: argparse.ArgumentParser) -> set[str]:
    return {flag for action in parser._actions for flag in action.option_strings}


def requires_task(parser: argparse.ArgumentParser) -> bool:
    required = any(a.required and "--task" in a.option_strings for a in parser._actions)
    return required or parser.prog in TASK_CHECKED_AT_RUN


def needs_task(span: str) -> bool:
    program, *words = span.split(" ")
    if program != "recreate" or " --" not in span:
        return False
    return all(requires_task(leaf) for leaf in leaves(named_parser(words)))


def several_values(span: str) -> bool:
    words = span.split(" ")
    return any(len(flag) > 2 and flag.startswith("--") and value.endswith("...") and not value.endswith(("]...", ")..."))
               for flag, value in zip(words, words[1:]))


def paragraphs_naming(rel: str, needle: str) -> list[str]:
    return [p for p in doc(rel).split("\n\n") if needle in p]


def gate_2_checks() -> set[str]:
    return set(load_schema("unit-verify")["properties"]["checks"]["items"]["properties"]["check"]["enum"])


def documented_gate_2_checks() -> set[str]:
    table = section("references/process.md", "### verify").partition("| Check | What passes |\n| --- | --- |\n")[2]
    rows = table.partition("\n\n")[0].splitlines()
    return {row.split("`")[1] for row in rows}


class DocTextTestCase(unittest.TestCase):
    maxDiff = None

    def assert_names(self, text: str, *needles: str) -> None:
        self.assertEqual([n for n in needles if n not in text], [], "the text does not name these")


class CommandTextTest(DocTextTestCase):
    def test_each_recreate_command_with_flags_in_the_skill_text_names_its_task(self):
        commands = [(name, span) for name, span in every_code_span() if needs_task(span)]
        self.assertTrue(commands)
        self.assertEqual([c for c in commands if "--task" not in c[1]], [])

    def test_no_recreate_doc_gives_1_flag_several_values(self):
        self.assertEqual([s for s in every_code_span() if several_values(s[1])], [])

    def test_the_stand_in_steps_of_the_skill_give_the_parser_its_required_arguments(self):
        self.assert_names(
            flat(section("SKILL.md", "## Observation")),
            "`recreate standin build --task C --scenario FILE [--scenario FILE]... [--secrets-file SECRETS]`",
            "`recreate spawn sanitizer --task C --unit standin`",
            "`recreate standin publish --task C [--secrets-file SECRETS]`",
            "1 or more `--scenario` or `--capture` inputs. Repeat the flag for each file.",
            "`next` lists each step with its full arguments",
            "After a build with `--secrets-file`, give the same file to `publish`.",
            f"`--secrets-file {cmd_status.SECRETS_FILE}`",
        )

    def test_standin_build_keeps_the_file_of_each_repeated_input_flag(self):
        for name in ("scenario", "capture"):
            with self.subTest(name):
                args = CLI.parse_args(["standin", "build", "--task", "C", f"--{name}", "a.json", f"--{name}", "b.json"])
                self.assertEqual(getattr(args, name), ["a.json", "b.json"])

    def test_the_web_reference_gives_the_sourcemap_command_no_task_and_no_secrets(self):
        web = subcommands(named_parser(["web"]))
        self.assertEqual([name for name, parser in web.items() if not requires_task(parser)], ["sourcemap"])
        self.assertEqual(flags(web["sourcemap"]) & {"--task", "--secrets-file"}, set())
        self.assert_names(
            flat(doc("references/web-observation.md")),
            "Each `web` command except `web sourcemap` needs a task.",
            "`web sourcemap` takes no task and no secrets file.",
        )

    def test_the_standin_test_exit_codes_name_sigint_sighup_and_an_unconfirmed_cleanup(self):
        *names, last = [s.name for s in cmd_standin.STOP_SIGNALS]
        text = flat(doc("references/web-observation.md"))
        self.assertNotIn("itself gets SIGTERM, and 2", text)
        self.assert_names(
            text,
            f"{cmd_standin.TERMINATED_EXIT} when `standin test` itself gets {', '.join(names)} or {last}, and 2 for a "
            "bad bundle, a command that does not exist, a host where `sandbox-exec` cannot start, or a cleanup that "
            "cannot confirm that the process group of the test command is gone.",
        )


class PlaybookTextTest(DocTextTestCase):
    def test_the_writer_playbook_gives_the_scaffold_job_the_paths_of_its_brief(self):
        job = section("roles/writer.md", "## Job 3: the scaffold")
        self.assert_names(job, "K/units/scaffold/briefs/writer-<n>.md", "`K/context.json`", "`K/contract.json`",
                          "`K/out/`", "`K/units/scaffold/report.json`", "`spec-scaffold`", "`out/<file>`")
        self.assertNotIn("K/handoff", job)
        self.assert_names(section("roles/writer.md", "## Job 2: 1 unit"),
                          'For unit `scaffold`, follow "Job 3: the scaffold" instead.')

    def test_the_reviewer_playbook_gives_the_scaffold_review_its_own_write_set(self):
        job = section("roles/reviewer.md", "## The scaffold unit")
        self.assert_names(job, "K/units/scaffold/briefs/reviewer-<n>.md", "`K/out/`", "`K/units/scaffold/report.json`",
                          "`K/units/scaffold/review.json`", "`spec-scaffold`", "Do not change `K/out/`")
        self.assertNotIn("K/handoff", job)
        self.assert_names(section("roles/reviewer.md", "## Steps"),
                          'For unit `scaffold`, follow "The scaffold unit" instead.')

    def test_the_writer_finish_step_gives_each_job_the_changed_files_prefix_of_its_brief(self):
        self.assert_names(
            flat(section("roles/writer.md", "## Finish")),
            f"of a unit as `{app_domain.out_prefix('<unit>')}<file>`",
            f"of the scaffold as `{app_domain.out_prefix(app_domain.SCAFFOLD)}<file>`",
        )
        self.assertNotIn("units/scaffold/out", section("roles/writer.md", "## Job 3: the scaffold"))

    def test_the_playbooks_give_the_duplicate_result_rule_of_gate_2(self):
        for role in CLEAN_ROLES:
            with self.subTest(role):
                text = flat(doc(f"roles/{role}.md"))
                self.assert_names(text, "different results for 1 id",
                                  "The same result for 1 id from 2 commands is allowed")
                self.assertNotIn("2 results for 1 id", text)

    def test_the_clean_playbooks_give_the_results_protocol_of_gate_2(self):
        for role in CLEAN_ROLES:
            with self.subTest(role):
                self.assert_names(flat(doc(f"roles/{role}.md")), f"`{gate2.RESULTS_ENV}`",
                                  '`{"id": "<id>", "result":', "`behavior_id` and each `scenario_id`",
                                  f"with the id `{gate2.SCAFFOLD}`")

    def test_the_stand_in_test_instruction_applies_only_to_a_replayed_seam(self):
        opt_out = f'"replay": "{app_roles.NO_REPLAY}"'
        for rel in ("roles/writer.md", "roles/reviewer.md", "references/process.md"):
            with self.subTest(rel):
                found = paragraphs_naming(rel, gate2.STANDIN_ENV)
                self.assertTrue(found)
                self.assertEqual([p for p in found if opt_out not in p], [])


class PipelineTextTest(DocTextTestCase):
    def test_a_scenario_binds_to_a_unit_by_its_json_name(self):
        self.assert_names(flat(section("SKILL.md", "## Observation")),
                          "`standin build` sets `units` from the JSON `name` of the scenario",
                          "The file name does not count.")
        self.assert_names(flat(section("references/web-observation.md", "## Scenario file")),
                          "Set `name` to the exact capability id", '{"name": "cart",')

    def test_the_fix_loop_tells_the_controller_to_run_the_writer_command_of_next(self):
        self.assert_names(flat(doc("SKILL.md")), "gets the writer command that `next` lists",
                          "`spawn writer --unit U --fix` when `K/units/U/fixes.json` lists a fix, "
                          "else `spawn writer --unit U`")
        self.assert_names(doc("references/process.md"),
                          "| `needs-fix` | `spawn-writer-fix`: `spawn writer --unit U --fix`; "
                          "a plain writer when `K/units/<U>/fixes.json` is empty |")

    def test_the_pipeline_runs_triage_before_the_auditor(self):
        pipeline = section("SKILL.md", "## Pipeline")
        self.assertIn("4. Spawn an `auditor`", pipeline.partition("3. `recreate triage --task C`")[2])
        self.assert_names(flat(doc("roles/auditor.md")), "`recreate triage` writes it before you start")

    def test_the_process_reference_lists_every_gate_2_check(self):
        self.assertEqual(documented_gate_2_checks(), gate_2_checks())
        self.assert_names(
            flat(doc("references/process.md")),
            "When `K/out/` holds files, a unit other than `scaffold` waits until `scaffold` has a `passed` or "
            "`unverified` record whose files equal the current `K/out/`.",
            "A test command of `scaffold` starts in `K/out/`.",
        )

    def test_the_process_reference_names_the_page_and_fidelity_notes_of_gate_2(self):
        self.assert_names(flat(section("references/process.md", "#### Stand-in replay")),
                          f"No record: the note `{gate2.NOT_MEASURED}`, and the result is as before.",
                          "A record never checks an HTTP step.")

    def test_the_skill_text_names_handoff_lost_and_the_plan_byte_order_mark_rule(self):
        self.assert_names(
            flat(section("references/process.md", "### status and next")),
            "when a handed-off spec does not match the package, it also prints `handoff_lost`: each unit with its "
            "reason. Hand off the draft of each such unit again.",
        )
        self.assert_names(
            flat(doc("roles/observer.md")),
            "Write the file as UTF-8 with no byte order mark. Settlement refuses a plan with a byte order mark or a "
            "repeated key.",
        )

    def test_the_capture_record_comes_before_its_fingerprints_in_the_text(self):
        self.assert_names(
            flat(doc("references/web-observation.md")),
            "records `capture.json` first and then `C/fingerprints.json`, under 1 task transition.",
            "it withdraws the A record of each earlier capture whose `capture.json` does not exist.",
        )
        self.assert_names(flat(doc("references/authority.md")), "and `web` for `C/fingerprints.json`).")
        self.assert_names(
            flat(doc("references/process.md")),
            "A raw commit ID (40 or 64 hex digits) as `--ref` of a SHA-256 remote with no commit on HEAD fails with "
            "exit 2: use a branch or tag name.",
        )


class ExportTextTest(DocTextTestCase):
    def setUp(self) -> None:
        self.text = flat(doc("references/export-and-compare.md"))

    def test_the_export_reference_gives_the_committed_retained_digest_and_each_exit_2_change(self):
        self.assert_names(
            self.text,
            "in `retained` each earlier file that stays in the committed tree but is not in `tree/`, with the digest "
            "and mode of the committed file. A staged manifest gives the digest and mode that the export record names.",
            "a person changed a file that the export writes or removes, a person deleted a file that the export "
            "writes, a file that git does not track in HEAD is at a path that the export writes or removes, or a "
            "person staged a change while the export ran |",
        )
        self.assertNotIn("stays in the repository but is not in `tree/`", self.text)

    def test_the_export_reference_names_hard_links_the_spare_name_and_the_advice_line(self):
        self.assert_names(
            self.text,
            "The export prints this advice as 1 stderr line at the start of each delivery.",
            "The destination file system must support hard links.",
            "stays in its folder under a `.recreate-<hex>` name, and the error names it.",
        )

    def test_a_staged_manifest_gives_the_digest_and_mode_that_the_export_record_names(self):
        recorded = {"sha256": "5" * 64, "mode": gate2.EXEC_MODE, "owners": ["cart"]}
        staged = SimpleNamespace(kept={"cart/total.py": recorded}, delivered=None)
        self.assertEqual(export._retained_rows(staged), [{"path": "cart/total.py", **recorded}])

    def test_the_advice_is_1_stderr_line_before_the_delivery_starts(self):
        with tempfile.TemporaryDirectory() as dest, redirect_stderr(io.StringIO()) as err:
            with mock.patch.object(export, "_delivered", side_effect=lambda *_: err.getvalue()):
                printed = export._export(SimpleNamespace(dest=Path(dest)))
        self.assertEqual(len(printed.splitlines()), 1)
        self.assertIn(f"keep exclusive access to {dest} while the export runs", printed)

    def test_a_spare_file_has_the_documented_name(self):
        self.assertRegex(export._spare_name(), r"\A\.recreate-[0-9a-f]+\Z")


if __name__ == "__main__":
    unittest.main()
