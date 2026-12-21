from pathlib import Path
import tempfile
import unittest

from history_repo import git
from support import read_json, run_tool, script_module

shape = script_module("shape")
rust_adapter = script_module("rust_adapter")

ROSTER = """pub struct Roster;

impl Roster {
    pub fn get(&self, name: &str) -> u32 {
        self.lookup(name)
    }

    pub fn base(&self) -> u32 {
        self.map.get_base()
    }

    fn lookup(&self, name: &str) -> u32 {
        name.len() as u32
    }

    fn describe(&self) -> u32 {
        self.lookup("x")
    }

    pub fn build() -> Roster {
        Roster
    }
}

fn read(path: &str) -> u32 {
    path.len() as u32
}
"""

USES = """fn method_on_a_map(map: &Map) -> u32 {
    map.get("x")
}

fn makes_a_roster() -> Roster {
    Roster::build()
}

fn makes_a_vector() -> Vec<u32> {
    Vec::build()
}

struct Other;

impl Other {
    fn describe(&self) -> u32 {
        self.lookup("y")
    }

    fn lookup(&self, name: &str) -> u32 {
        read(name)
    }
}
"""

TRAITS = """trait Draw {
    fn paint(&self) -> u32 {
        self.shade()
    }
    fn shade(&self) -> u32 {
        1
    }
}

struct Dot;

impl Draw for Dot {
    fn shade(&self) -> u32 {
        2
    }
}

fn paints<T: Draw>(shape: T) -> u32 {
    T::shade(&shape)
}
"""


def rows_of(**sources):
    records = [r for name, text in sources.items() for r in rust_adapter.extract_functions(text, f"src/{name}.rs")]
    return shape.fan_in(records)


class CallerCountTest(unittest.TestCase):
    def setUp(self):
        self.rows = rows_of(roster=ROSTER, uses=USES)

    def callers(self, key):
        return self.rows[f"src/{key}"]["callers"]

    def test_a_method_call_on_an_unknown_receiver_makes_the_count_unknown(self):
        self.assertEqual(self.callers("roster.rs::Roster::get"), "unknown")

    def test_a_self_call_counts_only_for_the_type_of_the_impl_block(self):
        self.assertEqual(self.rows["src/roster.rs::Roster::lookup"]["caller_ids"],
                         ["src/roster.rs::Roster::describe", "src/roster.rs::Roster::get"])
        self.assertEqual(self.callers("uses.rs::Other::lookup"), 1)

    def test_a_type_path_call_counts_only_for_that_type(self):
        self.assertEqual(self.rows["src/roster.rs::Roster::build"]["caller_ids"], ["src/uses.rs::makes_a_roster"])

    def test_a_free_call_counts_for_the_free_function(self):
        self.assertEqual(self.callers("roster.rs::read"), 1)

    def test_a_method_call_never_counts_for_a_free_function(self):
        rows = rows_of(a="fn push(x: u32) -> u32 { x }\n", b="fn f(v: &mut Vec<u32>) { v.push(1); }\n")
        self.assertEqual(rows["src/a.rs::push"]["callers"], 0)

    def test_a_module_path_that_does_not_name_the_module_makes_the_count_unknown(self):
        rows = rows_of(a="fn read(x: u32) -> u32 { x }\n", b="fn f() { fs::read(1); }\n")
        self.assertEqual(rows["src/a.rs::read"]["callers"], "unknown")
        known = rows_of(a="fn read(x: u32) -> u32 { x }\n", b="fn f() { a::read(1); }\n")
        self.assertEqual(known["src/a.rs::read"]["callers"], 1)

    def test_a_file_that_defines_the_name_itself_does_not_call_the_other_file(self):
        rows = rows_of(a="pub fn row() -> u32 { 1 }\n", b="fn row() -> u32 { 2 }\nfn f() -> u32 { row() }\n")
        self.assertEqual((rows["src/a.rs::row"]["callers"], rows["src/b.rs::row"]["callers"]), (0, 1))

    def test_a_turbofish_call_is_a_call(self):
        rows = rows_of(a="fn make<T>() -> T { todo!() }\nfn f() -> u32 { make::<u32>() }\n")
        self.assertEqual(rows["src/a.rs::make"]["callers"], 1)

    def test_a_call_that_a_trait_can_dispatch_makes_the_count_unknown(self):
        rows = rows_of(draw=TRAITS)
        self.assertEqual(rows["src/draw.rs::Dot::shade"]["callers"], "unknown")

    def test_the_guard_still_sees_each_name_match(self):
        self.assertEqual(self.rows["src/roster.rs::Roster::get"]["name_matches"], 1)


LIB = """pub struct Facts;

impl Facts {
    pub fn facts(&self) -> u32 {
        self.inner.as_ref()
    }

    pub fn tested(&self) -> u32 {
        self.inner.as_mut()
    }
}

pub fn relay(value: u32) -> u32 {
    double(value)
}

pub fn alone(value: u32) -> u32 {
    double(value)
}

fn double(value: u32) -> u32 {
    value * 2
}
"""

APP = """fn main() {
    facts::relay(1);
    facts.facts();
}
"""

API_TEST = """fn check() {
    facts::alone(1);
}
"""


class WorkspaceCallerTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.temp.name)
        files = {"facts/src/lib.rs": LIB, "app/src/main.rs": APP, "app/tests/api.rs": API_TEST}
        for path, text in files.items():
            (cls.root / path).parent.mkdir(parents=True, exist_ok=True)
            (cls.root / path).write_text(text)
        git(cls.root, "init", "-q", "-b", "main")
        git(cls.root, "add", "-A")
        git(cls.root, "commit", "-q", "-m", "base", step=1)
        for args in (
            ["sweep1", "--file", "facts/src/lib.rs", "--scope", "facts/src", "--out", "s1.json"],
            ["sweep2", "--sweep1", "s1.json", "--repo", ".", "--out", "s2.json"],
            ["report", "--input", "s2.json", "--out", "report.md"],
        ):
            done = run_tool(*args, cwd=cls.root)
            assert done.returncode == 0, done.stderr

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def m7(self, output, name):
        found = read_json(self.root / output)["candidates"]
        return next(c["evidence"]["m7"] for c in found if c["type"] == "pass_through" and c["function"] == name)

    def test_sweep2_counts_a_caller_outside_the_scope(self):
        row = self.m7("s2.json", "relay")
        self.assertEqual((row["callers"], row["searched"]), (1, "workspace"))

    def test_a_method_call_outside_the_scope_makes_the_count_unknown(self):
        self.assertEqual(self.m7("s2.json", "Facts::facts")["callers"], "unknown")

    def test_a_caller_in_a_test_file_is_counted_apart(self):
        row = self.m7("s2.json", "alone")
        self.assertEqual((row["callers"], row["test_callers"]), (0, 1))

    def test_sweep1_says_that_it_searched_the_scope_only(self):
        row = self.m7("s1.json", "relay")
        self.assertEqual((row["callers"], row["searched"]), (0, "scope"))

    def test_the_report_names_where_it_searched(self):
        text = (self.root / "report.md").read_text()
        self.assertIn("0 callers in the workspace, and 1 in test code", text)
        self.assertIn("callers unknown", text)


if __name__ == "__main__":
    unittest.main()
