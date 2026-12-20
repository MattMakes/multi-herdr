from __future__ import annotations

import json
import os
import re
import stat
import tempfile
import unittest
from pathlib import Path

from base import shared_state
from test_e2e_pipeline import BUILD, DISPOSITIONS, RolePipelineCase, read, write

from intakelib.recreate import app_roles, capabilities, gate1, state
from intakelib.task import TaskError

CLEAN_ID = re.compile(r"^u-[0-9a-f]{12}$")
NAMES = re.compile(r"(?<![A-Za-z0-9_])(" + "|".join(sorted(DISPOSITIONS)) + r")(?![A-Za-z0-9_])")


def found_names(text: str) -> list[str]:
    return sorted(set(NAMES.findall(text)))


def files_under(root: Path) -> list[Path]:
    return sorted(root.rglob("*"))


def entry_text(path: Path) -> str:
    if path.is_symlink():
        return os.readlink(path)
    return path.read_bytes().decode("utf-8", "replace") if path.is_file() else ""


class CleanIdCase(RolePipelineCase):
    @shared_state
    def every_stage(self) -> None:
        self.select()
        self.draft_units()
        self.write_scaffold()
        self.write_units()
        self.must("report")
        self.must("export")

    def capability_rows(self) -> dict[str, dict]:
        return {c["capability_id"]: c for c in read(self.c / "capabilities.json")["capabilities"]}

    def names_in_tree(self, root: Path) -> dict[str, list[str]]:
        found = {}
        for path in files_under(root):
            rel = path.relative_to(root).as_posix()
            names = found_names(rel) + found_names(entry_text(path))
            if names:
                found[rel] = sorted(set(names))
        return found

    def task(self):
        return state.load(str(self.c))


class TestNoCapabilityIdOnTheCleanSide(CleanIdCase):
    def test_no_d_or_k_file_brief_package_or_export_holds_a_capability_id(self) -> None:
        self.every_stage()
        briefs = [p for side in (self.d, self.k) for p in side.rglob("briefs/*.md")]
        self.assertEqual({p.name.split("-")[0] for p in briefs}, {"sanitizer", "writer", "reviewer"})
        self.assertTrue((self.k / "handoff" / "package.json").is_file())
        self.assertEqual(self.names_in_tree(self.d), {})
        self.assertEqual(self.names_in_tree(self.k), {})
        self.assertEqual(self.names_in_tree(self.dest), {})

    def test_the_scan_reads_symlink_targets_and_folder_names(self) -> None:
        name = sorted(DISPOSITIONS)[0]
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw)
            (root / "link").symlink_to(f"../{name}/main.py")
            (root / "units" / name).mkdir(parents=True)
            self.assertEqual(self.names_in_tree(root), {"link": [name], f"units/{name}": [name]})

    def test_the_unit_folders_are_the_clean_ids(self) -> None:
        self.every_stage()
        rows = self.capability_rows()
        built = sorted(rows[c]["clean_id"] for c in BUILD)
        self.assertEqual(sorted(p.name for p in (self.d / "drafts").iterdir()), built)
        self.assertEqual(sorted(p.name for p in (self.k / "handoff").iterdir() if p.is_dir()), built)
        self.assertEqual(sorted(p.name for p in (self.k / "units").iterdir()), sorted(["scaffold", *built]))
        package = read(self.k / "handoff" / "package.json")
        self.assertEqual(sorted(i["unit_id"] for i in package["items"]), built)
        self.assertEqual(sorted(i["capability_id"] for i in package["items"]), built)
        exported = read(self.dest / "capabilities.json")["capabilities"]
        self.assertEqual([(c["capability_id"], c["clean_id"]) for c in exported], [(u, u) for u in built])
        self.assertEqual(sorted(c["title"] for c in exported), ["Order totals", "Receipt slips"])


