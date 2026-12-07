from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[3]
INTAKE_SCRIPTS = REPO / "skills" / "skill-intake" / "scripts"
SCHEMA = REPO / "skills" / "app-recreate" / "schemas" / "unit-fixes.schema.json"
FLEET_ENV = ("HORCH_ROLE", "HORCH_RECORD_ID", "HERDR_PANE_ID", "HC_TERMINAL_ID", "HORCH_RUN_ID")
TASK_ID = "20261206-120000-a1b2c3"
UNIT = "u1"
OUT = f"units/{UNIT}/out/"
KINDS = {"ngram-overlap", "normalized-similarity", "line-run", "data-run", "security-rule"}

if str(INTAKE_SCRIPTS) not in sys.path:
    sys.path.insert(0, str(INTAKE_SCRIPTS))

RUNNER = (
    "import argparse, sys\n"
    f"sys.path.insert(0, {str(INTAKE_SCRIPTS)!r})\n"
    "from intakelib.task import TaskError\n"
    "from intakelib.recreate import cmd_copied_check as m\n"
    "p = argparse.ArgumentParser(prog='recreate copied-check')\n"
    "m.add_arguments(p)\n"
    "try:\n"
    "    sys.exit(m.run(p.parse_args(sys.argv[1:])))\n"
    "except TaskError as e:\n"
    "    print(f'recreate: {e}', file=sys.stderr)\n"
    "    sys.exit(2)\n"
)

SOURCE_INVENTORY = """from dataclasses import dataclass


@dataclass
class StockItem:
    sku: str
    quantity: int
    reorder_level: int


def restock_plan(items, supplier_lead_days):
    plan = []
    for item in items:
        shortfall = item.reorder_level - item.quantity
        if shortfall <= 0:
            continue
        buffer_units = max(2, shortfall // 3)
        order_size = shortfall + buffer_units * supplier_lead_days
        plan.append((item.sku, order_size))
    plan.sort(key=lambda pair: (-pair[1], pair[0]))
    return plan


def summarize_plan(plan):
    total_units = sum(size for _, size in plan)
    largest = plan[0][0] if plan else None
    return {"orders": len(plan), "units": total_units, "largest": largest}
"""

SOURCE_CART = """export function applyDiscounts(lines, coupons) {
  const totals = { gross: 0, saved: 0 };
  for (const line of lines) {
    const base = line.price * line.qty;
    let best = 0;
    for (const coupon of coupons) {
      if (coupon.sku !== line.sku && coupon.sku !== "*") {
        continue;
      }
      const cut = coupon.percent ? base * coupon.percent / 100 : coupon.flat;
      if (cut > best) {
        best = cut;
      }
    }
    totals.gross += base;
    totals.saved += Math.min(best, base);
  }
  totals.net = totals.gross - totals.saved;
  return totals;
}
"""

SOURCE_LEDGER = """pub struct Entry {
    pub account: String,
    pub cents: i64,
}

pub fn balance_by_account(entries: &[Entry]) -> Vec<(String, i64)> {
    let mut totals: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for entry in entries {
        let slot = totals.entry(entry.account.clone()).or_insert(0);
        *slot += entry.cents;
    }
    let mut rows: Vec<(String, i64)> = totals.into_iter().filter(|(_, c)| *c != 0).collect();
    rows.sort_by(|a, b| b.1.abs().cmp(&a.1.abs()).then(a.0.cmp(&b.0)));
    rows
}
"""

SOURCE_ROUTE = """package route

import "strings"

func Normalize(path string) string {
\tparts := strings.Split(path, "/")
\tkept := make([]string, 0, len(parts))
\tfor _, part := range parts {
\t\tif part == "" || part == "." {
\t\t\tcontinue
\t\t}
\t\tif part == ".." {
\t\t\tif len(kept) > 0 {
\t\t\t\tkept = kept[:len(kept)-1]
\t\t\t}
\t\t\tcontinue
\t\t}
\t\tkept = append(kept, strings.ToLower(part))
\t}
\treturn "/" + strings.Join(kept, "/")
}
"""

