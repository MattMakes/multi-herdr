"""Tests for scripts/deadcode/dead_lint.py. Run: python3 -m unittest discover -s scripts/deadcode/tests"""

import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import dead_lint
from dead_lint import Finding

LIB = "crates/core/src/lib.rs"
CORE = {LIB: "pub mod a;\n"}


def found(files):
    return [(f.rule, f.path, f.name) for f in dead_lint.all_findings(files)]


class RustRules(unittest.TestCase):
    def test_a_pub_item_nothing_names_is_unused(self):
        files = {**CORE, "crates/core/src/a.rs": "pub fn lonely() {}\npub fn used() {}\nfn f() { used(); }\n"}
        self.assertEqual(found(files), [("rust-unused", "crates/core/src/a.rs", "lonely")])

    def test_a_use_in_another_crate_keeps_it(self):
        files = {
            **CORE,
            "crates/core/src/a.rs": "pub fn shared() {}\n",
            "crates/cli/src/main.rs": "fn main() { core::a::shared(); }\n",
        }
        self.assertEqual(found(files), [])

    def test_a_use_only_in_tests_is_test_only(self):
        in_file = "pub fn seam() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() { super::seam(); }\n}\n"
        self.assertEqual(
            found({**CORE, "crates/core/src/a.rs": in_file}),
            [("rust-test-only", "crates/core/src/a.rs", "seam")],
        )
        outside = {
            **CORE,
            "crates/core/src/a.rs": "pub fn seam() {}\n",
            "crates/core/tests/it.rs": "#[test]\nfn t() { core::a::seam(); }\n",
        }
        self.assertEqual(found(outside), [("rust-test-only", "crates/core/src/a.rs", "seam")])

    def test_a_cfg_test_module_in_its_own_file_is_test_code(self):
        files = {
            **CORE,
            "crates/core/src/a.rs": "pub fn seam() {}\n#[cfg(test)]\nmod tests;\n",
            "crates/core/src/a/tests.rs": "#[test]\nfn t() { super::seam(); }\n",
        }
        self.assertEqual(found(files), [("rust-test-only", "crates/core/src/a.rs", "seam")])

    def test_a_cfg_test_item_is_not_judged(self):
        src = "#[cfg(test)]\npub fn helper() -> [u8; 2] {\n    [0; 2]\n}\npub fn used() {}\nfn f() { used(); }\n"
        self.assertEqual(found({**CORE, "crates/core/src/a.rs": src}), [])

    def test_a_name_in_a_string_or_an_attribute_is_a_use(self):
        src = 'pub fn fallback() -> u8 { 0 }\n#[serde(default = "fallback")]\nstruct S;\n'
        self.assertEqual(found({**CORE, "crates/core/src/a.rs": src}), [])

    def test_an_impl_header_alone_does_not_keep_a_type(self):
        src = "pub struct Orphan;\nimpl Orphan {\n    fn f(&self) {}\n}\n"
        self.assertEqual(found({**CORE, "crates/core/src/a.rs": src}), [("rust-unused", "crates/core/src/a.rs", "Orphan")])

    def test_private_and_crate_visible_items_are_left_to_the_compiler(self):
        src = "fn private() {}\npub(crate) fn inner() {}\n"
        self.assertEqual(found({**CORE, "crates/core/src/a.rs": src}), [])

    def test_a_binary_crate_is_left_to_the_compiler(self):
        self.assertEqual(found({"crates/cli/src/main.rs": "pub fn lonely() {}\nfn main() {}\n"}), [])

    def test_a_test_crate_counts_its_own_tests_as_uses(self):
        files = {
            "crates/horch-e2e/src/lib.rs": "pub fn harness() {}\npub fn lonely() {}\n",
            "crates/horch-e2e/tests/it.rs": "#[test]\nfn t() { horch_e2e::harness(); }\n",
        }
        self.assertEqual(found(files), [("rust-unused", "crates/horch-e2e/src/lib.rs", "lonely")])

    def test_an_unused_helper_under_a_blanket_allow_is_found(self):
        support = "#![allow(dead_code)]\npub fn used() {}\npub fn lonely() {}\n"
        files = {
            "crates/core/tests/support/mod.rs": support,
            "crates/core/tests/it.rs": "mod support;\n#[test]\nfn t() { support::used(); }\n",
        }
        blanket = "#![allow(dead_code)]"
        self.assertEqual(
            found(files),
            [
                ("rust-unused", "crates/core/tests/support/mod.rs", "lonely"),
                ("suppression", "crates/core/tests/support/mod.rs", blanket),
            ],
        )

    def test_each_dead_code_allow_is_a_suppression(self):
        src = (
            "#[allow(dead_code)]\nfn a() {}\n#[cfg_attr(not(unix), allow(unused_imports))]\nuse x::y;\n"
            '#[allow(clippy::too_many_arguments)]\nfn b() {}\nconst S: &str = "#[allow(dead_code)]";\n'
        )
        self.assertEqual(
            found({"crates/cli/src/main.rs": src}),
            [
                ("suppression", "crates/cli/src/main.rs", "#[allow(dead_code)]"),
                ("suppression", "crates/cli/src/main.rs", "#[cfg_attr(not(unix), allow(unused_imports))]"),
            ],
        )


