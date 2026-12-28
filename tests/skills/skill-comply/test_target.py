import contextlib
import hashlib
import json
import os
import unittest
from dataclasses import replace
from unittest import mock

from support import DEMO_SKILL, TempCase, tool_result, tool_use
from comply_lib.scenarios import start_files
from comply_lib.target import content_digest, material, resolve_target, was_loaded
from comply_lib.text import ComplyError
from comply_lib.trace import read_stream


class TargetTest(TempCase):
    def test_the_3_kinds_and_their_names(self):
        self.demo_skill()
        rule = self.write("rules/testing.md", "# Testing\n\nWrite tests.\n")
        agent = self.write("agents/planner.md", "---\nname: planner\ndescription: Plans work.\n---\nPlan.\n")
        cases = [(self.tmp / "skills/demo", "demo", "skill"), (self.tmp / "skills/demo/SKILL.md", "demo", "skill"),
                 (rule, "testing", "rule"), (agent, "planner", "agent")]
        for path, name, kind in cases:
            with self.subTest(str(path)):
                target = resolve_target(str(path))
                self.assertEqual((target.name, target.kind), (name, kind))

    def test_the_digest_follows_the_content_digest_rule_of_horch(self):
        folder = self.demo_skill()
        script = self.write("skills/demo/scripts/run.sh", "#!/bin/sh\n")
        script.chmod(0o755)
        self.write("skills/demo/graph/logic.yaml", "kind: procedure\n")
        self.write("skills/demo/.hidden", "x")
        lines = b""
        for relative, mark in (("SKILL.md", b""), ("references/more.md", b""), ("scripts/run.sh", b"\0x")):
            data = hashlib.sha256((folder / relative).read_bytes()).hexdigest()
            lines += relative.encode() + b"\0" + data.encode() + mark + b"\n"
        self.assertEqual(content_digest(folder), "sha256:" + hashlib.sha256(lines).hexdigest())

    def test_python_cache_files_are_not_content(self):
        folder = self.demo_skill()
        before = content_digest(folder)
        self.write("skills/demo/scripts/__pycache__/a.cpython-314.pyc", "x")
        self.write("skills/demo/old.pyc", "x")
        self.assertEqual(content_digest(folder), before)

    def test_a_rule_with_paths_is_a_rule_also_with_a_name_and_a_description(self):
        rule = self.write("rules/zig.md", "---\nname: zig\ndescription: Zig rules.\npaths: src/**\n---\nName each test.\n")
        target = resolve_target(str(rule))
        self.assertEqual((target.name, target.kind, target.paths), ("zig", "rule", ("src/**",)))

    def test_the_generator_reads_the_references_and_the_step_map(self):
        folder = self.demo_skill()
        self.write("skills/demo/graph/logic.yaml", "kind: procedure\n")
        text = material(resolve_target(str(folder)), 100_000)
        for part in ("Write the test first", "Name the test after the behavior", "kind: procedure"):
            self.assertIn(part, text)

    def test_material_over_the_limit_names_the_files_it_left_out(self):
        text = material(resolve_target(str(self.demo_skill())), 150)
        self.assertNotIn("Name the test after", text)
        self.assertRegex(text, r"(?i)left out.*references/more\.md")

    def test_the_start_files_of_the_judge_begin_with_the_shortest_and_name_the_others(self):
        self.write("start/long.md", "long " * 100)
        self.write("start/short.md", "short")
        text = start_files({"mid.md": "middle " * 5, "short.md": "newer"}, self.tmp / "start", 200)
        self.assertLess(text.index("newer"), text.index("middle"))
        self.assertNotIn("long long", text)
        self.assertRegex(text, r"(?i)left out.*long\.md$")
        self.assertEqual(start_files({}, None, 200), "")

    def test_a_path_that_does_not_exist_is_refused(self):
        with self.assertRaisesRegex(ComplyError, "nothing.md"):
            resolve_target(str(self.tmp / "nothing.md"))

    def test_a_skill_with_a_link_inside_is_refused(self):
        folder = self.demo_skill()
        (folder / "link.md").symlink_to("/etc/hosts")
        with self.assertRaisesRegex(ComplyError, "link.md"):
            resolve_target(str(folder))