SOURCE_RATES = """{
  "zones": [
    {"code": "north", "base": 412, "per_kg": 37, "max_kg": 25},
    {"code": "south", "base": 389, "per_kg": 41, "max_kg": 30},
    {"code": "east", "base": 455, "per_kg": 33, "max_kg": 20},
    {"code": "west", "base": 367, "per_kg": 45, "max_kg": 35}
  ]
}
"""

SOURCE_LIMITS = "LIMITS = [17, 42, 99, 250]\n"

SOURCE_README = """# Stockroom

Stockroom keeps a running tally of shelf quantities and drafts purchase orders
whenever an item drops below its reorder level. Orders are padded by a safety
buffer that grows with the supplier lead time, and the largest orders are
listed first so the buyer can approve them quickly before the weekly cutoff.
"""

SOURCE_MAIN_GO = "package main\n\nfunc main() {\n}\n"
SOURCE_INIT_PY = 'from .core import run\n\n__all__ = ["run"]\n'

SOURCES = {
    "app/inventory.py": SOURCE_INVENTORY,
    "web/cart.js": SOURCE_CART,
    "core/ledger.rs": SOURCE_LEDGER,
    "pkg/route/route.go": SOURCE_ROUTE,
    "data/rates.json": SOURCE_RATES,
    "app/limits.py": SOURCE_LIMITS,
    "README.md": SOURCE_README,
    "cmd/main.go": SOURCE_MAIN_GO,
    "app/__init__.py": SOURCE_INIT_PY,
}

RENAMED_CART = """export function reduceBasket(rows, vouchers) {
    const acc = { full: 0, off: 0 };
    for (const row of rows) {
        const amount = row.cost * row.count;
        let top = 0;
        for (const v of vouchers) {
            if (v.code !== row.code && v.code !== "*") { continue; }
            const delta = v.pct ? amount * v.pct / 100 : v.fixed;
            if (delta > top) { top = delta; }
        }
        acc.full += amount;
        acc.off += Math.min(top, amount);
    }
    acc.final = acc.full - acc.off;
    return acc;
}
"""

RENAMED_LEDGER = """pub struct Posting {
    pub holder: String,
    pub amount: i64,
}

pub fn net_positions(postings: &[Posting]) -> Vec<(String, i64)> {
    let mut sums: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for posting in postings {
        let cell = sums.entry(posting.holder.clone()).or_insert(0);
        *cell += posting.amount;
    }
    let mut out: Vec<(String, i64)> = sums.into_iter().filter(|(_, v)| *v != 0).collect();
    out.sort_by(|x, y| y.1.abs().cmp(&x.1.abs()).then(x.0.cmp(&y.0)));
    out
}
"""

LINE_RUN_GO = """package paths

import "strings"

func Tidy(path string) []string {
\tparts := strings.Split(path, "/")
\tkept := make([]string, 0, len(parts))
\tfor _, part := range parts {
\t\tif part == "" || part == "." {
\t\t\tcontinue
\t\t}
\t\tkept = append(kept, part)
\t}
\treturn kept
}
"""

SHORT_RUN_GO = """package walk

func Skip(part string) bool {
\tif part == "" || part == "." {
\t\tcontinue
\t}
\treturn false
}
"""

COPIED_RATES_JSON = """{
  "regions": [
    {"id": "north", "flat": 412, "kg": 37, "cap": 25},
    {"id": "south", "flat": 389, "kg": 41, "cap": 30},
    {"id": "east", "flat": 455, "kg": 33, "cap": 20},
    {"id": "west", "flat": 367, "kg": 45, "cap": 35}
  ]
}
"""

COPIED_RATES_PY = """from typing import NamedTuple


class Zone(NamedTuple):
    name: str
    flat: int
    per_kilo: int
    cap: int


ZONES = [
    Zone("north", 412, 37, 25),
    Zone("south", 389, 41, 30),
    Zone("east", 455, 33, 20),
    Zone("west", 367, 45, 35),
]
"""

