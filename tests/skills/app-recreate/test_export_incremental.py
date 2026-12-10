from __future__ import annotations

import fcntl
import hashlib
import http.client
import json
import os
import shutil
import unittest
from contextlib import suppress
from pathlib import Path
from unittest import mock
from urllib.parse import urlsplit

from base import RecreateTestCase, approve_drafts, bind, git, git_repo, write_files
from test_e2e_pipeline import ROW_FIELDS, SCAFFOLD_UNIT, bound_review, committed, file_row, verify_record
from test_gate2_isolation import BUNDLE

from intakelib.recreate import app_domain, export, gate1, gate2, runner, state
from intakelib.task import TaskError

OUTSIDE = {
    "app/cart/totals.py": "def sum_basket_lines(rows):\n    return sum(price * qty for price, qty in rows)\n",
    "app/receipts/printer.py": ("from app.cart.totals import sum_basket_lines\n\n\n"
                                "def render_receipt_block(rows):\n"
                                "    return 'TOTAL %d' % sum_basket_lines(rows)\n"),
    "app/admin/panel.py": "def ban_account_now(user):\n    return {'banned': user}\n",
    "app/reports/weekly.py": "def weekly_revenue_rollup(days):\n    return sum(days)\n",
}
TITLES = {"cart": "Order totals", "receipts": "Receipt slips", "reports": "Weekly rollup"}
DEPENDS = {"cart": [], "receipts": ["cart"], "reports": []}
MODULES = {"cart": "src/basket", "receipts": "src/slips", "reports": "src/rollup"}
MONEY = "src/basket/money.py"
MONEY_TEST = "tests/test_money.py"
CODE = {
    "cart": {MONEY: "def order_total(lines):\n    acc = 0\n    for line in lines:\n"
                    "        acc += line['price_cents'] * line['qty']\n    return acc\n",
             MONEY_TEST: "from basket.money import order_total\n\n\n"
                         "def test_empty():\n    assert order_total([]) == 0\n"},
    "receipts": {"src/slips/layout.py": "from basket.money import order_total\n\n\n"
                                        "def slip(lines):\n    return {'sum': order_total(lines)}\n"},
    "reports": {"src/rollup/week.py": "def week_sum(values):\n    total = 0\n    for v in values:\n"
                                      "        total += v\n    return total\n"},
}
NEW_MONEY = "def order_total(lines):\n    return sum(l['price_cents'] * l['qty'] for l in lines)\n"
SCAFFOLD = {"README.md": "# Shop\n\nAn internal shop app.\n", "pyproject.toml": "[project]\nname = \"shop\"\n"}
RECORD = ".recreate/export-record.json"
CAPS = "capabilities.json"
OUTSIDE_PATH = "app/cart/totals.py"
FIRST = {"cart": "build", "receipts": "build", "reports": "later", "admin": "never"}
SECOND = {"cart": "later", "receipts": "later", "reports": "build", "admin": "never"}
AGAIN = {"cart": "build", "receipts": "later", "reports": "build", "admin": "never"}