class CatalogTest(TempCase):
    def setUp(self):
        super().setUp()
        self.installed = self.demo_skill()
        program = self.write("bin/horch", f'''#!/bin/sh
case "$*" in
  "skills path demo") echo "{self.installed}" ;;
  *) echo "unknown skill" >&2; exit 1 ;;
esac
''')
        program.chmod(0o755)
        change = mock.patch.dict(os.environ, {"PATH": f"{program.parent}{os.pathsep}{os.environ['PATH']}"})
        change.start()
        self.addCleanup(change.stop)

    def resolve_in(self, project, skill_id="demo"):
        (self.tmp / project).mkdir(exist_ok=True)
        with contextlib.chdir(self.tmp / project):
            return resolve_target(skill_id)

    def test_an_id_with_no_skill_in_the_current_folder_measures_the_installed_horch(self):
        target = self.resolve_in("empty")
        self.assertEqual((target.name, target.kind, target.path, target.digest), ("demo", "skill", self.installed, content_digest(self.installed)))
        with self.assertRaisesRegex(ComplyError, "unknown skill"):
            self.resolve_in("empty", "other")

    def test_an_id_measures_the_edited_files_of_the_project(self):
        for place in ("skills/demo", ".claude/skills/demo"):
            with self.subTest(place):
                project = "p" + place.replace("/", "-")
                self.write(f"{project}/{place}/SKILL.md", "---\nname: demo\ndescription: Edited.\n---\nEdited text.\n")
                target = self.resolve_in(project)
                self.assertEqual(target.path, self.tmp / project / place)
                self.assertEqual(target.digest, content_digest(target.path))
                self.assertNotEqual(target.digest, content_digest(self.installed))

    def test_a_folder_with_the_name_of_the_id_and_no_skill_in_it_does_not_hide_the_skill(self):
        (self.tmp / "same/demo").mkdir(parents=True)
        self.assertEqual(self.resolve_in("same").path, self.installed)
        self.write("same/skills/demo/SKILL.md", "---\nname: demo\n---\nText.\n")
        self.assertEqual(self.resolve_in("same").path, self.tmp / "same/skills/demo")

    def test_a_skill_folder_beside_the_caller_wins_over_the_id_of_the_same_name(self):
        self.write("beside/demo/SKILL.md", "---\nname: demo\n---\nText.\n")
        self.assertEqual(self.resolve_in("beside").path, self.tmp / "beside/demo")

    def test_a_new_skill_of_the_project_has_an_id(self):
        self.write("new/skills/fresh/SKILL.md", "---\nname: fresh\n---\nText.\n")
        self.assertEqual(self.resolve_in("new", "fresh").path, self.tmp / "new/skills/fresh")


class LoadedTest(TempCase):
    def loaded(self, *calls):
        return was_loaded(resolve_target(str(self.demo_skill())), read_stream("\n".join(map(json.dumps, calls)), "/h/a"))

    def test_the_skill_tool_or_a_read_of_the_skill_file_counts(self):
        self.assertTrue(self.loaded(tool_use("1", "Skill", {"skill": "demo"})))
        self.assertTrue(self.loaded(tool_use("1", "Read", {"file_path": "/s/.claude/skills/demo/SKILL.md"})))

    def shown(self, command, output):
        return self.loaded(tool_use("1", "Bash", {"command": command}), tool_result("1", output))

    def test_a_command_that_prints_the_skill_text_counts(self):
        self.assertTrue(self.shown("horch skills read demo", DEMO_SKILL + "\n--- STEP MAP (demo) ---\n"))
        numbered = "".join(f"{number}\t{line}\n" for number, line in enumerate(DEMO_SKILL.splitlines(), start=1))
        self.assertTrue(self.shown("cat -n .claude/skills/demo/SKILL.md", numbered))

    def test_a_command_that_only_names_the_skill_file_does_not_count(self):
        for command, output in (("ls .claude/skills/demo/SKILL.md", ".claude/skills/demo/SKILL.md"), ("grep -n Demo .claude/skills/demo/SKILL.md", "6:# Demo"), ("horch skills read demo", "error")):
            with self.subTest(command):
                self.assertFalse(self.shown(command, output))

    def test_another_skill_does_not_count(self):
        self.assertFalse(self.loaded(tool_use("1", "Skill", {"skill": "demo-two"}), tool_use("2", "Bash", {"command": "echo demo"})))


