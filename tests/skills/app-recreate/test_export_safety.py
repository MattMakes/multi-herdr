from __future__ import annotations

import fcntl
import os
import shutil
from pathlib import Path
from unittest import mock

from base import bind, git, git_repo, write_files
from test_e2e_pipeline import committed
from test_export_incremental import (AGAIN, CAPS, CODE, FIRST, MINE, MONEY, MONEY_TEST, NEW_MONEY, NEW_TEST, OUTSIDE,
                                     OUTSIDE_PATH, PASSED_CHECK, RECORD, SCAFFOLD, SECOND, WEEK, IncrementalCase, read,
                                     sha, write)

from intakelib.recreate import app_domain, export, gate2, state
from intakelib.task import TaskError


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