A = "crates/core/src/a.rs"
B = "crates/core/src/b.rs"
MAIN = "crates/cli/src/main.rs"


def rust(a, b="", main="", test=""):
    return {**CORE, A: a, B: b, MAIN: main, "crates/core/tests/it.rs": test}


class SharedNames(unittest.TestCase):
    def test_an_associated_function_is_compared_with_its_type(self):
        files = rust(
            "pub struct App;\nimpl App {\n    pub fn new() -> App { App }\n    pub fn load() -> App { App }\n}\n",
            main="fn main() { core::a::App::load(); Vec::<u8>::new(); String::new(); }\n",
            test="fn t() { core::a::App::new(); }\n",
        )
        self.assertEqual(found(files), [("rust-test-only", A, "new")])

    def test_a_field_or_a_variable_is_not_a_use_of_a_method(self):
        files = rust(
            "pub struct Log { written: u64 }\nimpl Log {\n    pub fn written(&self) -> u64 { self.written }\n}\n",
            main="fn main() { let written = 1; show(written); let l: core::a::Log = make(); l.written; }\n",
            test="fn t(l: core::a::Log) { l.written(); }\n",
        )
        self.assertEqual(found(files), [("rust-test-only", A, "written")])

    def test_a_method_call_with_another_number_of_arguments_is_not_a_use(self):
        timing = "pub struct Timing;\nimpl Timing {\n    pub fn phase(&self, name: &str) -> u64 { 0 }\n}\n"
        call = "fn main() { let t: core::a::Timing = make(); row.phase(%s); }\n"
        self.assertEqual(found(rust(timing, main=call % "")), [("rust-unused", A, "phase")])
        self.assertEqual(found(rust(timing, main=call % '"read"')), [])
        self.assertEqual(found(rust(timing, main=call % "|a, b| a")), [])

    def test_a_free_function_is_compared_with_its_module(self):
        files = rust(
            "pub fn scan() {}\nfn run() { let mut scan = Scanner; scan.run(); }\n",
            "fn scan() {}\nfn run() { scan(); }\n",
            test="fn t() { core::a::scan(); }\n",
        )
        self.assertEqual(found(files), [("rust-test-only", A, "scan")])

    def test_an_import_of_the_name_from_another_module_is_not_a_use(self):
        files = rust("pub fn scan() {}\n", "pub fn scan() {}\n", main="use core::b::{other, scan};\nfn main() { scan(); }\n")
        self.assertEqual(found(files), [("rust-unused", A, "scan")])

    def test_each_way_to_reach_an_item_is_a_use(self):
        app = "pub struct App;\nimpl App {\n    pub fn open(&self) {}\n    pub fn new() -> App { App }\n}\npub fn scan() {}\npub const LIMIT: u8 = 1;\n"
        inside = "impl App {\n    fn f() { Self::new().open(); scan(); LIMIT; }\n}\n"
        ways = {
            "Self and the own file": rust(app + inside),
            "a renamed type and a path as a value": rust(
                app, main="use core::a::{App as Shell, LIMIT};\nfn main() { Shell::new(); map(Shell::open); map(core::a::scan); }\n"
            ),
            "a glob import": rust(app, main="use core::a::*;\nfn main() { App::new().open(); scan(); LIMIT; }\n"),
            "a macro of the workspace": rust(
                app, main="macro_rules! call { ($f:ident) => { x.$f() } }\nfn main() { call!(open); call!(new); call!(scan); call!(LIMIT); call!(App); }\n"
            ),
            "a format string and an attribute": rust(
                app, main='use core::a::App;\n#[arg(default = App::new, f = core::a::scan)]\nfn main() { print!("{LIMIT}"); a.open(); }\n'
            ),
        }
        for way, files in ways.items():
            with self.subTest(way):
                self.assertEqual(found(files), [])