def read(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def spec(cap: str, units: dict[str, str], seams: list[dict]) -> dict:
    title, unit = TITLES[cap], units[cap]
    return {
        "spec_id": f"spec-{unit}",
        "unit": {"unit_id": unit, "capability_id": unit, "depends_on": [units[d] for d in DEPENDS[cap]],
                 "wave": 1 if DEPENDS[cap] else 0},
        "title": title,
        "summary": f"The unit gives {title.lower()} for the operator.",
        "behaviors": [{"behavior_id": "b1", "given": "a list of 2 numbers", "when": "the operator asks",
                       "then": "the tool shows the result"}],
        "state_model": {"entities": [], "transitions": [], "invariants": ["The result is never below zero."]},
        "ui_surface": {"screens": []},
        "test_seams": [{"seam_id": "cli", "kind": "cli", "description": "A command prints JSON."}, *seams],
        "unknowns": [],
        "asset_refs": [],
        "public_contract": [],
        "example_payloads": [],
        "scenarios": [{"scenario_id": "two", "title": "The result of 2 numbers", "behavior_ids": ["b1"],
                       "steps": [{"action": "run", "target": "result", "input": {"count": 2}}],
                       "expect": [{"subject": "status", "op": "equals", "value": 0}]}],
        "provenance": {"unit_id": unit},
        "review": {"reviewer": "sanitizer", "status": "approved", "notes": "clean"},
    }


def contract(caps: list[str], units: dict[str, str]) -> dict:
    return {
        "schema_version": 1, "language": "python",
        "modules": [{"module_id": f"mod-{units[c]}", "path": MODULES[c], "units": [units[c]],
                     "purpose": "Holds the code of 1 unit."} for c in caps],
        "shared_types": [], "interfaces": [],
        "test_seams": [{"seam_id": "cli-json", "kind": "cli", "units": sorted(units[c] for c in caps),
                        "description": "Each unit has 1 command that prints JSON."}],
        "asset_wiring": [],
        "commands": {"build": [], "test": [["python3", "-m", "compileall", "-q", "."]]},
        "dependencies": [],
    }


class IncrementalCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.dest = self.tmp / "internal-app"
        self.outside = self.tmp / "outside"
        git_repo(self.outside, OUTSIDE)
        self.seq = 0

    def cli(self, c: Path, command: str, *args: str):
        return self.run_recreate(command, "--task", str(c), *args)

    def must(self, c: Path, command: str, *args: str) -> dict:
        r = self.cli(c, command, *args)
        self.assertEqual(r.returncode, 0, f"{command}: {r.stderr}{r.stdout}")
        return json.loads(r.stdout)

    def task(self, dispositions: dict[str, str]) -> Path:
        c = Path(self.ok("acquire", str(self.outside))["task_dir"])
        for stage in ("capabilities", "graph", "triage"):
            self.must(c, stage)
        self.seq += 1
        decision = write(self.tmp / f"decision-{self.seq}.json", {
            "proceed": True, "target_language": "python", "destination_path": str(self.dest),
            "dependency_policy": "stdlib-only", "capabilities": dispositions,
            "packet_sha256": sha((c / "gate1-packet.json").read_bytes())})
        self.must(c, "gate1", "--decision", str(decision))
        return c

    def build(self, dispositions: dict[str, str], code: dict[str, dict[str, str]] | None = None,
              status: dict[str, str] | None = None, scaffold: dict[str, str] | None = None,
              modes: dict[str, int] | None = None, web: bool = False) -> Path:
        c = self.task(dispositions)
        self.units = {r["capability_id"]: r["clean_id"] for r in read(c / "capabilities.json")["capabilities"]}
        caps = sorted(u for u, d in dispositions.items() if d == "build")
        base = c.parent.parent
        seams = {"cart": [WEB_SEAM]} if web else {}
        drafts = [write(base / "drafts" / c.name / "drafts" / self.unit(cap) / "spec.json",
                        spec(cap, self.units, seams.get(cap, []))) for cap in caps]
        self.must(c, "scan", *map(str, drafts))
        approve_drafts(c, *drafts)
        self.must(c, "handoff", *map(str, drafts))
        k = base / "clean" / c.name
        write(k / "contract.json", contract(caps, self.units))
        self.must(c, "contract")
        if web:
            scenario = {**BUNDLE["scenarios"][0], "units": [self.unit("cart")]}
            bind(c, k / "standin" / "bundle.json", {**BUNDLE, "scenarios": [scenario]})
        files = {**CODE, **(code or {})}
        scaffold = SCAFFOLD if scaffold is None else scaffold
        write_files(k / "out", scaffold)
        for cap in caps:
            unit = self.unit(cap)
            write_files(k / "units" / unit / "out", files[cap])
            for rel, mode in (modes or {}).get(cap, {}).items():
                (k / "units" / unit / "out" / rel).chmod(mode)
        bound_review(c, SCAFFOLD_UNIT)
        bind(c, c / "units" / SCAFFOLD_UNIT / "verify.json",
             verify_record(c.name, SCAFFOLD_UNIT, "passed", [file_row(k, f"out/{rel}") for rel in sorted(scaffold)]))
        for cap in caps:
            unit = self.unit(cap)
            bound_review(c, unit)
            paths = [f"units/{unit}/out/{rel}" for rel in files[cap]] + [f"out/{rel}" for rel in scaffold]
            rows = [file_row(k, p) for p in sorted(paths)]
            bind(c, c / "units" / unit / "verify.json",
                 verify_record(c.name, unit, (status or {}).get(cap, "passed"), rows))
        return c

    def unit(self, cap: str) -> str:
        return self.units[cap]

    def ids(self, *caps: str) -> list[str]:
        return sorted(self.unit(c) for c in caps)

    def export(self, c: Path) -> dict:
        return self.must(c, "export")

    def first(self) -> dict:
        return self.export(self.build(FIRST))

    def tree(self) -> dict[str, bytes]:
        return {p.relative_to(self.dest).as_posix(): p.read_bytes() for p in sorted(self.dest.rglob("*"))
                if p.is_file() and ".git" not in p.relative_to(self.dest).parts}

    def capability_ids(self) -> list[str]:
        return [c["capability_id"] for c in read(self.dest / "capabilities.json")["capabilities"]]

    def person_commits(self, rel: str, body: str) -> str:
        write_files(self.dest, {rel: body})
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person edits the app")
        return git(self.dest, "rev-parse", "HEAD")

    def assert_refused(self, r, words: str) -> None:
        self.assertEqual(r.returncode, 2, r.stderr + r.stdout)
        self.assertIn(words, r.stderr)
        self.assertNotIn("Traceback", r.stderr)


class TestSecondExportAdds(IncrementalCase):
    def test_files_of_all_3_units_are_present_after_the_second_export(self) -> None:
        self.first()
        self.export(self.build(SECOND))
        tree = self.tree()
        expected = {rel: body.encode() for files in CODE.values() for rel, body in files.items()}
        self.assertEqual({k: v for k, v in tree.items() if k in expected}, expected)

    def test_internal_capability_list_holds_all_3_capabilities(self) -> None:
        self.first()
        self.export(self.build(SECOND))
        caps = read(self.dest / "capabilities.json")
        self.assertEqual(self.schema_errors(caps, "capability-list"), [])
        self.assertEqual(self.capability_ids(), self.ids("cart", "receipts", "reports"))
        receipts = next(c for c in caps["capabilities"] if c["capability_id"] == self.unit("receipts"))
        self.assertEqual(receipts["depends_on"], [self.unit("cart")])

    def test_second_export_is_1_commit_on_a_new_branch_over_the_first(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        b = self.export(c)
        self.assertEqual(b["branch"], f"recreate/{c.name}")
        self.assertEqual(git(self.dest, "rev-parse", "--abbrev-ref", "HEAD"), b["branch"])
        self.assertEqual(git(self.dest, "rev-parse", "HEAD~1"), a["commit"])
        self.assertEqual(git(self.dest, "rev-parse", a["branch"]), a["commit"])
        self.assertEqual(git(self.dest, "rev-list", "--count", "HEAD"), "2")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")
        self.assertEqual(git(self.dest, "remote"), "")

    def test_record_names_each_exported_file_with_its_hash_and_unit(self) -> None:
        self.first()
        self.export(self.build(SECOND))
        files = read(self.dest / RECORD)["files"]
        tree = self.tree()
        self.assertEqual(set(files), set(tree) - {RECORD})
        self.assertEqual({p: row["sha256"] for p, row in files.items()}, {p: sha(tree[p]) for p in files})
        self.assertEqual(files[MONEY]["owners"], [self.unit("cart")])
        self.assertEqual(files["src/rollup/week.py"]["owners"], [self.unit("reports")])
        self.assertEqual(files["README.md"]["owners"], ["@scaffold"])


class TestReexportedUnit(IncrementalCase):
    def test_verified_reexport_replaces_the_file(self) -> None:
        self.first()
        self.export(self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}}))
        self.assertEqual(self.tree()[MONEY], NEW_MONEY.encode())
        self.assertEqual(read(self.dest / RECORD)["files"][MONEY]["sha256"], sha(NEW_MONEY.encode()))

    def test_unverified_reexport_keeps_the_earlier_file_and_capability(self) -> None:
        self.first()
        out = self.export(self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}}, {"cart": "failed"}))
        self.assertEqual(out["units"], [self.unit("reports")])
        self.assertEqual(self.tree()[MONEY], CODE["cart"][MONEY].encode())
        self.assertEqual(self.capability_ids(), self.ids("cart", "receipts", "reports"))

    def test_reexport_without_a_file_removes_only_that_file(self) -> None:
        self.first()
        self.export(self.build(AGAIN, {"cart": {MONEY: CODE["cart"][MONEY]}}))
        tree = self.tree()
        self.assertNotIn(MONEY_TEST, tree)
        self.assertNotIn(MONEY_TEST, read(self.dest / RECORD)["files"])
        self.assertIn(MONEY, tree)
        self.assertIn("src/slips/layout.py", tree)


class TestPersonChanges(IncrementalCase):
    def test_export_stops_and_names_a_file_a_person_changed(self) -> None:
        self.first()
        head = self.person_commits(MONEY, "def order_total(lines):\n    return 0\n")
        c = self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}})
        self.assert_refused(self.cli(c, "export"), MONEY)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), head)
        self.assertEqual(self.tree()[MONEY], b"def order_total(lines):\n    return 0\n")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")

    def test_export_stops_when_it_would_remove_a_file_a_person_changed(self) -> None:
        self.first()
        self.person_commits(MONEY_TEST, "def test_changed():\n    assert True\n")
        c = self.build(AGAIN, {"cart": {MONEY: CODE["cart"][MONEY]}})
        self.assert_refused(self.cli(c, "export"), MONEY_TEST)
        self.assertIn(MONEY_TEST, self.tree())

    def test_export_stops_when_it_would_overwrite_a_file_a_person_added(self) -> None:
        self.first()
        self.person_commits("src/rollup/week.py", "def week_sum(values):\n    return 1\n")
        self.assert_refused(self.cli(self.build(SECOND), "export"), "src/rollup/week.py")

    def test_person_change_that_the_export_does_not_touch_stays(self) -> None:
        self.first()
        changed = "from basket.money import order_total\n\n\ndef slip(lines):\n    return {}\n"
        self.person_commits("src/slips/layout.py", changed)
        self.person_commits("notes.txt", "mine\n")
        self.export(self.build(SECOND))
        tree = self.tree()
        self.assertEqual(tree["src/slips/layout.py"], changed.encode())
        self.assertEqual(tree["notes.txt"], b"mine\n")
        self.assertIn("src/rollup/week.py", tree)