class TestOperatorViews(CleanIdCase):
    def test_status_and_next_show_the_clean_id_and_the_title(self) -> None:
        self.select()
        rows = self.capability_rows()
        titles = {rows[c]["clean_id"]: rows[c]["title"] for c in BUILD}
        board = self.status()
        units = {u["unit"]: u["title"] for u in board["units"] if u["unit"] != "scaffold"}
        self.assertEqual(units, titles)
        steps = [a for a in board["next"] if a["unit"] not in (None, "scaffold")]
        self.assertTrue(steps)
        for step in steps:
            self.assertRegex(step["unit"], CLEAN_ID)
            self.assertEqual(step["title"], titles[step["unit"]])
            self.assertEqual(found_names(" ".join(step["argv"])), [])

    def test_the_gate1_packet_shows_the_clean_id_and_the_title(self) -> None:
        self.select()
        rows = self.capability_rows()
        packet = read(self.c / "gate1-packet.json")
        shown = {c["capability_id"]: (c["clean_id"], c["title"]) for c in packet["capabilities"]}
        self.assertEqual(shown, {cid: (row["clean_id"], row["title"]) for cid, row in rows.items()})

    def test_the_report_shows_the_capability_id_the_clean_id_and_the_title(self) -> None:
        self.every_stage()
        rows = self.capability_rows()
        report = read(self.c / "report.json")
        self.assertEqual(self.schema_errors(report, "app-report"), [])
        got = {r["capability_id"]: (r["clean_id"], r["title"], r["outcome"], r["verify_log"])
               for r in report["capabilities"]}
        want = {cid: (rows[cid]["clean_id"], rows[cid]["title"],
                      "passed" if cid in BUILD else DISPOSITIONS[cid],
                      f"units/{rows[cid]['clean_id']}/verify.json" if cid in BUILD else None)
                for cid in DISPOSITIONS}
        self.assertEqual(got, want)
        markdown = (self.c / "report.md").read_text(encoding="utf-8")
        for cid in BUILD:
            self.assertIn(f"| {cid} | {rows[cid]['clean_id']} | {rows[cid]['title']} | build | passed |", markdown)


class TestUnitArgument(CleanIdCase):
    def refused(self, unit: str) -> str:
        r = self.run_recreate("brief", "analyst", "--task", str(self.c), "--unit", unit)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        return r.stderr

    def test_a_capability_id_is_not_a_unit(self) -> None:
        self.select()
        self.assertIn("is not the clean id of a capability marked build", self.refused("cart"))
        self.assertIn("is not the clean id of a capability marked build", self.refused("u-000000000000"))
        self.assertIn("is not the clean id of a capability marked build", self.refused(self.unit("reports")))

    def test_the_analyst_brief_on_c_names_the_capability_of_its_clean_unit(self) -> None:
        self.select()
        out = self.must("brief", "analyst", "--unit", self.unit("cart"))
        brief = Path(out["brief"])
        self.assertTrue(brief.is_relative_to(self.c))
        text = brief.read_text(encoding="utf-8")
        self.assertIn(f'Unit {self.unit("cart")} is the clean id of the capability "cart"', text)
        self.assertEqual(Path(out["status_file"]).parent.parent.name, self.unit("cart"))

    def test_the_analyst_brief_gives_the_clean_dependencies_and_the_wave(self) -> None:
        self.select()
        cart, receipts = self.unit("cart"), self.unit("receipts")
        for unit, deps, wave in ((cart, [], 1), (receipts, [cart], 2)):
            text = Path(self.must("brief", "analyst", "--unit", unit)["brief"]).read_text(encoding="utf-8")
            self.assertIn(f'Set "depends_on" to {json.dumps(deps)} and "wave" to {wave}.', text)

    def test_a_map_in_a_that_points_a_unit_at_another_capability_is_refused(self) -> None:
        self.select()
        path = state.authority_root(self.task()) / state.CAPABILITY_IDS
        doc = read(path)
        doc["ids"][self.unit("cart")] = "receipts"
        write(path, doc)
        self.assertIn("is not the clean id of a capability marked build", self.refused(self.unit("cart")))

    def test_a_unit_with_no_map_in_a_is_refused(self) -> None:
        self.select()
        path = state.authority_root(self.task()) / state.CAPABILITY_IDS
        path.unlink()
        self.assertIn("is not the clean id of a capability marked build", self.refused(self.unit("cart")))


