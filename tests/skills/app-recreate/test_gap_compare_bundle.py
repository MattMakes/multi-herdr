from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import json
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind, write_files
from intakelib.recreate import authority, cmd_compare_bundle, compare_bundle, state
from intakelib.task import TaskError

CART = ('export function cartQuantityBadge(cartLines) {\n'
        '  const quantityTotal = cartLines.reduce((sum, line) => sum + line.quantity, 0);\n'
        '  return renderBadgeText(quantityTotal, "cart-quantity-badge", "items-in-basket");\n'
        '}\n')
TOTAL_OLD = ('export function basketGrandTotal(basketRows, taxRate) {\n'
             '  const subtotalValue = basketRows.map((row) => row.price).reduce(addPrices, 0);\n'
             '  return roundCurrency(subtotalValue * (1 + taxRate), "basket-grand-total");\n'
             '}\n')
TOTAL_NEW = TOTAL_OLD.replace("taxRate", "vatRate")
LEDGER = ('export function ledgerBalance(entries) {\n'
          '  let runningTotal = 0;\n'
          '  for (const entry of entries) {\n'
          '    runningTotal += entry.amount * entry.rate;\n'
          '  }\n'
          '  return formatLedger(runningTotal, "ledger-balance-label", "credit-note");\n'
          '}\n'
          'export function formatLedger(value, label, kind) {\n'
          '  return label + ":" + kind + ":" + value.toFixed(2) + "ledger-suffix";\n'
          '}\n'
          'export function auditLedger(journal) {\n'
          '  return journal.filter((line) => line.flagged).map((line) => line.reference).join("audit-sep");\n'
          '}\n')
LEDGER_MIN = ('function ledgerBalance(e){let t=0;for(const n of e){t+=n.amount*n.rate}'
              'return formatLedger(t,"ledger-balance-label","credit-note")}'
              'function formatLedger(e,a,b){return a+":"+b+":"+e.toFixed(2)+"ledger-suffix"}'
              'function auditLedger(j){return j.filter(l=>l.flagged).map(l=>l.reference).join("audit-sep")}\n')
ADMIN = ('export function revokeOperatorBadge(badgeRegistry, operatorHandle, revocationNote) {\n'
         '  const revokedAt = badgeRegistry.clockSource();\n'
         '  badgeRegistry.revocations.push({ operatorHandle, revokedAt, revocationNote,\n'
         '    reason: "badge-revoked-by-admin", channel: "admin-console-audit" });\n'
         '  return badgeRegistry.revocations.length + operatorHandle.length;\n'
         '}\n')
GHOST = ('export function phantomTelemetryBeacon(beaconQueue, flushWindow) {\n'
         '  const beaconPayload = beaconQueue.splice(0, flushWindow);\n'
         '  return transmitBeacon(beaconPayload, "phantom-beacon-endpoint", "telemetry-v9");\n'
         '}\n'
         'export function phantomRetryPlan(retryBudget, backoffSeed) {\n'
         '  return scheduleRetry(retryBudget, backoffSeed, "phantom-retry-plan", "jitter-window");\n'
         '}\n')
LEFTPAD = ('module.exports = function padLeftString(inputString, targetLength, padCharacter) {\n'
           '  var paddingNeeded = targetLength - inputString.length;\n'
           '  return repeatCharacter(padCharacter || "pad-space", paddingNeeded) + inputString + "pad-end";\n'
           '};\n'
           'module.exports.padRightString = function padRightString(sourceText, widthWanted) {\n'
           '  return sourceText + repeatCharacter("pad-space", widthWanted - sourceText.length);\n'
           '};\n')
SOURCE = {
    "src/cart.js": CART,
    "src/basket/total.ts": TOTAL_OLD,
    "src/ledger.js": LEDGER,
    "src/admin.js": ADMIN,
    "src/tiny.js": "export const one = 1;\n",
    "server/main.py": "def handler(request):\n    return request\n",
}
NAMES = ["webpack://shop/./src/cart.js", "webpack://shop/./src/basket/total.ts",
         "webpack://shop/./node_modules/leftpad/index.js", "webpack://shop/./src/ghost.js"]


def source_map(names: list[str], contents: list[str | None]) -> str:
    return json.dumps({"version": 3, "sources": names, "names": [], "mappings": "AAAA",
                       "sourcesContent": contents})


BUNDLE = {
    "dist/app.js": 'var a="cart-quantity-badge";\n//# sourceMappingURL=app.js.map\n',
    "dist/app.js.map": source_map(NAMES, [CART, TOTAL_NEW, LEFTPAD, GHOST]),
    "dist/plain.js": LEDGER_MIN,
}


def namespace(c: Path, web: Path | None = None, full: bool = True) -> argparse.Namespace:
    return argparse.Namespace(task=str(c), web_task=str(web) if web else None, json=full)