HOOK = "#!/bin/sh\ntouch \"$0.ran\"\n"
HOOKS = ("pre-commit", "post-commit", "reference-transaction", "post-checkout", "post-index-change")
REPORTS_ONLY = {"cart": "later", "receipts": "later", "reports": "build", "admin": "never"}
CART_ONLY = {"cart": "build", "receipts": "later", "reports": "later", "admin": "never"}
ALL = {"cart": "build", "receipts": "build", "reports": "build", "admin": "never"}
SHARED = "tests/__init__.py"
RUN = "bin/run.sh"
CRLF = "notes/crlf.txt"


class TestDestinationPaths(IncrementalCase):
    def test_tracked_symlink_on_an_output_folder_refuses(self) -> None:
        self.first()
        escape = self.tmp / "escape"
        escape.mkdir()
        (self.dest / "src" / "rollup").symlink_to(escape)
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person links a folder")
        self.assert_refused(self.cli(self.build(SECOND), "export"), "src/rollup")
        self.assertEqual(list(escape.iterdir()), [])

    def test_symlink_at_the_record_folder_refuses(self) -> None:
        self.first()
        elsewhere = self.tmp / "elsewhere"
        elsewhere.mkdir()
        (elsewhere / "export-record.json").write_bytes((self.dest / RECORD).read_bytes())
        git(self.dest, "rm", "-r", "--quiet", ".recreate")
        (self.dest / ".recreate").symlink_to(elsewhere)
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person links the record folder")
        before = (elsewhere / "export-record.json").read_bytes()
        self.assert_refused(self.cli(self.build(SECOND), "export"), ".recreate")
        self.assertEqual((elsewhere / "export-record.json").read_bytes(), before)

    def test_removal_of_a_name_with_glob_characters_is_literal(self) -> None:
        self.export(self.build(FIRST, {"cart": {**CODE["cart"], "notes/*.md": "a star\n"}}))
        (self.dest / "notes" / "*.md").unlink()
        self.person_commits("notes/keep.md", "mine\n")
        self.export(self.build(AGAIN))
        self.assertNotIn("notes/*.md", committed(self.dest))
        self.assertEqual(committed(self.dest)["notes/keep.md"], ("100644", b"mine\n"))

    def test_ignored_verified_file_is_committed(self) -> None:
        self.first()
        self.person_commits(".gitignore", "src/rollup/\n")
        self.export(self.build(SECOND))
        self.assertEqual(committed(self.dest)["src/rollup/week.py"][1], CODE["reports"]["src/rollup/week.py"].encode())
        self.assertEqual(git(self.dest, "status", "--porcelain", "--ignored"), "")

    def test_executable_file_keeps_its_mode(self) -> None:
        self.export(self.build(FIRST, {"cart": {**CODE["cart"], RUN: "#!/bin/sh\necho run\n"}},
                               modes={"cart": {RUN: 0o755}}))
        self.assertEqual(committed(self.dest)[RUN][0], "100755")
        self.assertEqual(committed(self.dest)[MONEY][0], "100644")
        self.assertTrue((self.dest / RUN).stat().st_mode & 0o100)
        self.assertEqual(read(self.dest / RECORD)["files"][RUN]["mode"], "100755")

    @unittest.skipUnless("mode" in ROW_FIELDS, "the GATE 2 record has no mode field yet")
    def test_mode_change_after_gate2_refuses(self) -> None:
        c = self.build(FIRST, {"cart": {**CODE["cart"], RUN: "#!/bin/sh\necho run\n"}})
        (c.parent.parent / "clean" / c.name / "units" / self.unit("cart") / "out" / RUN).chmod(0o755)
        r = self.cli(c, "export")
        self.assertEqual(r.returncode, 5, r.stderr + r.stdout)
        self.assertIn("mode", r.stderr)
        self.assertFalse(self.dest.exists())

    def test_write_replaces_a_hard_linked_file_and_keeps_the_other_name(self) -> None:
        self.first()
        other = self.tmp / "operator-copy.py"
        os.link(self.dest / MONEY, other)
        self.export(self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}}))
        self.assertEqual(self.tree()[MONEY], NEW_MONEY.encode())
        self.assertEqual(other.read_bytes(), CODE["cart"][MONEY].encode())

    def test_owned_file_becomes_a_folder_on_reexport(self) -> None:
        self.export(self.build(FIRST, {"cart": {**CODE["cart"], "docs": "a file\n"}}))
        self.export(self.build(AGAIN, {"cart": {**CODE["cart"], "docs/index.txt": "a page\n"}}))
        self.assertEqual(committed(self.dest)["docs/index.txt"], ("100644", b"a page\n"))
        self.assertNotIn("docs", committed(self.dest))
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")

    def test_mode_change_by_a_person_refuses(self) -> None:
        self.first()
        (self.dest / MONEY).chmod(0o755)
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person makes a file executable")
        self.assert_refused(self.cli(self.build(AGAIN), "export"), MONEY)
        self.assertEqual(committed(self.dest)[MONEY][0], "100755")