COPIED_RATES_PY_TUPLES = """ZONES = [
    ("north", 412, 37, 25),
    ("south", 389, 41, 30),
    ("east", 455, 33, 20),
    ("west", 367, 45, 35),
]
"""

COPIED_RATES_YAML = """regions:
  - id: north
    flat: 412
    kg: 37
    cap: 25
  - id: south
    flat: 389
    kg: 41
    cap: 30
"""

COPIED_RATES_RUST = """pub const ZONES: [(&str, u32, u32, u32); 4] = [
    ("north", 412, 37, 25),
    ("south", 389, 41, 30),
    ("east", 455, 33, 20),
    ("west", 367, 45, 35),
];
"""

COPIED_RATES_TOML = """[[regions]]
id = "north"
flat = 412
kg = 37
cap = 25

[[regions]]
id = "south"
flat = 389
kg = 41
cap = 30
"""

CLEAN_PY = """from typing import Iterable, NamedTuple


class Need(NamedTuple):
    code: str
    count: int


def order_needs(stock: Iterable, lead_time: int) -> list[Need]:
    needs = []
    for record in stock:
        gap = record.reorder_level - record.quantity
        if gap > 0:
            padding = gap // 3 if gap >= 6 else 2
            needs.append(Need(record.sku, gap + padding * lead_time))
    return sorted(needs, key=lambda n: (n.count * -1, n.code))


def describe(needs: list[Need]) -> dict:
    if not needs:
        return {"orders": 0, "units": 0, "largest": None}
    units = 0
    for need in needs:
        units += need.count
    return {"orders": len(needs), "units": units, "largest": needs[0].code}
"""

CLEAN_JS = """const bestCut = (amount, offers) =>
  offers.reduce((top, offer) => {
    const value = offer.percent ? (amount * offer.percent) / 100 : offer.flat;
    return Math.max(top, value);
  }, 0);

export function priceBasket(rows, offers) {
  let gross = 0;
  let saved = 0;
  rows.forEach((row) => {
    const amount = row.price * row.qty;
    const usable = offers.filter((o) => o.sku === "*" || o.sku === row.sku);
    gross += amount;
    saved += Math.min(bestCut(amount, usable), amount);
  });
  return { gross, saved, net: gross - saved };
}
"""

CLEAN_RS = """use std::collections::HashMap;

pub struct Posting {
    pub holder: String,
    pub amount: i64,
}

pub fn positions(list: &[Posting]) -> Vec<(String, i64)> {
    let mut sums: HashMap<&str, i64> = HashMap::new();
    list.iter().for_each(|p| *sums.entry(p.holder.as_str()).or_default() += p.amount);
    let mut out: Vec<(String, i64)> = sums
        .into_iter()
        .filter_map(|(k, v)| if v == 0 { None } else { Some((k.to_string(), v)) })
        .collect();
    out.sort_unstable_by_key(|(k, v)| (std::cmp::Reverse(v.abs()), k.clone()));
    out
}
"""

CLEAN_GO = """package route

import "strings"

func Clean(raw string) string {
\tvar stack []string
\tfor _, seg := range strings.Split(raw, "/") {
\t\tswitch seg {
\t\tcase "", ".":
\t\tcase "..":
\t\t\tif n := len(stack); n > 0 {
\t\t\t\tstack = stack[:n-1]
\t\t\t}
\t\tdefault:
\t\t\tstack = append(stack, strings.ToLower(seg))
\t\t}
\t}
\treturn "/" + strings.Join(stack, "/")
}
"""

CLEAN_README = """# Shelf planner

The planner reads current counts for each product. When a count falls under
its trigger point, it proposes a purchase. Each proposal adds extra stock in
proportion to how many days delivery takes. Big proposals come first in the
output, which makes review fast for whoever signs off.
"""