class ReachedItems(unittest.TestCase):
    HOST = "pub struct Host;\nimpl Host {\n    pub fn report(&self, p: &str) { self.app.report(p) }\n}\npub fn host() -> Host { Host }\n"
    APP = "pub struct App;\nimpl App {\n    pub fn report(&self, p: &str) {}\n}\npub fn app() -> App { App }\n"
    USED = "use core::{a::host, b::app};\nfn main() { host(); app(); }\n"

    def test_a_method_that_only_an_unused_method_calls_is_unused(self):
        self.assertEqual(
            found(rust(self.HOST, self.APP, main=self.USED)),
            [("rust-unused", A, "report"), ("rust-unused", B, "report")],
        )

    def test_a_caller_of_the_outer_method_keeps_both(self):
        self.assertEqual(found(rust(self.HOST, self.APP, main=self.USED + 'fn f() { host().report("x"); }\n')), [])

    def test_2_items_that_only_call_each_other_are_unused(self):
        files = rust("pub fn ping() { crate::b::pong() }\n", "pub fn pong() { crate::a::ping() }\n")
        self.assertEqual(found(files), [("rust-unused", A, "ping"), ("rust-unused", B, "pong")])

    def test_a_helper_that_a_used_item_of_a_test_crate_calls_is_not_reported(self):
        files = {
            "crates/horch-e2e/src/lib.rs": "pub fn harness() { helper(); core::a::seam(); }\npub fn helper() {}\n",
            "crates/horch-e2e/tests/it.rs": "#[test]\nfn t() { horch_e2e::harness(); }\n",
        }
        self.assertEqual(found({**rust("pub fn seam() {}\n"), **files}), [("rust-unused", A, "seam")])

    def test_an_item_that_only_a_kept_item_calls_is_not_reported(self):
        files = rust("pub fn seam() { crate::b::inner() }\n", "pub fn inner() {}\n", test="fn t() { core::a::seam(); }\n")
        keep = [{"rule": "rust-test-only", "path": A, "name": "seam", "reason": "why"}]
        self.assertEqual([f.name for f in dead_lint.all_findings(files)], ["seam", "inner"])
        self.assertEqual([f.name for f in dead_lint.all_findings(files, keep)], ["seam"])


class ScriptRules(unittest.TestCase):
    def test_a_python_name_that_appears_once_is_unused(self):
        src = "LIMIT = 3\nSPARE = 4\n\n\ndef used():\n    return LIMIT\n\n\ndef lonely():\n    return used()\n"
        self.assertEqual(
            found({"skills/s/scripts/tool.py": src}),
            [("script-unused", "skills/s/scripts/tool.py", "SPARE"), ("script-unused", "skills/s/scripts/tool.py", "lonely")],
        )

    def test_a_mention_in_any_tracked_text_is_a_use(self):
        files = {"skills/s/scripts/tool.py": "def entry():\n    pass\n", "skills/s/SKILL.md": "Call `entry()`.\n"}
        self.assertEqual(found(files), [])

    def test_dispatch_names_hooks_and_tests_are_not_judged(self):
        src = (
            "def on_token():\n    pass\n\n\ndef visit_Name():\n    pass\n\n\ndef main():\n    pass\n\n\n"
            "def test_it():\n    pass\n\n\nclass C:\n    def __repr__(self):\n        return ''\n\n\nC()\n"
        )
        self.assertEqual(found({"skills/s/scripts/tool.py": src}), [])

    def test_test_files_and_copied_files_are_not_read_as_definitions(self):
        files = {
            dead_lint.RUNNER: "python3 -m unittest discover -s skills/s/tests\n",
            "skills/s/tests/test_tool.py": "class Anything:\n    pass\n",
            "skills/s/scripts/upstream.py": "def lonely():\n    pass\n",
            "skills/copied.json": json.dumps({"skills": [{"name": "s", "copied_files": ["scripts/upstream.py"]}]}),
        }
        self.assertEqual(found(files), [])

    def test_gdscript_and_javascript(self):
        files = {
            "skills/s/assets/a.gd": "func lonely() -> void:\n\tpass\n\n\nfunc _ready() -> void:\n\tused()\n\n\nfunc used() -> void:\n\tpass\n",
            "skills/s/scripts/a.mjs": "export const SPARE = 1;\nexport function used() {}\nused();\n",
        }
        self.assertEqual(
            found(files),
            [("script-unused", "skills/s/assets/a.gd", "lonely"), ("script-unused", "skills/s/scripts/a.mjs", "SPARE")],
        )