class RuleLoadedTest(TempCase):
    def loaded(self, front, *calls, in_session=()):
        rule = self.write("rules/one.md", f"{front}# One\n\nWrite tests.\n")
        stream = "\n".join(json.dumps(tool_use(str(number), *call)) for number, call in enumerate(calls))
        return was_loaded(resolve_target(str(rule)), replace(read_stream(stream, "/h/a"), loaded_files=in_session))

    def front(self, value):
        return f"---\npaths:{value}\n---\n"

    def test_a_rule_with_no_limit_is_always_loaded(self):
        for front in ("", "---\nid: one\n---\n"):
            self.assertIs(self.loaded(front, in_session=None), True)

    def test_the_session_file_proves_that_the_rule_loaded_for_each_form_and_tool(self):
        proof = ("/private/tmp/skc-1/x/work/.claude/rules/one.md",)
        for value in ('"/src/**"', '"**/*.PY"', '"src/**"', '"*.py"', "src/", '"src/[fg]reet.py"', '["**/*.py", "!tests/**"]'):
            for call in (("Read", {"file_path": "/sandbox/work/src/greet.py"}), ("Bash", {"command": "cat src/work/a.py"})):
                with self.subTest(value=value, call=call):
                    self.assertIs(self.loaded(self.front(f" {value}"), call, in_session=proof), True)

    def test_another_rule_in_the_session_file_proves_nothing(self):
        other = ("/private/tmp/skc-1/x/work/.claude/rules/two.md", "/private/tmp/skc-1/x/work/.claude/rules/not-one.md")
        self.assertIs(self.loaded(self.front(' "**/*.zig"'), in_session=other), False)

    def test_a_covered_file_with_no_proof_is_unknown_and_never_no(self):
        for value, path in (("/src/**", "src/greet.py"), ("**/*.PY", "src/greet.py"), ("src/**", "src/work/a.py"), ("SRC/**", "src/greet.py"), ("src", "lib/src/a.py"), ("**/*.py", "src/greet.py")):
            for call in (("Read", {"file_path": f"/sandbox/work/{path}"}), ("Bash", {"command": f"cat {path}"})):
                with self.subTest(value=value, call=call):
                    self.assertIs(self.loaded(self.front(f' "{value}"'), call), None)

    def test_a_run_with_no_session_file_is_unknown(self):
        self.assertIs(self.loaded(self.front(' "**/*.zig"'), ("Read", {"file_path": "/sandbox/work/a.py"}), in_session=None), None)

    def test_no_covered_file_means_that_the_rule_did_not_load(self):
        calls = (("Read", {"file_path": "/sandbox/work/a.py"}), ("Bash", {"command": "python3 -m unittest a.py"}))
        self.assertIs(self.loaded(self.front('\n  - "**/*.zig"'), *calls), False)
        self.assertIs(self.loaded(self.front('\n  - "**/*.zig"')), False)

    def test_a_call_that_a_real_run_proved_not_to_load_the_rule_stays_no(self):
        cases = (
            ("./src/**", ("Read", {"file_path": "/sandbox/work/src/greet.py"})),
            ("**/*.py", ("Bash", {"command": "grep -rn Hello ."})),
            ("**/*.py", ("Bash", {"command": "python3 -m unittest"})),
            ("**/*.py", ("Bash", {"command": "git ls-files | xargs cat"})),
            ("**/*.py", ("Grep", {"pattern": "Hello"})),
        )
        for value, call in cases:
            with self.subTest(value=value, call=call):
                self.assertIs(self.loaded(self.front(f' "{value}"'), call), False)

    def test_a_subject_that_opens_the_rule_file_has_the_rule(self):
        front, path = self.front('\n  - "**/*.zig"'), "/sandbox/work/.claude/rules/one.md"
        self.assertIs(self.loaded(front, ("Read", {"file_path": path})), True)
        self.assertIs(self.loaded(front, ("Bash", {"command": "cat .claude/rules/one.md"})), None)
        self.assertIs(self.loaded(front, ("Read", {"file_path": path.replace("one", "two")})), False)

    def test_reads_each_form_of_the_list(self):
        forms = ('\n  - "docs/*.md"\n  - "src/**/*.{ts,tsx}"', '\n- docs/*.md\n- src/**/*.{ts,tsx}\nid: one', ' ["docs/*.md", "src/**/*.{ts,tsx}"]', ' "docs/*.md, src/**/*.{ts,tsx}"', " docs/*.md, src/**/*.{ts,tsx}")
        paths = {"src/a.ts": None, "src/x/y/a.tsx": None, "docs/a.md": None, "src/a.js": False, "docs/a.ts": False}
        for form in forms:
            for path, expected in paths.items():
                with self.subTest(form=form, path=path):
                    self.assertIs(self.loaded(self.front(form), ("Read", {"file_path": f"/sandbox/work/{path}"})), expected)

    def test_an_uncertain_case_is_unknown(self):
        cases = {
            "a command names a covered file": ('"**/*.py"', ("Bash", {"command": "cat src/a.py"})),
            "a command uses a wildcard": ('"**/*.py"', ("Bash", {"command": "cat src/*"})),
            "a command uses a wildcard for 1 character": ('"**/*.py"', ("Bash", {"command": "cat src/a.p?"})),
            "a command enters a folder first": ('"/src/**"', ("Bash", {"command": "cd src && cat greet.py"})),
            "a search names the type": ('"**/*.py"', ("Grep", {"pattern": "x", "glob": "*.py"})),
            "a file outside the project": ('"**/*.py"', ("Read", {"file_path": "/sandbox/t/a.py"})),
            "a pattern with no folder on a deep file": ('"*.py"', ("Read", {"file_path": "/sandbox/work/src/a.py"})),
            "a folder with no wildcard": ("src/", ("Read", {"file_path": "/sandbox/work/src/a.py"})),
            "an exception": ('["**/*.py", "!tests/**"]', ("Read", {"file_path": "/sandbox/work/tests/a.py"})),
            "a set of characters": ('"src/[ab].py"', ("Read", {"file_path": "/sandbox/work/src/a.py"})),
            "nested braces": ('"*.{a,{b,c}}"', ("Read", {"file_path": "/sandbox/work/x.b"})),
            "an empty limit": ("", ("Read", {"file_path": "/sandbox/work/x.b"})),
        }
        for name, (value, call) in cases.items():
            with self.subTest(name):
                self.assertIs(self.loaded(self.front(f" {value}"), call), None)


if __name__ == "__main__":
    unittest.main()