CLEAN_JSON = """{
  "regions": [
    {"id": "alpha", "flat": 10, "kg": 2, "cap": 50},
    {"id": "beta", "flat": 12, "kg": 3, "cap": 40}
  ]
}
"""

CLEAN_FILES = {
    "plan/needs.py": CLEAN_PY,
    "ui/basket.js": CLEAN_JS,
    "src/positions.rs": CLEAN_RS,
    "route/clean.go": CLEAN_GO,
    "docs/overview.md": CLEAN_README,
    "config/regions.json": CLEAN_JSON,
}


def write_tree(root: Path, files: dict[str, str]) -> None:
    for rel, text in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")


class CopiedCheckTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(prefix="recreate-copied-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        self.base = self.tmp / "state" / "app-recreate"
        self.c = self.base / "contaminated" / TASK_ID
        self.k = self.base / "clean" / TASK_ID
        for side in ("contaminated", "drafts", "clean"):
            (self.base / side / TASK_ID).mkdir(parents=True, mode=0o700)
        manifest = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-06T12:00:00+00:00",
                    "phase": "created"}
        (self.c / "task.json").write_text(json.dumps(manifest), encoding="utf-8")
        write_tree(self.c / "quarantine" / "src", SOURCES)
        self.out = self.k / "units" / UNIT / "out"
        self.out.mkdir(parents=True)
        self.env = {k: v for k, v in os.environ.items()
                    if not (k.endswith("_API_KEY") or k in FLEET_ENV or k.startswith(("SKILL_INTAKE_", "APP_RECREATE_")))}
        self.env["HOME"] = str(self.tmp / "home")
        self.env["XDG_STATE_HOME"] = str(self.tmp / "state")

    def check(self, *extra: str, unit: str = UNIT) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, "-I", "-B", "-c", RUNNER, "--task", str(self.c), "--unit", unit, *extra],
            capture_output=True, text=True, env=self.env, timeout=120, cwd=self.tmp,
        )

    def clean(self, files: dict[str, str]) -> None:
        write_tree(self.out, files)

    def failed(self, *extra: str) -> tuple[dict, dict]:
        r = self.check(*extra)
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        self.assert_source_blind(r.stdout + r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(doc["status"], "fail")
        path = self.k / "units" / UNIT / "fixes.json"
        self.assertTrue(path.is_file())
        raw = path.read_text(encoding="utf-8")
        self.assert_source_blind(raw)
        fixes = json.loads(raw)
        self.assert_schema(fixes)
        self.assertEqual(fixes["fixes"], doc["fixes"])
        return doc, fixes

    def passed(self, *extra: str) -> dict:
        r = self.check(*extra)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assert_source_blind(r.stdout + r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(doc["status"], "pass")
        self.assertEqual(doc["fixes"], [])
        self.assertFalse((self.k / "units" / UNIT / "fixes.json").exists())
        return doc

    def assert_schema(self, fixes: dict) -> None:
        from intakelib import schema

        errors = schema.validate(fixes, json.loads(SCHEMA.read_text(encoding="utf-8")))
        self.assertEqual(errors, [])

    def assert_source_blind(self, text: str) -> None:
        forbidden = {"quarantine", "contaminated", str(self.c)}
        for rel, body in SOURCES.items():
            forbidden.add(rel)
            forbidden.add(Path(rel).name)
            forbidden.update(line.strip() for line in body.splitlines() if len(line.strip()) > 12)
        for word in sorted(forbidden):
            self.assertNotIn(word, text)

    def kinds_for(self, fixes: dict, rel: str) -> set[str]:
        return {f["check_kind"] for f in fixes["fixes"] if f["file"] == OUT + rel}

    def test_verbatim_copies_fail_ngram_overlap_in_every_language(self) -> None:
        self.clean({"a/stock.py": SOURCE_INVENTORY, "b/basket.js": SOURCE_CART,
                    "c/book.rs": SOURCE_LEDGER, "d/norm.go": SOURCE_ROUTE})
        _, fixes = self.failed()
        for rel in ("a/stock.py", "b/basket.js", "c/book.rs", "d/norm.go"):
            self.assertIn("ngram-overlap", self.kinds_for(fixes, rel), rel)

    def test_verbatim_prose_copy_fails_ngram_and_prose_similarity(self) -> None:
        self.clean({"docs/about.md": SOURCE_README})
        _, fixes = self.failed()
        self.assertEqual(self.kinds_for(fixes, "docs/about.md"), {"ngram-overlap", "normalized-similarity", "line-run"})
        rules = {f["rule_id"] for f in fixes["fixes"] if f["check_kind"] == "normalized-similarity"}
        self.assertEqual(rules, {"CT-NORM-PROSE"})

    def test_identifier_renamed_copies_fail_normalized_similarity(self) -> None:
        self.clean({"ui/reduce.js": RENAMED_CART, "src/net.rs": RENAMED_LEDGER})
        _, fixes = self.failed()
        for rel in ("ui/reduce.js", "src/net.rs"):
            entries = [f for f in fixes["fixes"] if f["file"] == OUT + rel and f["check_kind"] == "normalized-similarity"]
            self.assertTrue(entries, rel)
            self.assertEqual({f["rule_id"] for f in entries}, {"CT-NORM-CODE"})
        self.assertEqual(self.kinds_for(fixes, "ui/reduce.js"), {"normalized-similarity"})

    def test_five_consecutive_identical_lines_fail_line_run_with_exact_range(self) -> None:
        self.clean({"paths/tidy.go": LINE_RUN_GO})
        _, fixes = self.failed()
        runs = [f for f in fixes["fixes"] if f["check_kind"] == "line-run"]
        self.assertEqual(runs, [{"file": OUT + "paths/tidy.go", "lines": [6, 10], "check_kind": "line-run",
                                 "rule_id": "CT-LINE-RUN"}])

    def test_copied_data_tables_fail_data_run_with_renamed_keys(self) -> None:
        self.clean({"config/regions.json": COPIED_RATES_JSON, "plan/zones.py": COPIED_RATES_PY,
                    "plan/tuples.py": COPIED_RATES_PY_TUPLES, "config/regions.yaml": COPIED_RATES_YAML,
                    "src/zones.rs": COPIED_RATES_RUST, "config/regions.toml": COPIED_RATES_TOML})
        _, fixes = self.failed()
        runs = {f["file"]: f["lines"] for f in fixes["fixes"] if f["check_kind"] == "data-run"}
        self.assertEqual(runs[OUT + "config/regions.toml"], [2, 11])
        self.assertEqual(runs[OUT + "config/regions.json"], [3, 6])
        self.assertEqual(runs[OUT + "plan/zones.py"], [12, 15])
        self.assertEqual(runs[OUT + "plan/tuples.py"], [2, 5])
        self.assertEqual(runs[OUT + "config/regions.yaml"], [2, 9])
        self.assertEqual(runs[OUT + "src/zones.rs"], [2, 5])
        self.assertEqual({f["rule_id"] for f in fixes["fixes"] if f["check_kind"] == "data-run"}, {"CT-DATA-RUN"})

    def test_a_verbatim_copy_fails_under_each_of_the_18_language_extensions(self) -> None:
        names = [f"lang/copy{ext}" for ext in (".js", ".ts", ".py", ".rs", ".go", ".java", ".kt", ".swift", ".c",
                                               ".cpp", ".cs", ".rb", ".php", ".scala", ".lua", ".sh", ".html",
                                               ".css")]
        self.clean({name: SOURCE_INVENTORY for name in names})
        doc, fixes = self.failed()
        self.assertEqual(doc["files_checked"], 18)
        for name in names:
            self.assertIn("ngram-overlap", self.kinds_for(fixes, name), name)

    def test_tiny_boilerplate_below_the_floor_passes(self) -> None:
        self.clean({"cmd/app/main.go": SOURCE_MAIN_GO, "pkg/__init__.py": SOURCE_INIT_PY})
        self.passed()

    def test_clean_room_rewrites_pass_in_every_language(self) -> None:
        self.clean(CLEAN_FILES)
        doc = self.passed()
        self.assertEqual(doc["files_checked"], len(CLEAN_FILES))
        self.assertEqual(doc["references_indexed"], len(SOURCES))

    def test_config_file_raises_a_limit_and_cli_overrides_the_config(self) -> None:
        self.clean({"ui/reduce.js": RENAMED_CART})
        self.failed()
        config = self.tmp / "limits.json"
        config.write_text(json.dumps({"code_similarity": 1.0}), encoding="utf-8")
        doc = self.passed("--config", str(config))
        self.assertEqual(doc["limits"]["code_similarity"], 1.0)
        self.failed("--config", str(config), "--code-similarity", "0.3")

    def test_config_file_lowers_the_data_run_limit(self) -> None:
        self.clean({"plan/thresholds.py": "THRESHOLDS = [17, 42, 99, 250]\n"})
        self.passed()
        config = self.tmp / "limits.json"
        config.write_text(json.dumps({"data_run": 4}), encoding="utf-8")
        _, fixes = self.failed("--config", str(config))
        self.assertEqual(fixes["fixes"], [{"file": OUT + "plan/thresholds.py", "lines": [1, 1], "check_kind": "data-run",
                                           "rule_id": "CT-DATA-RUN"}])
        self.passed("--config", str(config), "--data-run", "6")

    def test_cli_lowers_the_line_run_limit(self) -> None:
        self.clean({"walk/skip.go": SHORT_RUN_GO})
        self.passed()
        _, fixes = self.failed("--line-run", "2")
        self.assertEqual(fixes["fixes"], [{"file": OUT + "walk/skip.go", "lines": [4, 5], "check_kind": "line-run",
                                           "rule_id": "CT-LINE-RUN"}])

    def test_a_pass_removes_a_stale_fix_list(self) -> None:
        self.clean({"a/stock.py": SOURCE_INVENTORY})
        self.failed()
        (self.out / "a" / "stock.py").write_text(CLEAN_PY, encoding="utf-8")
        self.passed()

    def test_fix_entries_hold_only_the_four_clean_side_fields(self) -> None:
        self.clean({"a/stock.py": SOURCE_INVENTORY, "ui/reduce.js": RENAMED_CART, "paths/tidy.go": LINE_RUN_GO,
                    "config/regions.json": COPIED_RATES_JSON})
        doc, fixes = self.failed()
        self.assertEqual(set(fixes), {"unit", "fixes"})
        self.assertEqual(fixes["unit"], UNIT)
        for entry in fixes["fixes"]:
            self.assertEqual(set(entry), {"file", "lines", "check_kind", "rule_id"})
            self.assertTrue(entry["file"].startswith(OUT))
            self.assertIn(entry["check_kind"], KINDS)
            self.assertLessEqual(entry["lines"][0], entry["lines"][1])
        self.assertEqual(fixes["fixes"], sorted(fixes["fixes"], key=lambda f: (f["file"], f["lines"], f["check_kind"])))
        self.assertEqual(doc["fixes_file"], f"units/{UNIT}/fixes.json")

    def test_bad_input_exits_2(self) -> None:
        self.clean({"a/x.py": "x = 1\n"})
        config = self.tmp / "bad.json"
        config.write_text(json.dumps({"code_similarty": 0.5}), encoding="utf-8")
        self.assertEqual(self.check("--config", str(config)).returncode, 2)
        self.assertEqual(self.check("--code-similarity", "1.5").returncode, 2)
        self.assertEqual(self.check("--line-run", "0").returncode, 2)
        self.assertEqual(self.check(unit="../u1").returncode, 2)
        self.assertEqual(self.check(unit="missing").returncode, 2)


if __name__ == "__main__":
    unittest.main()