class TestBuildUnits(CleanIdCase):
    def rebind(self, change) -> None:
        doc = read(self.c / "capabilities.json")
        change({c["capability_id"]: c for c in doc["capabilities"]})
        self.bind(self.c / "capabilities.json", doc)

    def decision(self) -> dict:
        return json.loads(gate1.decision_path(self.task()).read_text(encoding="utf-8"))

    def test_the_build_units_are_the_clean_ids(self) -> None:
        self.select()
        self.assertEqual(app_roles.build_units(self.task(), self.decision()), self.built(*BUILD))

    def test_a_build_capability_with_no_clean_id_is_refused(self) -> None:
        self.select()
        self.rebind(lambda caps: caps["cart"].pop("clean_id"))
        with self.assertRaisesRegex(TaskError, "the capability cart marked build has no clean_id"):
            app_roles.build_units(self.task(), self.decision())

    def test_a_build_capability_with_a_malformed_clean_id_is_refused(self) -> None:
        self.select()
        self.rebind(lambda caps: caps["cart"].update(clean_id="cart"))
        with self.assertRaisesRegex(TaskError, "the capability cart marked build has no clean_id"):
            app_roles.build_units(self.task(), self.decision())

    def test_2_build_capabilities_with_1_clean_id_are_refused(self) -> None:
        self.select()
        self.rebind(lambda caps: caps["receipts"].update(clean_id=caps["cart"]["clean_id"]))
        with self.assertRaisesRegex(TaskError, "2 capabilities marked build have the same clean_id"):
            app_roles.build_units(self.task(), self.decision())

    def test_a_later_capability_with_no_clean_id_is_not_a_unit(self) -> None:
        self.select()
        self.rebind(lambda caps: caps["reports"].pop("clean_id"))
        self.assertEqual(app_roles.build_units(self.task(), self.decision()), self.built(*BUILD))


class TestBaseSecret(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve() / "app-recreate"
        self.secret = self.base / state.AUTHORITY / state.BASE_SECRET

    def clean_id(self) -> str:
        return capabilities.clean_namer(state.id_secret(state.create(self.base)))("cart")

    def assert_refused(self, words: str) -> None:
        before = self.secret.read_bytes()
        with self.assertRaisesRegex(TaskError, words):
            self.clean_id()
        self.assertEqual(self.secret.read_bytes(), before)

    def test_2_tasks_of_1_base_give_1_capability_1_clean_id(self) -> None:
        first = self.clean_id()
        self.assertEqual(self.clean_id(), first)
        self.assertRegex(first, CLEAN_ID)

    def test_the_secret_is_a_private_file_of_32_bytes_in_the_authority_folder(self) -> None:
        self.clean_id()
        info = self.secret.lstat()
        self.assertTrue(stat.S_ISREG(info.st_mode))
        self.assertEqual(stat.S_IMODE(info.st_mode), 0o600)
        self.assertEqual(info.st_size, 32)
        self.assertEqual(stat.S_IMODE(self.secret.parent.stat().st_mode), 0o700)

    def test_a_secret_with_a_wrong_mode_is_refused_and_kept(self) -> None:
        self.clean_id()
        self.secret.chmod(0o644)
        self.assert_refused("has mode 644, not 600")

    def test_a_secret_with_a_wrong_size_is_refused_and_kept(self) -> None:
        self.clean_id()
        self.secret.write_bytes(self.secret.read_bytes()[:16])
        self.assert_refused("has 16 bytes, not 32")

    def test_a_symlink_at_the_secret_path_is_refused(self) -> None:
        self.base.mkdir(parents=True)
        (self.base / state.AUTHORITY).mkdir(mode=0o700)
        target = write(self.base / "other.json", {})
        self.secret.symlink_to(target)
        with self.assertRaisesRegex(TaskError, "cannot open the clean id secret"):
            self.clean_id()
        self.assertTrue(self.secret.is_symlink())


if __name__ == "__main__":
    unittest.main()