class TestDestinationGit(IncrementalCase):
    def test_destination_hooks_do_not_run(self) -> None:
        self.first()
        hooks = self.dest / ".git" / "hooks"
        for name in HOOKS:
            write_files(hooks, {name: HOOK}).joinpath(name).chmod(0o755)
        self.export(self.build(SECOND))
        self.assertEqual(sorted(p.name for p in hooks.glob("*.ran")), [])

    def test_destination_with_a_filter_driver_refuses(self) -> None:
        self.first()
        marker = self.tmp / "filter.ran"
        self.person_commits(".gitattributes", "*.py filter=mark\n")
        git(self.dest, "config", "filter.mark.clean", f"touch {marker}; cat")
        self.assert_refused(self.cli(self.build(SECOND), "export"), "filter.mark.clean")
        self.assertFalse(marker.exists())

    def test_initialized_repo_with_staged_work_refuses(self) -> None:
        self.dest.mkdir()
        git(self.dest, "init", "--quiet")
        write_files(self.dest, {"notes.txt": "mine\n"})
        git(self.dest, "add", "notes.txt")
        self.assert_refused(self.cli(self.build(FIRST), "export"), "uncommitted")
        self.assertEqual(git(self.dest, "rev-list", "--all"), "")

    def test_initialized_empty_repo_gets_its_first_commit_on_main(self) -> None:
        self.dest.mkdir()
        git(self.dest, "init", "--quiet", "--initial-branch=trunk")
        out = self.first()
        self.assertEqual(out["branch"], "main")
        self.assertEqual(git(self.dest, "rev-parse", "--abbrev-ref", "HEAD"), "main")

    def test_write_failure_restores_the_destination(self) -> None:
        a = self.first()
        before = self.tree()
        tests = self.dest / "tests"
        tests.chmod(0o555)
        self.addCleanup(tests.chmod, 0o755)
        changed = {"cart": {**CODE["cart"], MONEY: NEW_MONEY, "tests/test_more.py": "x = 1\n"}}
        c = self.build(AGAIN, changed)
        r = self.cli(c, "export")
        self.assert_refused(r, "tests/test_more.py")
        self.assertEqual(self.tree(), before)
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        tests.chmod(0o755)
        self.assertFalse(self.export(c)["unchanged"])

    def assert_untouched(self, before: dict[str, bytes], head: str, branch: str) -> None:
        self.assertEqual(self.tree(), before)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), head)
        self.assertEqual(git(self.dest, "branch", "--list", branch), "")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")

    def test_held_index_lock_refuses_before_any_change(self) -> None:
        a = self.first()
        before = self.tree()
        lock = self.dest / ".git" / "index.lock"
        lock.write_bytes(b"")
        c = self.build(SECOND)
        self.assert_refused(self.cli(c, "export"), "index.lock")
        lock.unlink()
        self.assert_untouched(before, a["commit"], f"recreate/{c.name}")
        self.assertFalse(self.export(c)["unchanged"])

    def test_failure_after_the_branch_is_created_restores_the_repository(self) -> None:
        a = self.first()
        before = self.tree()
        lock = self.dest / ".git" / "HEAD.lock"
        lock.write_bytes(b"")
        c = self.build(SECOND)
        r = self.cli(c, "export")
        self.assertEqual(r.returncode, 1, r.stderr + r.stdout)
        self.assertIn("restored", r.stderr)
        lock.unlink()
        self.assert_untouched(before, a["commit"], f"recreate/{c.name}")
        self.assertFalse(self.export(c)["unchanged"])

    def test_attribute_that_changes_a_verified_file_refuses(self) -> None:
        a = self.first()
        head = self.person_commits(".gitattributes", "*.txt text\n")
        before = self.tree()
        c = self.build(SECOND, {"reports": {**CODE["reports"], CRLF: b"one\r\ntwo\r\n"}})
        self.assert_refused(self.cli(c, "export"), CRLF)
        self.assert_untouched(before, head, f"recreate/{c.name}")
        self.assertNotEqual(head, a["commit"])

    def test_author_lookup_reads_no_operator_environment(self) -> None:
        self.first()
        xdg = write_files(self.tmp / "xdg", {"git/config": "[user]\n\tname = Leaked\n\temail = leak@example.invalid\n"})
        r = self.run_recreate("export", "--task", str(self.build(SECOND)), env={"XDG_CONFIG_HOME": str(xdg)})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(git(self.dest, "log", "-1", "--format=%an <%ae>"),
                         "app-recreate <app-recreate@localhost.invalid>")

    def test_unborn_repo_with_an_ignored_file_refuses(self) -> None:
        self.dest.mkdir()
        git(self.dest, "init", "--quiet")
        write_files(self.dest, {".git/info/exclude": "notes.txt\n", "notes.txt": "mine\n"})
        self.assert_refused(self.cli(self.build(FIRST), "export"), "ignored")
        self.assertEqual((self.dest / "notes.txt").read_bytes(), b"mine\n")
        self.assertEqual(git(self.dest, "rev-list", "--all"), "")

    def test_retry_of_an_incremental_export_is_a_no_op(self) -> None:
        self.first()
        c = self.build(SECOND)
        done = self.export(c)
        again = self.export(c)
        self.assertEqual((again["commit"], again["branch"], again["unchanged"]), (done["commit"], done["branch"], True))


class TestOwnership(IncrementalCase):
    def shared(self) -> dict[str, dict[str, str]]:
        return {u: {**CODE[u], SHARED: ""} for u in ("cart", "receipts")}

    def test_shared_file_records_every_owner(self) -> None:
        self.export(self.build(FIRST, self.shared()))
        self.assertEqual(read(self.dest / RECORD)["files"][SHARED]["owners"], self.ids("cart", "receipts"))

    def test_shared_file_stays_while_an_owner_remains(self) -> None:
        self.export(self.build(FIRST, self.shared()))
        self.export(self.build(CART_ONLY))
        self.assertIn(SHARED, self.tree())
        self.assertEqual(read(self.dest / RECORD)["files"][SHARED]["owners"], [self.unit("receipts")])

    def test_replacing_a_file_of_another_owner_refuses(self) -> None:
        self.first()
        c = self.build(REPORTS_ONLY, {"reports": {**CODE["reports"], MONEY: NEW_MONEY}})
        self.assert_refused(self.cli(c, "export"), self.unit("cart"))
        self.assertEqual(self.tree()[MONEY], CODE["cart"][MONEY].encode())

    def test_same_bytes_with_another_mode_than_a_remaining_owner_refuses(self) -> None:
        self.export(self.build(FIRST, self.shared()))
        c = self.build(CART_ONLY, self.shared(), modes={"cart": {SHARED: 0o755}})
        self.assert_refused(self.cli(c, "export"), self.unit("receipts"))
        self.assertEqual(committed(self.dest)[SHARED][0], "100644")

    def test_scaffold_file_stays_while_a_retained_unit_remains(self) -> None:
        self.first()
        self.export(self.build(SECOND, scaffold={"README.md": SCAFFOLD["README.md"]}))
        self.assertIn("pyproject.toml", self.tree())
        self.assertEqual(read(self.dest / RECORD)["files"]["pyproject.toml"]["owners"], ["@scaffold"])

    def test_unit_with_only_scaffold_rows_retires_its_files(self) -> None:
        self.first()
        self.export(self.build(AGAIN, {"cart": {}}))
        tree = self.tree()
        self.assertNotIn(MONEY, tree)
        self.assertNotIn(MONEY_TEST, tree)
        self.assertIn("src/slips/layout.py", tree)


class TestLocks(IncrementalCase):
    def held(self, path: Path) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        f = open(path, "w")
        self.addCleanup(f.close)
        fcntl.flock(f, fcntl.LOCK_EX)

    def test_export_refuses_while_another_export_holds_the_destination_by_another_name(self) -> None:
        c = self.build(FIRST)
        self.dest.mkdir()
        alias = self.dest.parent / self.dest.name.upper()
        if not alias.is_dir():
            self.skipTest("the volume of the test folder is case-sensitive")
        fd = os.open(alias, os.O_RDONLY | os.O_DIRECTORY)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX)
        self.assert_refused(self.cli(c, "export"), "another export")
        self.assertEqual(list(self.dest.iterdir()), [])

    def test_export_refuses_while_another_export_of_the_task_runs(self) -> None:
        c = self.build(FIRST)
        self.held(export.task_lock(state.load(str(c))))
        self.assert_refused(self.cli(c, "export"), "another export")
        self.assertFalse(self.dest.exists())


