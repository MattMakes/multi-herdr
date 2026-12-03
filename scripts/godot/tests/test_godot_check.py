import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parents[2] / "skills" / "godot-build-verify" / "scripts" / "godot-check.sh"
ENGINE = os.environ.get("GODOT_PATH") or shutil.which("godot")
RED = "\x1b[31m"
RESET = "\x1b[0m"

FAKE = """#!/bin/bash
for a in "$@"; do
  if [ "$a" = --version ]; then echo 4.7.2.stable.fake; exit 0; fi
done
echo "ARGS $*"
if [ -n "${FAKE_LINES:-}" ]; then printf '%b\\n' "$FAKE_LINES"; fi
exit "${FAKE_EXIT:-0}"
"""


class GodotCheckTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name).resolve()
        self.engine = root / "fake-godot"
        self.engine.write_text(FAKE)
        self.engine.chmod(self.engine.stat().st_mode | stat.S_IXUSR)
        subprocess.run([str(self.engine), "warm", "--version"], capture_output=True, check=False)
        self.project = root / "project"
        self.project.mkdir()
        (self.project / "project.godot").write_text("config_version=5\n")

    def tearDown(self):
        self.tmp.cleanup()

    def run_check(self, *args, lines="", code=0):
        env = {k: v for k, v in os.environ.items() if k not in ("CODEX_SANDBOX", "GODOT_MONO_PATH")}
        env.update(GODOT_PATH=str(self.engine), FAKE_LINES=lines, FAKE_EXIT=str(code))
        return subprocess.run(["bash", str(SCRIPT), *args], cwd=self.project, env=env,
                              capture_output=True, text=True, timeout=60, check=False)

    def test_script_is_executable(self):
        self.assertTrue(os.access(SCRIPT, os.X_OK), SCRIPT)

    def test_clean_run_exits_0(self):
        r = self.run_check()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("--import", r.stdout)

    def test_no_project_exits_2(self):
        (self.project / "project.godot").unlink()
        r = self.run_check()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_godot_check_catches_script_error_on_zero_exit(self):
        (self.project / "a.gd").write_text("extends Node\n")
        for line in ("SCRIPT ERROR: Parse Error: x", "Parse Error: bad", "ERROR: Failed to load script", "Nothing was run"):
            r = self.run_check(lines=f"{RED}{line}{RESET}", code=0)
            self.assertEqual(r.returncode, 3, line + r.stdout + r.stderr)

    def test_godot_check_strips_ansi_gut_errors(self):
        (self.project / ".gutconfig.json").write_text("{}\n")
        r = self.run_check(lines=f"{RED}No{RESET} tests\n\x1b[1;31mNothing\x1b[0m was run", code=0)
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        r = self.run_check(lines="\x1b[33mNothing was run\x1b[0m", code=0)
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)

    def test_pattern_split_by_ansi_is_found(self):
        r = self.run_check(lines=f"SCRIPT{RED} ERROR{RESET}: x")
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)

    def test_non_zero_engine_exit_passes_through(self):
        r = self.run_check(code=1)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)

    def test_parse_check_loads_the_project_after_the_import(self):
        r = self.run_check()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn("--check-only", r.stdout)
        checker = self.project / ".godot" / "horch-home" / "parse_check.gd"
        self.assertIn("extends SceneTree", checker.read_text())
        self.assertIn(f"-s {checker} -- --skip=addons", r.stdout)
        self.assertLess(r.stdout.index("--import"), r.stdout.index("parse_check.gd"))

    def test_gut_runs_when_configured_or_flagged(self):
        r = self.run_check()
        self.assertNotIn("gut_cmdln", r.stdout)
        r = self.run_check("--gut")
        self.assertIn("gut_cmdln", r.stdout)
        (self.project / ".gutconfig.json").write_text("{}\n")
        r = self.run_check()
        self.assertIn("-s res://addons/gut/gut_cmdln.gd -gconfig=res://.gutconfig.json", r.stdout)
        self.assertNotIn("-gdir", r.stdout)

    def test_gut_without_a_config_gets_the_test_directory(self):
        gut = self.project / "addons" / "gut"
        gut.mkdir(parents=True)
        (gut / "gut_cmdln.gd").write_text("extends SceneTree\n")
        for folders, want in (([], "res://test"), (["tests"], "res://tests"),
                              (["test"], "res://test,res://tests")):
            for folder in folders:
                (self.project / folder).mkdir()
            r = self.run_check()
            self.assertIn(f"-gdir={want} -ginclude_subdirs -gexit -gdisable_colors\n", r.stdout)
            self.assertNotIn("-gconfig", r.stdout)


@unittest.skipUnless(ENGINE, "no Godot engine")
class GodotCheckEngineTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.project = Path(self.tmp.name).resolve()
        self.write("project.godot", '''config_version=5
[application]
config/name="t"
[autoload]
Glob="*res://glob.gd"
''')
        self.write("glob.gd", "extends Node\nvar x := 1\n")
        self.write("user.gd", "extends Node\nfunc f() -> int:\n\treturn Glob.x + Other.y()\n")
        self.write("other.gd", "class_name Other\nstatic func y() -> int:\n\treturn 2\n")

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name, text):
        path = self.project / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def run_check(self):
        env = {k: v for k, v in os.environ.items() if k not in ("CODEX_SANDBOX", "GODOT_MONO_PATH")}
        env["GODOT_PATH"] = ENGINE
        return subprocess.run(["bash", str(SCRIPT)], cwd=self.project, env=env,
                              capture_output=True, text=True, timeout=240, check=False)

    def test_a_project_with_an_autoload_passes(self):
        self.write("addons/x/skip.gd", "extends Node\nfunc f() -> int:\n\treturn missing\n")
        r = self.run_check()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("PARSE_CHECK checked=3 failed=0", r.stdout)

    def test_an_autoload_that_needs_the_main_scene_passes(self):
        self.write("glob.gd", "extends Node\nvar x := 1\nfunc _ready() -> void:\n"
                              "\tprint(get_tree().current_scene.name)\n")
        r = self.run_check()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("PARSE_CHECK checked=3 failed=0", r.stdout)

    def test_a_broken_script_fails(self):
        self.write("bad.gd", "extends Node\nfunc f() -> int:\n\treturn missing\n")
        r = self.run_check()
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        self.assertIn("PARSE_CHECK FAIL res://bad.gd", r.stdout)


if __name__ == "__main__":
    unittest.main()
