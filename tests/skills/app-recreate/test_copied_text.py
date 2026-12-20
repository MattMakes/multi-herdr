from __future__ import annotations

import hashlib
import json
import re
import subprocess
import unittest
from pathlib import Path

from base import RecreateTestCase, bind, load_schema, write_files

from intakelib.recreate import copied_text, state

UNIT = "u-1a2b3c4d5e6f"
OUT = f"units/{UNIT}/out/"
KINDS = {"ngram-overlap", "normalized-similarity", "line-run", "data-run", "security-rule"}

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


class CopiedCheckTest(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.task = state.create(self.state / "app-recreate")
        self.c = self.task.c
        self.k = self.task.k
        self.add_sources(SOURCES)
        self.out = self.k / "units" / UNIT / "out"
        self.out.mkdir(parents=True)

    def add_sources(self, files: dict[str, str | bytes]) -> None:
        write_files(self.c / "quarantine" / "src", files)
        self.bind_inventory()

    def bind_inventory(self) -> None:
        src = self.c / "quarantine" / "src"
        rows = [{"path": p.relative_to(src).as_posix(), "sha256": hashlib.sha256(p.read_bytes()).hexdigest(),
                 "role": "source"} for p in sorted(src.rglob("*")) if p.is_file()]
        bind(self.c, self.c / "inventory.json", {"task_id": self.task.id, "files": rows, "source": None})

    def clear_sources(self) -> None:
        for path in sorted((self.c / "quarantine").rglob("*"), reverse=True):
            path.rmdir() if path.is_dir() else path.unlink()
        self.bind_inventory()

    def check(self, *extra: str, unit: str = UNIT) -> subprocess.CompletedProcess:
        return self.run_recreate("copied-check", "--task", str(self.c), "--unit", unit, *extra)

    def clean(self, files: dict[str, str]) -> None:
        write_files(self.out, files)

    def failed(self, *extra: str) -> tuple[dict, dict]:
        r = self.check(*extra)
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        self.assert_source_blind(r.stdout + r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(doc["status"], "fail")
        self.assertFalse((self.k / "units" / UNIT / "fixes.json").exists())
        fixes = {"unit": UNIT, "fixes": doc["fixes"]}
        self.assert_schema(fixes)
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
        self.assertEqual(self.schema_errors(fixes, "unit-fixes"), [])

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
        runs: dict[str, list] = {}
        for f in fixes["fixes"]:
            if f["check_kind"] == "data-run":
                runs.setdefault(f["file"], []).append(f["lines"])
        self.assertEqual(runs, {OUT + "config/regions.toml": [[2, 11]], OUT + "config/regions.json": [[3, 6]],
                                OUT + "plan/zones.py": [[12, 15]], OUT + "plan/tuples.py": [[2, 5]],
                                OUT + "config/regions.yaml": [[2, 9]], OUT + "src/zones.rs": [[2, 5]]})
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
        self.assertEqual(doc["references"], {"text": len(SOURCES), "binary": 0, "not_compared": 0})
        self.assertEqual(doc["unchecked"], [])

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

    def test_copied_check_never_changes_the_fix_list_of_gate2(self) -> None:
        listing = {"unit": UNIT, "fixes": [{"file": OUT + "plan/needs.py", "lines": [3, 3],
                                            "check_kind": "security-rule", "rule_id": "SCR-07"}]}
        path = bind(self.c, self.k / "units" / UNIT / "fixes.json", listing)
        before = path.read_bytes()
        self.clean({"a/stock.py": SOURCE_INVENTORY})
        self.assertEqual(self.check().returncode, 3)
        self.assertEqual(path.read_bytes(), before)
        (self.out / "a" / "stock.py").write_text(CLEAN_PY, encoding="utf-8")
        self.assertEqual(self.check().returncode, 0)
        self.assertEqual(path.read_bytes(), before)

    def test_fix_entries_hold_only_the_four_clean_side_fields(self) -> None:
        self.clean({"a/stock.py": SOURCE_INVENTORY, "ui/reduce.js": RENAMED_CART, "paths/tidy.go": LINE_RUN_GO,
                    "config/regions.json": COPIED_RATES_JSON})
        doc, fixes = self.failed()
        self.assertEqual(doc["unit"], UNIT)
        self.assertEqual(len({f["file"] for f in doc["fixes"]}), 4)
        for entry in doc["fixes"]:
            self.assertEqual(set(entry), {"file", "lines", "check_kind", "rule_id"})
            self.assertTrue(entry["file"].startswith(OUT))
            self.assertIn(entry["check_kind"], KINDS)
            self.assertEqual(len(entry["lines"]), 2)
            self.assertLessEqual(entry["lines"][0], entry["lines"][1])
        keys = [json.dumps(f, sort_keys=True) for f in doc["fixes"]]
        self.assertEqual(keys, sorted(set(keys)))
        self.assertNotIn("fixes_file", doc)

    def test_bad_input_exits_2(self) -> None:
        self.clean({"a/x.py": "x = 1\n"})
        config = self.tmp / "bad.json"
        config.write_text(json.dumps({"code_similarty": 0.5}), encoding="utf-8")
        self.assertEqual(self.check("--config", str(config)).returncode, 2)
        self.assertEqual(self.check("--code-similarity", "1.5").returncode, 2)
        self.assertEqual(self.check("--line-run", "0").returncode, 2)
        for unit in ("../" + UNIT, "u1", "missing", UNIT.upper(), UNIT + "0"):
            r = self.check(unit=unit)
            self.assertEqual(r.returncode, 2, unit)
            self.assertIn("bad unit id", r.stderr, unit)
        r = self.check(unit="u-000000000000")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("has no clean folder", r.stderr)

    def test_empty_clean_folder_does_not_pass(self) -> None:
        r = self.check()
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual((doc["status"], doc["files_checked"]), ("fail", 0))
        self.assertIn(f"K/{OUT} holds no file to check", doc["notes"])

    def test_symlinked_out_folder_is_refused(self) -> None:
        self.out.rmdir()
        self.out.symlink_to(self.c / "quarantine" / "src")
        r = self.check()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("not a folder", r.stderr)

    def test_binary_and_oversized_outputs_do_not_pass_as_checked(self) -> None:
        (self.out / "blob.bin").write_bytes(b"\0" + SOURCE_INVENTORY.encode())
        (self.out / "big.txt").write_bytes(b"a" * 1_000_001)
        r = self.check()
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual((doc["status"], doc["files_checked"]), ("fail", 0))
        self.assertEqual(doc["unchecked"], [OUT + "big.txt", OUT + "blob.bin"])

    def test_scaffold_unit_checks_the_shared_clean_folder(self) -> None:
        write_files(self.k / "out", {"lib/stock.py": SOURCE_INVENTORY})
        r = self.check(unit="scaffold")
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        files = {f["file"] for f in json.loads(r.stdout)["fixes"]}
        self.assertEqual(files, {"out/lib/stock.py"})

    def test_captured_web_scripts_alone_are_a_reference(self) -> None:
        self.clear_sources()
        digest = hashlib.sha256(SOURCE_CART.encode()).hexdigest()
        write_files(self.c / "runs" / "cap-1" / "scripts", {f"{digest}.js": SOURCE_CART})
        bind(self.c, self.c / "runs" / "cap-1" / "capture.json", {
            "capture_id": "cap-1", "scripts": [{"path": f"runs/cap-1/scripts/{digest}.js", "sha256": digest}]})
        self.clean({"ui/basket.js": SOURCE_CART})
        doc, _ = self.failed()
        self.assertEqual(doc["references"]["text"], 1)
        self.assertIn("ngram-overlap", self.kinds_for({"fixes": doc["fixes"]}, "ui/basket.js"))

    def test_no_outside_reference_is_refused(self) -> None:
        self.clear_sources()
        self.clean({"plan/needs.py": CLEAN_PY})
        r = self.check()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("no outside source to compare", r.stderr)

    def test_oversized_outside_file_makes_the_result_unverified(self) -> None:
        self.add_sources({"bundle.js": b"var a = 1;\n" * ((8 << 20) // 11 + 1)})
        self.clean(CLEAN_FILES)
        r = self.check()
        self.assertEqual(r.returncode, 13, r.stdout + r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual((doc["status"], doc["references"]["not_compared"]), ("unverified", 1))

    def test_negative_values_do_not_match_their_positive_values(self) -> None:
        self.add_sources({"data/offsets.json": POSITIVE_JSON})
        self.clean({"config/shift.json": NEGATIVE_JSON})
        doc = json.loads(self.check().stdout)
        self.assertNotIn("data-run", self.kinds_for({"fixes": doc["fixes"]}, "config/shift.json"))
        self.assertEqual(values("config/shift.json", NEGATIVE_JSON), NEGATIVE_VALUES)
        self.assertEqual(values("data/offsets.json", POSITIVE_JSON), [v.replace("-", "") for v in NEGATIVE_VALUES])

    def test_negative_yaml_values_match_the_same_values_in_json(self) -> None:
        self.add_sources({"data/offsets.yaml": NEGATIVE_YAML})
        self.clean({"config/shift.json": NEGATIVE_JSON})
        _, fixes = self.failed()
        self.assertIn("data-run", self.kinds_for(fixes, "config/shift.json"))

    def test_near_miss_values_do_not_match(self) -> None:
        self.add_sources({"data/offsets.yaml": NEGATIVE_YAML})
        near = NEGATIVE_JSON.replace("-3301", "-3302")
        self.clean({"config/shift.json": near})
        doc = json.loads(self.check().stdout)
        self.assertNotIn("data-run", self.kinds_for({"fixes": doc["fixes"]}, "config/shift.json"))
        self.assertEqual(values("config/shift.json", near), [v.replace("3301", "3302") for v in NEGATIVE_VALUES])
        self.assertEqual(values("data/offsets.yaml", NEGATIVE_YAML), NEGATIVE_VALUES)


POSITIVE_JSON = '{"offsets": [1103, 2207, 3301, 4409, 5503, 6607]}\n'
NEGATIVE_JSON = '{"shift": [-1103, -2207, -3301, -4409, -5503, -6607]}\n'
NEGATIVE_YAML = "offsets:\n  - -1103\n  - -2207\n  - -3301\n  - -4409\n  - -5503\n  - -6607\n"
NEGATIVE_VALUES = ["n:-1103", "n:-2207", "n:-3301", "n:-4409", "n:-5503", "n:-6607"]


def values(name: str, text: str) -> list[str]:
    return [v for seq in copied_text.data_sequences(copied_text.Doc(name, text)) for v in seq.items]
COMMENT_FORMS = {"python": "# {}", "ruby": "# {}", "shell": "# {}", "lua": "-- {}", "html": "<!-- {} -->",
                 "css": "/* {} */"}


class TokenizerTest(unittest.TestCase):
    def test_each_of_the_18_languages_drops_its_own_comments(self) -> None:
        self.assertEqual(len(copied_text.EXTENSIONS), 18)
        for lang in copied_text.EXTENSIONS:
            comment = COMMENT_FORMS.get(lang, "// {}").format("zzmarker")
            tokens = copied_text.lex(f"total = count\n{comment}\nreturn total\n", lang)
            self.assertNotIn("zzmarker", " ".join(t.text for t in tokens), lang)
            self.assertEqual([t.line for t in tokens if t.text == "return"], [3], lang)

    def test_unary_minus_joins_the_number_and_binary_minus_does_not(self) -> None:
        texts = [t.text for t in copied_text.signed(copied_text.lex("x = [-4, a - 5, (-6)]", "python"))]
        self.assertEqual(texts, ["x", "=", "[", "-4", ",", "a", "-", "5", ",", "(", "-6", ")", "]"])

    def test_minus_after_a_keyword_or_an_operator_keeps_the_sign_of_the_value(self) -> None:
        code = "def f(a):\n    if a:\n        return -1103\n    b = a * -2207\n    return (a) - 3301\n"
        self.assertEqual(values("plan/f.py", code), ["n:-1103", "n:-2207", "n:3301"])


class FixSchemaTest(RecreateTestCase):
    def entry(self, rel: str) -> dict:
        return {"unit": UNIT, "fixes": [{"file": rel, "lines": [1, 2], "check_kind": "line-run",
                                         "rule_id": "CT-LINE-RUN"}]}

    def test_fix_paths_refuse_dot_segments_at_every_depth(self) -> None:
        for rel in (OUT + "../x.py", OUT + "./x.py", OUT + "a/../x.py", OUT + "a/..", "out/../x.py"):
            self.assertTrue(self.schema_errors(self.entry(rel), "unit-fixes"), rel)
        for rel in (OUT + ".config/x.py", OUT + "a/..b.py", "out/x.py"):
            self.assertEqual(self.schema_errors(self.entry(rel), "unit-fixes"), [], rel)

    def test_record_paths_refuse_dot_segments_at_every_depth(self) -> None:
        schema = load_schema("unit-verify")
        pattern = schema["properties"]["files"]["items"]["properties"]["path"]["pattern"]
        for rel in (OUT + "../x.py", OUT + "./x.py", OUT + "a/../x.py", OUT + "a/..", "out/../x.py",
                    OUT + "a/b\nc.py"):
            self.assertIsNone(re.search(pattern, rel), rel)
        for rel in (OUT + "x.py", OUT + ".config/x.py", OUT + "a/..b.py", "out/x.py"):
            self.assertIsNotNone(re.search(pattern, rel), rel)


if __name__ == "__main__":
    unittest.main()