class TestUpstream(IncrementalCase):
    def test_failed_upstream_blocks_its_dependent_and_keeps_an_independent_unit(self) -> None:
        out = self.export(self.build(ALL, status={"cart": "failed"}))
        self.assertEqual(out["units"], self.ids("reports"))
        self.assertNotIn("src/slips/layout.py", self.tree())

    def test_missing_upstream_record_blocks_its_dependent(self) -> None:
        c = self.build(ALL)
        (c / "units" / self.unit("cart") / "verify.json").unlink()
        self.assertEqual(self.export(c)["units"], self.ids("reports"))

    def test_selection_checks_each_unit_pass_1_time(self) -> None:
        t = state.load(str(self.build(ALL)))
        seen: list[str] = []
        own = gate2.Passes.own

        def counted(passes, unit):
            seen.append(unit)
            return own(passes, unit)

        with mock.patch.object(gate2.Passes, "own", autospec=True, side_effect=counted), state.transition(t):
            export.select(t, gate1.require_gate1_approved(t), self.dest)
        self.assertEqual(sorted(seen), sorted(set(seen)))
        self.assertIn(self.unit("cart"), seen)

    def test_upstream_with_a_unit_incident_blocks_its_dependent(self) -> None:
        c = self.build(ALL)
        folder = app_domain.incident_folders(state.load(str(c)), self.unit("cart"))[0]
        write(folder / "inc-0badf00d.json", {"incident_id": "inc-0badf00d"})
        self.assertEqual(self.export(c)["units"], self.ids("reports"))


class TestPriorMetadata(IncrementalCase):
    def person_edits(self, rel: str, change) -> None:
        doc = read(self.dest / rel)
        change(doc)
        write(self.dest / rel, doc)
        record = read(self.dest / RECORD)
        record["files"][rel]["sha256"] = sha((self.dest / rel).read_bytes())
        write(self.dest / RECORD, record)
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person edits the export metadata")

    def cap(self, doc: dict, cap: str) -> dict:
        return next(c for c in doc["capabilities"] if c["capability_id"] == self.unit(cap))

    def assert_refused_without_stage(self, c: Path, words: str) -> None:
        self.assert_refused(self.cli(c, "export"), words)
        self.assertFalse((c.parent.parent / "clean" / c.name / "export-stage").exists())

    def test_asset_row_with_an_unknown_field_refuses_before_the_stage(self) -> None:
        self.first()
        row = {"slot_id": "image-0123456789", "kind": "image", "source_path": OUTSIDE_PATH}
        self.person_edits("assets-needed.json", lambda d: d["assets"].append(row))
        self.assert_refused_without_stage(self.build(SECOND), "source_path")

    def test_asset_row_with_text_for_its_width_refuses_before_the_stage(self) -> None:
        self.first()
        row = {"slot_id": "image-0123456789", "kind": "image", "width": OUTSIDE_PATH, "status": "needed",
               "used_by": []}
        self.person_edits("assets-needed.json", lambda d: d["assets"].append(row))
        self.assert_refused_without_stage(self.build(SECOND), "width")

    def test_capability_with_an_outside_id_refuses_before_the_stage(self) -> None:
        self.first()
        self.person_edits(CAPS, lambda d: self.cap(d, "cart").update(capability_id="cart"))
        self.assert_refused_without_stage(self.build(SECOND), "cart")

    def test_capability_with_outside_text_refuses_before_the_stage(self) -> None:
        self.first()
        self.person_edits(CAPS, lambda d: self.cap(d, "cart").update(summary="It calls sum_basket_lines."))
        self.assert_refused_without_stage(self.build(SECOND), "sum_basket_lines")

    def test_capability_with_an_unowned_evidence_file_refuses_before_the_stage(self) -> None:
        self.first()
        self.person_edits(CAPS, lambda d: self.cap(d, "cart").update(evidence_files=[OUTSIDE_PATH]))
        self.assert_refused_without_stage(self.build(SECOND), OUTSIDE_PATH)

    def test_retained_file_with_outside_bytes_refuses(self) -> None:
        self.first()
        write_files(self.dest, {"src/basket/copy.py": OUTSIDE[OUTSIDE_PATH]})
        record = read(self.dest / RECORD)
        record["files"]["src/basket/copy.py"] = {"sha256": sha(OUTSIDE[OUTSIDE_PATH].encode()), "mode": "100644",
                                                 "owners": [self.unit("cart")]}
        write(self.dest / RECORD, record)
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person adds an outside file")
        r = self.cli(self.build(SECOND), "export")
        self.assertEqual(r.returncode, 5, r.stderr + r.stdout)
        self.assertIn("src/basket/copy.py", r.stderr)


class TestMaterialize(IncrementalCase):
    def candidate(self) -> tuple[Path, dict]:
        root = self.tmp / "repo"
        git_repo(root, {"app.py": "x = 1\n", "big.bin": b"\0" * 64})
        os.symlink("app.py", root / "link.py")
        git(root, "add", "link.py")
        git(root, "update-index", "--add", "--cacheinfo", f"160000,{git(root, 'rev-parse', 'HEAD')},vendor/lib")
        git(root, "commit", "--quiet", "--message", "a link and a submodule")
        return root, export._entries(root, git(root, "rev-parse", "HEAD^{tree}"))

    def test_candidate_symlink_is_copied_and_a_submodule_is_named(self) -> None:
        root, entries = self.candidate()
        out = self.tmp / "copy"
        excluded = export._materialize(root, entries, out)
        self.assertEqual(os.readlink(out / "link.py"), "app.py")
        self.assertEqual((out / "app.py").read_bytes(), b"x = 1\n")
        self.assertEqual(excluded, [{"path": "vendor/lib", "kind": "submodule"}])
        self.assertFalse((out / "vendor").exists())

    def test_regular_blobs_stream_to_their_files(self) -> None:
        root, entries = self.candidate()
        read_whole: list[str] = []
        real = export.git

        def watched(dest, *args, **kw):
            if args[:2] == ("cat-file", "blob"):
                read_whole.append(args[2])
            return real(dest, *args, **kw)

        with mock.patch.object(export, "git", side_effect=watched):
            export._materialize(root, entries, self.tmp / "copy")
        self.assertEqual(read_whole, [entries["link.py"][1]])

    def test_tree_with_a_submodule_runs_no_command(self) -> None:
        root, _ = self.candidate()
        e = export.Export(None, root, [], {"commands": {"build": [], "test": [["python3", "-c", "pass"]]}})
        with mock.patch.object(gate2, "_launch", side_effect=AssertionError("a command ran")):
            out = export._sandbox_check(e, git(root, "rev-parse", "HEAD^{tree}"), "sandbox-exec")
        self.assertEqual((out["status"], out["runs"], out["excluded"]),
                         ("unverified", [], [{"path": "vendor/lib", "kind": "submodule"}]))

    def test_blob_over_the_limit_refuses_the_check(self) -> None:
        root, entries = self.candidate()
        with mock.patch.object(export, "CHECK_FILE_LIMIT", 63):
            with self.assertRaisesRegex(export.ExportRefused, "big.bin"):
                export._materialize(root, entries, self.tmp / "copy")

    def test_tree_over_the_total_limit_refuses_the_check(self) -> None:
        root, entries = self.candidate()
        with mock.patch.object(export, "CHECK_TREE_LIMIT", 64):
            with self.assertRaisesRegex(export.ExportRefused, "larger than 64 bytes"):
                export._materialize(root, entries, self.tmp / "copy")