class CompareBundleCase(RecreateTestCase):
    def acquired(self, name: str, files: dict[str, str]) -> Path:
        folder = write_files(self.tmp / name, files)
        return Path(self.ok("acquire", str(folder))["task_dir"])

    def captured(self, c: Path, files: dict[str, str], name: str = "bundle") -> str:
        out = self.ok("web", "bundle", "--task", str(c), "--bundle", str(write_files(self.tmp / name, files)))
        return out["capture_id"]

    def pair(self) -> tuple[Path, Path]:
        c = self.acquired("app", SOURCE)
        w = self.acquired("site", {"index.txt": "placeholder\n"})
        self.captured(w, BUNDLE)
        return c, w

    def compare(self, *args: str):
        return self.run_recreate("compare-bundle", *args)

    def in_process(self, c: Path, web: Path | None = None) -> tuple[int, dict]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = cmd_compare_bundle.run(namespace(c, web))
        return code, json.loads(out.getvalue()) if code == 0 else {}

    def refused(self, *args: str) -> str:
        r = self.compare(*args)
        self.assertEqual(r.returncode, 2, r.stderr)
        return r.stderr

    def record(self, c: Path) -> dict:
        return json.loads((c / "compare-bundle.json").read_text(encoding="utf-8"))

    def capture_doc(self, w: Path) -> tuple[Path, dict]:
        path = next((w / "runs").glob("w-*/capture.json"))
        return path, json.loads(path.read_text(encoding="utf-8"))