class FileRules(unittest.TestCase):
    def test_the_unnamed_fixture_among_named_ones_is_unused(self):
        files = {
            "crates/core/tests/fixtures/probes/alpha-ok.json": "{}",
            "crates/core/tests/fixtures/probes/beta-ok.json": "{}",
            "crates/core/tests/fixtures/probes/gamma-day.json": "{}",
            "crates/core/tests/fixtures/probes/delta-left.json": "{}",
            "crates/core/tests/it.rs": 'fn t() { read("probes/alpha-ok.json"); read("beta-ok"); read(&format!("probes/gamma-{name}.json")); }\n',
        }
        self.assertEqual(
            found(files),
            [("fixture-unused", "crates/core/tests/fixtures/probes/delta-left.json", "delta-left.json")],
        )

    def test_a_directory_read_as_a_whole_is_not_judged(self):
        files = {
            "crates/core/tests/fixtures/corpus/one.md": "",
            "crates/core/tests/fixtures/corpus/two.md": "",
            "crates/core/tests/it.rs": 'fn t() { for f in read_dir("tests/fixtures/corpus") {} }\n',
        }
        self.assertEqual(found(files), [])

    def test_a_test_file_outside_the_runner_is_unlisted(self):
        files = {
            dead_lint.RUNNER: "python3 -m unittest discover -s scripts/a/tests\nnode --test crates/x/ui-tests/*.test.mjs\n",
            "scripts/a/tests/test_a.py": "",
            "scripts/a/tests/fixtures/repo/test_sample.py": "",
            "crates/x/ui-tests/shell.test.mjs": "",
            "skills/s/scripts/test_tool.py": "",
        }
        self.assertEqual(found(files), [("suite-unlisted", "skills/s/scripts/test_tool.py", "test_tool.py")])

    def test_a_test_file_that_the_runner_finds_by_name_is_listed(self):
        files = {
            dead_lint.RUNNER: "find tests/skills -name 'test_*.py'\nstep_if_changed \"tests/skills/$id\"\n",
            "tests/skills/new/test_new.py": "",
            "tests/skills/lanes/depth/test_depth.py": "",
        }
        self.assertEqual(found(files), [])

    def test_a_test_file_that_the_find_of_the_runner_does_not_match_is_unlisted(self):
        files = {
            dead_lint.RUNNER: "find tests/skills -name 'test_*.py'\nstep_if_changed \"tests/skills/$id\"\n",
            "tests/skills/new/new_test.py": "",
            "tests/skills/new/page.test.mjs": "",
        }
        self.assertEqual([path for _, path, _ in found(files)], ["tests/skills/new/new_test.py", "tests/skills/new/page.test.mjs"])


class TrackedFiles(unittest.TestCase):
    def test_the_seed_projects_of_the_workflow_fires_are_not_read(self):
        dead_test = "export function lonely() {}\n"
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            subprocess.run(["git", "init", "-q", folder], check=True)
            for rel in ("scripts/live/workflows/tiny/test/a.test.mjs", "scripts/live/a.test.mjs"):
                (root / rel).parent.mkdir(parents=True, exist_ok=True)
                (root / rel).write_text(dead_test)
            read = dead_lint.read_tracked(root)
        self.assertEqual({path for _, path, _ in found(read)}, {"scripts/live/a.test.mjs"})


class Keep(unittest.TestCase):
    FOUND = [Finding("rust-unused", "a.rs", "lonely", 3), Finding("rust-test-only", "fake.rs", "Fake", 1)]

    def entry(self, rule, path, name, reason="why"):
        return {"rule": rule, "path": path, "name": name, "reason": reason}

    def test_a_kept_finding_passes_and_the_rest_stay_open(self):
        left, problems = dead_lint.judge(self.FOUND, [self.entry("rust-unused", "a.rs", "lonely")])
        self.assertEqual([f.name for f in left], ["Fake"])
        self.assertEqual(problems, [])

    def test_a_star_keeps_every_finding_of_the_rule_in_the_file(self):
        left, problems = dead_lint.judge(self.FOUND, [self.entry("rust-test-only", "fake.rs", "*")])
        self.assertEqual([f.name for f in left], ["lonely"])
        self.assertEqual(problems, [])

    def test_an_entry_that_matches_nothing_is_a_problem(self):
        _, problems = dead_lint.judge(self.FOUND, [self.entry("rust-unused", "a.rs", "gone")])
        self.assertEqual(problems, ["keep entry rust-unused a.rs gone matches nothing now: remove it"])

    def test_an_entry_needs_a_reason_and_is_listed_once(self):
        _, problems = dead_lint.judge(self.FOUND, [self.entry("rust-unused", "a.rs", "lonely", " ")])
        self.assertEqual(len(problems), 1)
        self.assertIn("lacks reason", problems[0])
        twice = [self.entry("rust-unused", "a.rs", "lonely")] * 2
        _, problems = dead_lint.judge(self.FOUND, twice)
        self.assertEqual(problems, ["keep entry rust-unused a.rs lonely is listed twice"])


class ThisRepository(unittest.TestCase):
    def test_the_repository_passes_its_own_check(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = dead_lint.main(["check"])
        self.assertEqual(code, 0, out.getvalue())


if __name__ == "__main__":
    unittest.main()