PASSED_CHECK = {"status": "passed", "runs": [], "note": "the contract build and test commands pass"}
WEB_SEAM = {"seam_id": "api", "kind": "http", "description": "The unit reads the feed over HTTP."}


class TestDuringTheCheck(IncrementalCase):
    def during_check(self, c: Path, action) -> None:
        def check(e, tree):
            action()
            return PASSED_CHECK

        with mock.patch.object(export, "integration", side_effect=check):
            export.run(state.load(str(c)), None)

    def assert_refused_during(self, c: Path, action, words: str) -> None:
        with self.assertRaisesRegex(TaskError, words):
            self.during_check(c, action)

    def test_person_edit_of_a_written_file_during_the_check_stays(self) -> None:
        a = self.first()
        c = self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}})
        self.assert_refused_during(c, lambda: write_files(self.dest, {MONEY: "mine\n"}), MONEY)
        self.assertEqual((self.dest / MONEY).read_bytes(), b"mine\n")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertEqual(git(self.dest, "branch", "--list", f"recreate/{c.name}"), "")

    def test_person_deletion_of_a_written_file_during_the_check_stays(self) -> None:
        a = self.first()
        c = self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}})
        self.assert_refused_during(c, (self.dest / MONEY).unlink, MONEY)
        self.assertFalse((self.dest / MONEY).exists())
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertEqual(git(self.dest, "branch", "--list", f"recreate/{c.name}"), "")

    def test_staged_deletion_during_the_check_refuses_and_stays_staged(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        self.assert_refused_during(c, lambda: git(self.dest, "rm", "--quiet", "--cached", "src/slips/layout.py"),
                                   "index")
        self.assertEqual(git(self.dest, "diff", "--cached", "--name-status"), "D\tsrc/slips/layout.py")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertEqual(git(self.dest, "branch", "--list", f"recreate/{c.name}"), "")
        self.assertNotIn("src/rollup/week.py", self.tree())

    def test_person_commit_during_the_check_refuses(self) -> None:
        self.first()
        c = self.build(SECOND)
        head: list[str] = []
        self.assert_refused_during(c, lambda: head.append(self.person_commits("notes.txt", "mine\n")), "HEAD")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), head[0])
        self.assertEqual(git(self.dest, "branch", "--list", f"recreate/{c.name}"), "")
        self.assertNotIn("src/rollup/week.py", self.tree())

    def test_git_folder_replaced_during_the_check_refuses(self) -> None:
        a = self.first()
        c = self.build(SECOND)

        def replace() -> None:
            (self.dest / ".git").rename(self.dest / ".git-old")
            shutil.copytree(self.dest / ".git-old", self.dest / ".git", symlinks=True)

        self.assert_refused_during(c, replace, ".git")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertNotIn("src/rollup/week.py", self.tree())

    def test_gate1_stop_during_the_check_refuses(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        stop = write(self.tmp / "stop.json", {"proceed": False})

        def operator_stops() -> None:
            self.assertIn("GATE 1 stopped", self.cli(c, "gate1", "--decision", str(stop)).stderr)

        self.assert_refused_during(c, operator_stops, "GATE 1")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertNotIn("src/rollup/week.py", self.tree())

    def test_task_incident_during_the_check_refuses(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        folder = app_domain.incident_folders(state.load(str(c)), None)[0]
        self.assert_refused_during(c, lambda: write(folder / "inc-0badf00d.json", {"incident_id": "inc-0badf00d"}),
                                   "incident")
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])

    def test_new_verify_record_during_the_check_refuses(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        path = c / "units" / self.unit("reports") / "verify.json"
        self.assert_refused_during(c, lambda: bind(c, path, {**read(path), "verified": "2026-12-09T00:00:00+00:00"}),
                                   self.unit("reports"))
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])

    def test_index_lock_of_another_git_command_stays(self) -> None:
        self.first()
        install = export._install

        def other_git_locks(repo, data) -> None:
            install(repo, data)
            os.close(os.open("index.lock", os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o644, dir_fd=repo.git_dir))

        c = self.build(SECOND)
        with mock.patch.object(export, "_install", side_effect=other_git_locks), \
                mock.patch.object(export, "integration", return_value=PASSED_CHECK):
            export.run(state.load(str(c)), None)
        self.assertTrue((self.dest / ".git" / "index.lock").exists())


MINE = b"mine\n"
NEW_TEST = "def test_more():\n    assert True\n"
WEEK = "src/rollup/week.py"