class NormalCaseTest(CompareBundleCase):
    def setUp(self) -> None:
        super().setUp()
        self.c, self.w = self.pair()
        r = self.compare("--task", str(self.c), "--web-task", str(self.w), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.out = json.loads(r.stdout)
        self.doc = self.record(self.c)
        self.files = {row["path"]: row for row in self.doc["source_files"]}
        self.shipped = {row["name"] or row["url"]: row for row in self.doc["shipped"]}

    def test_the_record_is_valid_bound_in_a_and_printed(self):
        self.assertEqual(self.schema_errors(self.doc, "compare-bundle"), [])
        self.assertEqual(self.out, self.doc)
        t = state.load(str(self.c))
        self.assertEqual(json.loads(authority.check(t, self.c / "compare-bundle.json")), self.doc)
        self.assertEqual(self.doc["web_task_id"], self.w.name)
        self.assertEqual(self.doc["task_id"], self.c.name)

    def test_a_source_file_with_the_digest_of_an_original_ships_exactly(self):
        row = self.files["src/cart.js"]
        self.assertEqual((row["status"], row["method"], row["confidence"]), ("shipped", "digest", "exact"))
        self.assertEqual(row["original"], "src/cart.js")
        self.assertEqual(self.shipped["src/cart.js"]["status"], "sourced")
        self.assertEqual(self.shipped["src/cart.js"]["source"], "src/cart.js")

    def test_a_source_file_named_by_the_map_with_other_bytes_is_changed(self):
        row = self.files["src/basket/total.ts"]
        self.assertEqual((row["status"], row["method"]), ("changed", "name"))
        self.assertEqual(self.shipped["src/basket/total.ts"]["method"], "name")

    def test_a_minified_script_without_map_matches_by_shingles(self):
        row = self.files["src/ledger.js"]
        self.assertEqual((row["status"], row["method"]), ("shipped", "shingle"))
        self.assertGreaterEqual(row["score"], 0.5)
        self.assertIn(row["confidence"], ("high", "medium"))
        plain = self.shipped["dist/plain.js"]
        self.assertEqual((plain["kind"], plain["status"]), ("script", "sourced"))

    def test_a_source_file_with_no_shared_text_does_not_ship(self):
        row = self.files["src/admin.js"]
        self.assertEqual((row["status"], row["method"]), ("not-shipped", "shingle"))
        self.assertLess(row["score"], 0.2)
        self.assertIn(row["confidence"], ("medium", "low"))

    def test_a_file_with_too_little_text_is_unknown(self):
        row = self.files["src/tiny.js"]
        self.assertEqual((row["status"], row["confidence"]), ("unknown", None))
        self.assertIn("tokens", row["reason"])

    def test_a_file_without_a_web_extension_is_counted_not_compared(self):
        self.assertNotIn("server/main.py", self.files)
        self.assertEqual(self.doc["summary"]["not_compared"], 1)

    def test_shipped_code_without_source_is_named_and_vendor_is_marked(self):
        ghost = self.shipped["src/ghost.js"]
        self.assertEqual((ghost["status"], ghost["vendor"]), ("no-source", False))
        pad = self.shipped["node_modules/leftpad/index.js"]
        self.assertEqual((pad["status"], pad["vendor"]), ("no-source", True))
        self.assertNotIn("dist/app.js", self.shipped)

    def test_the_revision_is_given_as_counts_only(self):
        evidence = self.doc["revision_evidence"]
        self.assertEqual({k: evidence[k] for k in ("identical", "changed", "absent", "mapped")},
                         {"identical": 1, "changed": 1, "absent": 2, "mapped": 4})
        self.assertIn("not a claim", evidence["note"])

    def test_nothing_is_written_to_d_or_k(self):
        for t in (state.load(str(self.c)), state.load(str(self.w))):
            self.assertEqual([p for side in (t.d, t.k) for p in side.rglob("*") if p.is_file()], [])


class SameTaskTest(CompareBundleCase):
    def test_the_web_task_defaults_to_the_source_task(self):
        c = self.acquired("app", SOURCE)
        self.captured(c, BUNDLE)
        self.assertEqual(self.ok("compare-bundle", "--task", str(c), "--json")["web_task_id"], c.name)

    def test_a_map_source_without_content_is_an_unknown(self):
        c = self.acquired("app", SOURCE)
        self.captured(c, {"dist/app.js": "var a;\n//# sourceMappingURL=app.js.map\n",
                          "dist/app.js.map": source_map(["src/cart.js", "src/lost.js"], [CART, None])})
        doc = self.ok("compare-bundle", "--task", str(c), "--json")
        self.assertTrue(any("src/lost.js" in u and "sourcesContent" in u for u in doc["unknowns"]))

    def test_the_default_output_is_a_summary(self):
        c = self.acquired("app", SOURCE)
        self.captured(c, BUNDLE)
        out = self.ok("compare-bundle", "--task", str(c))
        self.assertEqual(out["artifact"], str(c / "compare-bundle.json"))
        self.assertNotIn("source_files", out)


class RefusalTest(CompareBundleCase):
    def test_a_web_task_is_not_a_source_tree(self):
        c = Path(self.ok("acquire", "https://shop.example", "--web",
                         "--allow-origin", "https://shop.example")["task_dir"])
        self.assertIn("no source tree", self.refused("--task", str(c)))
        self.assertFalse((c / "compare-bundle.json").exists())

    def test_a_task_without_capture_is_refused(self):
        c = self.acquired("app", SOURCE)
        self.assertIn("no recorded capture", self.refused("--task", str(c)))
        self.assertFalse((c / "compare-bundle.json").exists())

    def test_a_task_folder_that_is_not_a_task_is_refused(self):
        c, _ = self.pair()
        self.refused("--task", str(c), "--web-task", str(self.tmp))

    def test_a_changed_inventory_is_refused(self):
        c, w = self.pair()
        inventory = c / "inventory.json"
        inventory.write_text(inventory.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertIn("inventory.json", self.refused("--task", str(c), "--web-task", str(w)))

    def test_a_changed_capture_is_refused(self):
        c, w = self.pair()
        path, _ = self.capture_doc(w)
        path.write_text(path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertIn("capture.json", self.refused("--task", str(c), "--web-task", str(w)))


class DamageTest(CompareBundleCase):
    def test_a_changed_script_body_is_refused(self):
        c, w = self.pair()
        _, doc = self.capture_doc(w)
        plain = next(s for s in doc["scripts"] if s["url"] == "dist/plain.js")
        (w / plain["path"]).write_text("tampered", encoding="utf-8")
        self.assertIn(plain["path"], self.refused("--task", str(c), "--web-task", str(w)))

    def test_a_missing_original_is_refused(self):
        c, w = self.pair()
        _, doc = self.capture_doc(w)
        original = doc["scripts"][0]["originals"][0]
        (w / original["path"]).unlink()
        self.assertIn(original["path"], self.refused("--task", str(c), "--web-task", str(w)))

    def test_a_changed_quarantine_file_is_refused(self):
        c, w = self.pair()
        target = c / "quarantine" / "src" / "src" / "ledger.js"
        target.chmod(0o600)
        target.write_text("changed", encoding="utf-8")
        self.assertIn("src/ledger.js", self.refused("--task", str(c), "--web-task", str(w)))

    def test_a_capture_row_outside_its_scripts_folder_is_refused(self):
        c, w = self.pair()
        path, doc = self.capture_doc(w)
        doc["scripts"][0]["path"] = "inventory.json"
        bind(w, path, doc)
        self.assertIn("scripts folder", self.refused("--task", str(c), "--web-task", str(w)))

    def test_a_capture_with_the_wrong_shape_is_refused(self):
        c, w = self.pair()
        path, doc = self.capture_doc(w)
        doc["scripts"] = {"not": "a list"}
        bind(w, path, doc)
        self.assertIn("capture.json", self.refused("--task", str(c), "--web-task", str(w)))

    def test_a_capture_that_nests_too_deep_is_refused(self):
        c, w = self.pair()
        path, doc = self.capture_doc(w)
        deep: list = []
        for _ in range(200):
            deep = [deep]
        bind(w, path, {**doc, "excluded": deep})
        self.assertIn("nests deeper", self.refused("--task", str(c), "--web-task", str(w)))


class LimitTest(CompareBundleCase):
    def test_a_text_over_the_file_limit_is_unknown(self):
        c, w = self.pair()
        with mock.patch.object(cmd_compare_bundle, "MAX_FILE_BYTES", len(LEDGER) - 1):
            code, doc = self.in_process(c, w)
        self.assertEqual(code, 0)
        row = next(r for r in doc["source_files"] if r["path"] == "src/ledger.js")
        self.assertEqual((row["status"], row["method"]), ("unknown", None))
        self.assertIn("read limit", row["reason"])
        self.assertTrue(any(u.startswith("src/ledger.js:") for u in doc["unknowns"]))

    def test_texts_over_the_total_limit_are_unknown(self):
        c, w = self.pair()
        with mock.patch.object(cmd_compare_bundle, "MAX_TOTAL_BYTES", len(CART) + 1):
            code, doc = self.in_process(c, w)
        self.assertEqual(code, 0)
        reasons = [r["reason"] or "" for r in doc["source_files"] + doc["shipped"]]
        self.assertTrue(any("total read limit" in r for r in reasons))
        self.assertEqual(doc["limits"]["max_total_bytes"], len(CART) + 1)

    def test_a_json_input_over_its_limit_is_refused(self):
        c, w = self.pair()
        with mock.patch.object(cmd_compare_bundle, "MAX_JSON_BYTES", 64):
            with self.assertRaises(TaskError) as caught:
                self.in_process(c, w)
        self.assertIn("larger than 64 bytes", str(caught.exception))
        self.assertFalse((c / "compare-bundle.json").exists())


class RecordIntegrityTest(CompareBundleCase):
    def test_a_record_changed_after_its_authority_entry_is_refused_and_a_new_run_binds_it_again(self):
        c, w = self.pair()
        self.ok("compare-bundle", "--task", str(c), "--web-task", str(w))
        path = c / "compare-bundle.json"
        path.write_text(path.read_text(encoding="utf-8").replace('"exact"', '"high"'), encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(c)), path)
        self.ok("compare-bundle", "--task", str(c), "--web-task", str(w))
        body = authority.check(state.load(str(c)), path)
        self.assertEqual(hashlib.sha256(body).hexdigest(), hashlib.sha256(path.read_bytes()).hexdigest())


class RuleTest(CompareBundleCase):
    def test_names_lose_scheme_and_dot_parts(self):
        self.assertEqual(compare_bundle.normal_name("webpack://shop/./src/a.js"), "src/a.js")
        self.assertEqual(compare_bundle.normal_name("webpack:///../lib/b.ts"), "lib/b.ts")
        self.assertEqual(compare_bundle.normal_name("src/c.js"), "src/c.js")

    def test_a_name_that_fits_2_source_files_pairs_none(self):
        pairs, unknowns = compare_bundle.name_pairs(["util.js"], ["a/util.js", "b/util.js"])
        self.assertEqual(pairs, {})
        self.assertEqual(len(unknowns), 1)

    def test_a_name_pairs_only_at_a_segment_border(self):
        pairs, _ = compare_bundle.name_pairs(["src/xutil.js", "app/src/util.js"], ["util.js", "src/util.js"])
        self.assertEqual(pairs, {"app/src/util.js": "src/util.js"})

    def test_source_bands_at_their_borders(self):
        verdict = compare_bundle.source_verdict
        self.assertEqual(verdict(0.5, 32), ("shipped", "high"))
        self.assertEqual(verdict(0.5, 31), ("shipped", "medium"))
        self.assertEqual(verdict(0.4999, 40), ("shipped", "low"))
        self.assertEqual(verdict(0.2, 40), ("shipped", "low"))
        self.assertEqual(verdict(0.1999, 40), ("not-shipped", "medium"))
        self.assertEqual(verdict(0.1999, 10), ("not-shipped", "low"))
        self.assertEqual(verdict(0.0, 2), ("not-shipped", "medium"))

    def test_shipped_bands_at_their_borders(self):
        verdict = compare_bundle.shipped_verdict
        self.assertEqual([verdict(x) for x in (0.5, 0.4999, 0.2, 0.1999)],
                         ["sourced", "partial", "partial", "no-source"])

    def test_tokens_skip_comments_keywords_and_short_names(self):
        tokens = compare_bundle.tokens('// lostComment\nconst ab = "kept text"; /* gone */ return keptName;')
        self.assertEqual(tokens, ["s:kept text", "keptName"])