class TestDuringTheWrite(IncrementalCase):
    def during_write(self, c: Path, point: str, trigger, action) -> None:
        real = getattr(export, point)
        done: list[bool] = []

        def hooked(*args):
            out = real(*args)
            if not done and trigger(*args):
                done.append(True)
                action()
            return out

        with mock.patch.object(export, point, side_effect=hooked), \
                mock.patch.object(export, "integration", return_value=PASSED_CHECK):
            with self.assertRaises(TaskError) as caught:
                export.run(state.load(str(c)), None)
        self.assertEqual(done, [True])
        self.assertIs(type(caught.exception), export.ExportRefused)
        self.assertIn("changed while the export ran", str(caught.exception))
        self.error = str(caught.exception)

    def after_temp(self, rel: str):
        folder = (self.dest / rel).parent

        def in_dest(parent, tmp, data, mode) -> bool:
            return folder.is_dir() and os.path.samestat(os.fstat(parent), os.stat(folder))

        return in_dest

    def assert_kept(self, a: dict, c: Path, rel: str) -> None:
        self.assertIn(rel, self.error)
        self.assertEqual((self.dest / rel).read_bytes(), MINE)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertEqual(git(self.dest, "branch", "--list", f"recreate/{c.name}"), "")
        self.assertEqual([p for p in self.dest.rglob(".recreate-*") if ".git" not in p.parts], [])

    def test_save_after_the_temporary_file_is_written_stays(self) -> None:
        a = self.first()
        c = self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}})
        self.during_write(c, "_fill", self.after_temp(MONEY), lambda: write_files(self.dest, {MONEY: MINE}))
        self.assert_kept(a, c, MONEY)

    def test_save_by_a_rename_after_the_temporary_file_is_written_stays(self) -> None:
        a = self.first()
        c = self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}})

        def editor_saves() -> None:
            write_files(self.dest, {"src/basket/money.py.swp": MINE})
            os.rename(self.dest / "src/basket/money.py.swp", self.dest / MONEY)

        self.during_write(c, "_fill", self.after_temp(MONEY), editor_saves)
        self.assert_kept(a, c, MONEY)

    def test_save_during_a_later_write_stays_and_the_earlier_file_is_restored(self) -> None:
        a = self.first()
        c = self.build(AGAIN, {"cart": {MONEY: NEW_MONEY, MONEY_TEST: NEW_TEST}})
        self.during_write(c, "_fill", self.after_temp(MONEY_TEST), lambda: write_files(self.dest, {MONEY_TEST: MINE}))
        self.assert_kept(a, c, MONEY_TEST)
        self.assertEqual((self.dest / MONEY).read_bytes(), CODE["cart"][MONEY].encode())
        self.assertEqual(git(self.dest, "status", "--porcelain"), f"M {MONEY_TEST}")

    def test_save_to_a_file_that_the_export_removes_stays(self) -> None:
        a = self.first()
        c = self.build(AGAIN, {"cart": {MONEY: CODE["cart"][MONEY]}})
        self.during_write(c, "_require_known", lambda e, rel, old: rel == MONEY_TEST,
                          lambda: write_files(self.dest, {MONEY_TEST: MINE}))
        self.assert_kept(a, c, MONEY_TEST)

    def test_file_that_a_person_creates_at_a_new_path_stays(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        self.during_write(c, "_fill", self.after_temp(WEEK), lambda: write_files(self.dest, {WEEK: MINE}))
        self.assert_kept(a, c, WEEK)

    def test_replace_and_removal_leave_no_extra_file(self) -> None:
        self.first()
        self.export(self.build(AGAIN, {"cart": {MONEY: NEW_MONEY}}))
        self.assertNotIn(MONEY_TEST, self.tree())
        self.assertEqual(self.tree()[MONEY], NEW_MONEY.encode())
        self.assertEqual([p for p in self.dest.rglob(".recreate-*") if ".git" not in p.parts], [])
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")


class TestRollbackShapes(IncrementalCase):
    def test_failure_after_a_file_becomes_a_folder_restores_the_file(self) -> None:
        a = self.export(self.build(FIRST, {"cart": {**CODE["cart"], "docs": "a file\n"}}))
        before = self.tree()
        lock = self.dest / ".git" / "HEAD.lock"
        lock.write_bytes(b"")
        c = self.build(AGAIN, {"cart": {**CODE["cart"], "docs/index.txt": "a page\n"}})
        r = self.cli(c, "export")
        self.assertEqual(r.returncode, 1, r.stderr + r.stdout)
        self.assertIn("restored", r.stderr)
        lock.unlink()
        self.assertEqual(self.tree(), before)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")

    def test_failure_after_a_folder_becomes_a_file_restores_the_folder(self) -> None:
        a = self.export(self.build(FIRST, {"cart": {**CODE["cart"], "docs/index.txt": "a page\n"}}))
        before = self.tree()
        lock = self.dest / ".git" / "HEAD.lock"
        lock.write_bytes(b"")
        c = self.build(AGAIN, {"cart": {**CODE["cart"], "docs": "a file\n"}})
        self.assertEqual(self.cli(c, "export").returncode, 1)
        lock.unlink()
        self.assertEqual(self.tree(), before)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), a["commit"])


class TestRecordAuthority(IncrementalCase):
    def person_records(self, change) -> None:
        record = read(self.dest / RECORD)
        change(record["files"])
        write(self.dest / RECORD, record)
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person edits the export record")

    def assert_refused_without_stage(self, c: Path, words: str) -> None:
        self.assert_refused(self.cli(c, "export"), words)
        self.assertFalse((c.parent.parent / "clean" / c.name / "export-stage").exists())

    def test_record_row_inside_git_refuses_and_keeps_the_git_file(self) -> None:
        self.first()
        config = self.dest / ".git" / "config"
        before = config.read_bytes()
        row = {"sha256": sha(before), "mode": "100644", "owners": [self.unit("cart")]}
        self.person_records(lambda files: files.update({".git/config": row}))
        self.assert_refused_without_stage(self.build(AGAIN), ".git/config")
        self.assertEqual(config.read_bytes(), before)

    def test_record_row_on_the_record_folder_refuses(self) -> None:
        self.first()
        row = {"sha256": sha(b"x\n"), "mode": "100644", "owners": [self.unit("cart")]}
        self.person_records(lambda files: files.update({".recreate/other.json": row}))
        self.assert_refused_without_stage(self.build(AGAIN), ".recreate/other.json")

    def test_record_owner_that_is_not_a_clean_id_refuses(self) -> None:
        self.first()
        self.person_records(lambda files: files["README.md"].update(owners=["sum_basket_lines"]))
        self.assert_refused_without_stage(self.build(SECOND), "README.md")

    def test_record_path_with_outside_text_refuses(self) -> None:
        self.first()
        write_files(self.dest, {"src/sum_basket_lines.py": "x = 1\n"})
        row = {"sha256": sha(b"x = 1\n"), "mode": "100644", "owners": [self.unit("cart")]}
        self.person_records(lambda files: files.update({"src/sum_basket_lines.py": row}))
        self.assert_refused_without_stage(self.build(SECOND), "sum_basket_lines")

    def test_record_row_with_a_list_for_its_mode_refuses(self) -> None:
        self.first()
        self.person_records(lambda files: files[MONEY].update(mode=["100644"]))
        self.assert_refused_without_stage(self.build(SECOND), RECORD)

    def test_deeply_nested_record_refuses(self) -> None:
        self.first()
        (self.dest / RECORD).write_text("[" * 100000 + "]" * 100000, encoding="utf-8")
        git(self.dest, "commit", "--quiet", "--all", "--message", "a person nests the record")
        self.assert_refused_without_stage(self.build(SECOND), RECORD)

    def test_record_row_for_an_ignored_local_file_does_not_retire_it(self) -> None:
        self.first()
        self.person_commits(".gitignore", "local/\n")
        write_files(self.dest, {"local/notes.txt": "mine\n"})
        row = {"sha256": sha(b"mine\n"), "mode": "100644", "owners": [self.unit("cart")]}
        self.person_records(lambda files: files.update({"local/notes.txt": row}))
        self.assert_refused(self.cli(self.build(AGAIN), "export"), "local/notes.txt")
        self.assertEqual((self.dest / "local" / "notes.txt").read_bytes(), b"mine\n")

    def test_record_row_for_an_ignored_local_file_does_not_let_the_export_replace_it(self) -> None:
        self.first()
        self.person_commits(".gitignore", "local/\n")
        write_files(self.dest, {"local/notes.txt": "mine\n"})
        row = {"sha256": sha(b"mine\n"), "mode": "100644", "owners": [self.unit("cart")]}
        self.person_records(lambda files: files.update({"local/notes.txt": row}))
        c = self.build(AGAIN, {"cart": {**CODE["cart"], "local/notes.txt": "new\n"}})
        self.assert_refused(self.cli(c, "export"), "local/notes.txt")
        self.assertEqual((self.dest / "local" / "notes.txt").read_bytes(), b"mine\n")

    def test_record_row_with_an_extra_field_refuses(self) -> None:
        self.first()
        self.person_records(lambda files: files["src/slips/layout.py"].update(note="It calls sum_basket_lines."))
        self.assert_refused_without_stage(self.build(SECOND), RECORD)

    def test_record_row_with_a_digest_that_is_not_64_lowercase_hex_refuses(self) -> None:
        self.first()
        for digest in ("sum_basket_lines", sha(b"x").upper()):
            with self.subTest(digest=digest):
                self.person_records(lambda files: files["src/slips/layout.py"].update(sha256=digest))
                self.assert_refused_without_stage(self.build(SECOND), RECORD)

    def test_record_with_a_duplicate_key_refuses(self) -> None:
        self.first()
        text = (self.dest / RECORD).read_text(encoding="utf-8")
        (self.dest / RECORD).write_text(text.replace('"schema_version": 1', '"schema_version": 1, "schema_version": 1'),
                                        encoding="utf-8")
        git(self.dest, "commit", "--quiet", "--all", "--message", "a person repeats a key")
        self.assert_refused_without_stage(self.build(SECOND), "schema_version")


class TestRetainedBytes(IncrementalCase):
    def delivered(self, c: Path) -> dict:
        self.export(c)
        return read(c.parent.parent / "clean" / c.name / "export-stage" / "export-manifest.json")

    def test_retained_file_that_a_person_changed_to_outside_bytes_refuses(self) -> None:
        self.first()
        head = self.person_commits("src/slips/layout.py", OUTSIDE["app/receipts/printer.py"])
        r = self.cli(self.build(SECOND), "export")
        self.assertEqual(r.returncode, 5, r.stderr + r.stdout)
        self.assertIn("src/slips/layout.py", r.stderr)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), head)

    def test_unowned_file_with_outside_bytes_refuses(self) -> None:
        self.first()
        self.person_commits("vendor/totals.py", OUTSIDE[OUTSIDE_PATH])
        r = self.cli(self.build(SECOND), "export")
        self.assertEqual(r.returncode, 5, r.stderr + r.stdout)
        self.assertIn("vendor/totals.py", r.stderr)

    def test_unchanged_export_with_a_committed_outside_file_refuses(self) -> None:
        c = self.build(FIRST)
        self.export(c)
        head = self.person_commits("vendor/totals.py", OUTSIDE[OUTSIDE_PATH])
        r = self.cli(c, "export")
        self.assertEqual(r.returncode, 5, r.stderr + r.stdout)
        self.assertIn("vendor/totals.py", r.stderr)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), head)

    def test_retained_row_gives_the_digest_of_the_committed_edit(self) -> None:
        self.first()
        changed = "from basket.money import order_total\n\n\ndef slip(lines):\n    return {}\n"
        self.person_commits("src/slips/layout.py", changed)
        rows = {r["path"]: r for r in self.delivered(self.build(SECOND))["retained"]}
        self.assertEqual(rows["src/slips/layout.py"]["sha256"], sha(changed.encode()))
        self.assertEqual(read(self.dest / RECORD)["files"]["src/slips/layout.py"]["sha256"],
                         sha(CODE["receipts"]["src/slips/layout.py"].encode()))

    def test_renamed_retained_file_leaves_the_retained_rows(self) -> None:
        self.first()
        git(self.dest, "mv", "src/slips/layout.py", "src/slips/slip.py")
        git(self.dest, "commit", "--quiet", "--message", "a person renames a file")
        paths = [r["path"] for r in self.delivered(self.build(SECOND))["retained"]]
        self.assertNotIn("src/slips/layout.py", paths)
        self.assertIn(MONEY, paths)

    def test_changed_scaffold_file_with_a_retained_unit_refuses(self) -> None:
        self.first()
        c = self.build(SECOND, scaffold={**SCAFFOLD, "README.md": "# Shop\n\nA new text.\n"})
        self.assert_refused(self.cli(c, "export"), "README.md")
        self.assertEqual(self.tree()["README.md"], SCAFFOLD["README.md"].encode())

    def test_owner_bit_alone_sets_the_executable_mode(self) -> None:
        self.export(self.build(FIRST, modes={"cart": {MONEY: 0o654}}))
        self.assertEqual(committed(self.dest)[MONEY][0], "100644")
        self.assertEqual(read(self.dest / RECORD)["files"][MONEY]["mode"], "100644")


class TestWebIntegration(IncrementalCase):
    def test_check_of_a_web_unit_reaches_the_published_stand_in(self) -> None:
        c = self.build(FIRST, web=True)
        seen: list[int] = []

        def started(ex, argv, tmp, log):
            url = urlsplit(ex.env(tmp).get(gate2.STANDIN_ENV, "http://127.0.0.1:9/"))
            conn = http.client.HTTPConnection(url.hostname, url.port, timeout=10)
            with suppress(OSError):
                conn.request("GET", "/")
                seen.append(conn.getresponse().status)
            conn.close()
            Path(log).write_bytes(b"")
            return 0, True

        with mock.patch.object(runner, "sandbox_kind", return_value="sandbox-exec"), \
                mock.patch.object(gate2, "_started", started):
            export.run(state.load(str(c)), None)
        self.assertEqual(len(seen), 1)


class OpenTimeListing:
    def __init__(self) -> None:
        self.held: dict[int, list[str]] = {}

    def __getattr__(self, name: str):
        return getattr(os, name)

    def open(self, path, flags, *args, **kw) -> int:
        fd = os.open(path, flags, *args, **kw)
        if flags & os.O_DIRECTORY:
            self.held[fd] = os.listdir(fd)
        return fd

    def dup(self, fd: int) -> int:
        new = os.dup(fd)
        if fd in self.held:
            self.held[new] = self.held[fd]
        return new

    def close(self, fd: int) -> None:
        self.held.pop(fd, None)
        os.close(fd)

    def listdir(self, path="."):
        if isinstance(path, int) and path in self.held:
            return list(self.held[path])
        return os.listdir(path)


class TestStaleFolderListing(IncrementalCase):
    def test_export_creates_nested_folders_when_a_descriptor_lists_its_open_time_entries(self) -> None:
        c = self.build(FIRST)
        with mock.patch.object(export, "os", OpenTimeListing()):
            export.run(state.load(str(c)), None)
        tree = self.tree()
        for rel, body in {**CODE["cart"], **CODE["receipts"]}.items():
            self.assertEqual(tree[rel], body.encode())


class TestIntegrationNote(unittest.TestCase):
    def test_failed_command_output_stays_out_of_the_note(self) -> None:
        run = {"argv": ["python3", "-m", "unittest"], "status": "fail", "exit_code": 1,
               "output_tail": "AssertionError: sum_basket_lines"}
        judged = export._judge([run], True)
        self.assertEqual(judged["status"], "failed")
        self.assertNotIn("sum_basket_lines", json.dumps(judged))


if __name__ == "__main__":
    unittest.main()
