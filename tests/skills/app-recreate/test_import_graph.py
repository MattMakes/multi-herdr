from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import contextmanager
from pathlib import Path
from unittest import mock

from base import INTAKE_SCRIPTS, RecreateTestCase, bind, write_files

CASES = {
    "python": (
        {"pkg/__init__.py": "", "pkg/util.py": "X = 1\n"},
        "pkg/main.py",
        "from .util import X\nimport os\n",
        '"""\nfrom .util import X\n"""\n# import pkg.util\ns = "from .util import X"\nraise E from e\n',
        ["pkg/util.py"],
    ),
    "javascript": (
        {"web/lib/index.js": ""},
        "web/app.js",
        'const lib = require("./lib");\n',
        '// require("./lib")\n/* import "./lib" */\nconst r = /"/; const s = "require(\'./lib\')";\n'
        'const t = `import x from "./lib" ${n}`;\nobj.require("./lib");\n',
        ["web/lib/index.js"],
    ),
    "typescript": (
        {"ts/util.ts": ""},
        "ts/main.ts",
        'import { a } from "./util.js";\n',
        '/** import { a } from "./util"; */\nconst m = \'export * from "./util"\';\n',
        ["ts/util.ts"],
    ),
    "rust": (
        {"src/net/mod.rs": "", "src/net/http.rs": ""},
        "src/main.rs",
        "mod net;\nuse crate::net::http::{Client, self};\n",
        '/* mod net; /* nested */ use crate::net::http; */\n'
        'fn main() { let s = r#"use crate::net::http::Client;"#; let c = \'"\'; let l: &\'static str = "mod net;"; }\n',
        ["src/net/http.rs", "src/net/mod.rs"],
    ),
    "go": (
        {"go.mod": "module example.invalid/shop\n\ngo 1.22\n", "store/store.go": "package store\n",
         "store/store_test.go": "package store\n"},
        "cmd/main.go",
        'package main\n\nimport (\n\t"fmt"\n\ts "example.invalid/shop/store"\n)\n',
        'package main\n\n/*\nimport "example.invalid/shop/store"\n*/\nvar x = `import "example.invalid/shop/store"`\n',
        ["store/store.go"],
    ),
    "c": (
        {"include/shop.h": ""},
        "src/main.c",
        '#include <stdio.h>\n#include "../include/shop.h"\n',
        '/* #include "../include/shop.h" */\n// #include "shop.h"\nconst char *s = "#include \\"../include/shop.h\\"";\n',
        ["include/shop.h"],
    ),
    "cpp": (
        {"lib/shop.hpp": ""},
        "app/main.cpp",
        "#include <shop.hpp>\n",
        'int n = 1\'000;\nauto s = R"x(\n#include <shop.hpp>\n)x";\n',
        ["lib/shop.hpp"],
    ),
    "java": (
        {"src/main/java/com/shop/Cart.java": "package com.shop;\npublic class Cart {}\n"},
        "src/main/java/com/shop/app/App.java",
        "package com.shop.app;\nimport com.shop.Cart;\nimport java.util.List;\n",
        'package com.shop.app;\n/*\nimport com.shop.Cart;\n*/\n'
        'class App { String s = "import com.shop.Cart;"; String t = """\nimport com.shop.Cart;\n"""; }\n',
        ["src/main/java/com/shop/Cart.java"],
    ),
    "kotlin": (
        {"src/shop/Price.kt": "package shop\nclass Price\n"},
        "src/app/Main.kt",
        "package app\nimport shop.Price\n",
        'package app\n/* /* nested */\nimport shop.Price\n*/\nval s = """import shop.Price"""\n',
        ["src/shop/Price.kt"],
    ),
    "swift": (
        {"Sources/Billing/Invoice.swift": "struct Invoice {}\n"},
        "Sources/App/main.swift",
        "import Foundation\nimport Billing\n",
        '/*\nimport Billing\n*/\nlet s = "import Billing"\nlet t = """\nimport Billing\n"""\n',
        ["Sources/Billing/Invoice.swift"],
    ),
    "csharp": (
        {"Shop/Cart.cs": "namespace Shop.Core;\npublic class Cart {}\n"},
        "App/Program.cs",
        "using System;\nusing Shop.Core;\n",
        '/*\nusing Shop.Core;\n*/\nclass P { string s = @"using Shop.Core;"" "; void M() { using (var x = Open()) {} } }\n',
        ["Shop/Cart.cs"],
    ),
    "ruby": (
        {"lib/shop/cart.rb": ""},
        "bin/run.rb",
        "require_relative '../lib/shop/cart'\n",
        '# require_relative "../lib/shop/cart"\n=begin\nrequire_relative "../lib/shop/cart"\n=end\n'
        's = %q(require_relative "../lib/shop/cart")\nt = <<~EOS\n  require_relative "../lib/shop/cart"\nEOS\n',
        ["lib/shop/cart.rb"],
    ),
    "php": (
        {"src/Cart.php": "<?php\nnamespace Shop;\nclass Cart {}\n", "src/helpers.php": "<?php\n"},
        "public/index.php",
        "<?php\nuse Shop\\Cart;\nrequire_once __DIR__ . '/../src/helpers.php';\n",
        "<?php\n/*\nuse Shop\\Cart;\n*/\n$s = 'require_once \"../src/helpers.php\";';\n$t = <<<EOT\nuse Shop\\Cart;\nEOT;\n"
        "?>\nrequire_once 'src/helpers.php';\n",
        ["src/Cart.php", "src/helpers.php"],
    ),
    "lua": (
        {"lua/shop/cart.lua": ""},
        "main.lua",
        'local cart = require("shop.cart")\n',
        '-- require("shop.cart")\n--[[ require "shop.cart" ]]\nlocal s = [[require("shop.cart")]]\n',
        ["lua/shop/cart.lua"],
    ),
    "shell": (
        {"scripts/lib/log.sh": ""},
        "scripts/run.sh",
        'DIR="$(cd "$(dirname "$0")" && pwd)"\n. "$DIR/lib/log.sh"\n',
        '# source lib/log.sh\necho "source lib/log.sh"\ncat <<EOF\n. lib/log.sh\nEOF\necho x#source lib/log.sh\n',
        ["scripts/lib/log.sh"],
    ),
}

DAG = {
    "core/models.py": "import json\n\nclass Model:\n    pass\n",
    "store/db.py": "from core.models import Model\n",
    "api/routes.py": "import store.db\n",
    "api/handlers.ts": 'import { helper } from "./util";\n',
    "api/util.ts": "export const helper = 1;\n",
    "cli/run.py": "from api import routes\n",
    "docs/gen.go": "package docs\n",
}

CYCLE = {
    "a/one.py": "import b.two\n",
    "b/two.py": "import c.three\n",
    "c/three.py": "import a.one\n",
    "d/four.py": "import a.one\n",
    "loop/self_ref.py": "import loop.self_ref\n",
}


def capability(cid: str, evidence: list[str], depends_on: list[str] | None = None) -> dict:
    return {
        "capability_id": cid, "title": cid, "summary": f"The {cid} capability.", "behaviors": [],
        "acceptance_criteria": [], "depends_on": depends_on or [], "evidence_files": evidence, "unknowns": [],
        "asset_slots": [], "decision": "pending",
    }


def without_task_id(doc: dict) -> str:
    return json.dumps({k: v for k, v in doc.items() if k not in ("task_id", "capability_list_sha256")}, sort_keys=True)


class ImportGraphTest(RecreateTestCase):
    def acquired(self, files: dict[str, str], capabilities: list[dict]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        listing["capabilities"] = capabilities
        bind(c, c / "capabilities.json", listing)
        return c

    def graph(self, c: Path) -> tuple[dict, str]:
        r = self.run_recreate("graph", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "import-graph"), [])
        self.assertEqual(json.loads((c / "graph.json").read_text(encoding="utf-8")), doc)
        return doc, r.stderr

    def analyze(self, files: dict[str, str], capabilities: list[dict]) -> dict:
        return self.graph(self.acquired(files, capabilities))[0]

    def deps(self, doc: dict, path: str) -> list[str]:
        return next(n["depends_on"] for n in doc["files"]["nodes"] if n["path"] == path)

    def test_real_local_imports_resolve_in_every_language_family(self):
        for lang, (support, importer, real, _fake, expected) in CASES.items():
            with self.subTest(lang=lang):
                doc = self.analyze({**support, importer: real}, [])
                self.assertEqual(self.deps(doc, importer), expected)

    def test_imports_inside_comments_and_strings_make_no_edges(self):
        for lang, (support, importer, _real, fake, _expected) in CASES.items():
            with self.subTest(lang=lang):
                doc = self.analyze({**support, importer: fake}, [])
                self.assertEqual(self.deps(doc, importer), [])
                self.assertEqual(doc["files"]["cycles"], [])

    def test_acyclic_capabilities_get_exact_waves(self):
        caps = [
            capability("core", ["core/models.py"]),
            capability("store", ["store/"]),
            capability("api", ["api/routes.py", "api/handlers.ts", "api/util.ts"]),
            capability("cli", ["cli/run.py"], ["docs", "missing"]),
            capability("docs", ["docs/gen.go"]),
        ]
        doc = self.analyze(DAG, caps)
        units = {u["capability_id"]: (u["depends_on"], u["wave"]) for u in doc["units"]["nodes"]}
        self.assertEqual(units, {
            "core": ([], 1), "docs": ([], 1), "store": (["core"], 2), "api": (["store"], 3),
            "cli": (["api", "docs"], 4),
        })
        self.assertEqual(doc["units"]["waves"], [["core", "docs"], ["store"], ["api"], ["cli"]])
        self.assertEqual(doc["units"]["cycles"], [])
        self.assertEqual(doc["units"]["breaks"], [])
        edges = {(e["from"], e["to"]): e for e in doc["units"]["edges"]}
        self.assertEqual(edges[("cli", "docs")]["kinds"], ["declared"])
        self.assertEqual(edges[("store", "core")]["kinds"], ["import"])
        self.assertEqual(edges[("store", "core")]["via"], [{"from": "store/db.py", "to": "core/models.py"}])
        self.assertEqual(self.deps(doc, "api/handlers.ts"), ["api/util.ts"])
        self.assertEqual(doc["summary"], {"files": 7, "edges": 4, "unresolved": 1, "unread": 0,
                                          "file_cycles": 0, "unit_cycles": 0, "waves": 4})

    def test_files_outside_every_capability_carry_the_dependency(self):
        files = {
            "core/models.py": "class Model:\n    pass\n",
            "shared/util.py": "from shared import helpers\n",
            "shared/helpers.py": "import core.models\nimport shared.util\n",
            "api/routes.py": "import shared.util\n",
        }
        doc = self.analyze(files, [capability("core", ["core/"]), capability("api", ["api/"])])
        units = {u["capability_id"]: (u["depends_on"], u["wave"]) for u in doc["units"]["nodes"]}
        self.assertEqual(units, {"core": ([], 1), "api": (["core"], 2)})
        self.assertEqual(doc["units"]["edges"], [{"from": "api", "to": "core", "kinds": ["import"],
                                                  "via": [{"from": "api/routes.py", "to": "core/models.py"}]}])

    def test_cycles_are_reported_and_broken_deterministically(self):
        caps = [capability(c, [p]) for c, p in
                [("a", "a/one.py"), ("b", "b/two.py"), ("c", "c/three.py"), ("d", "d/four.py"),
                 ("loop", "loop/self_ref.py")]]
        doc = self.analyze(CYCLE, caps)
        self.assertEqual(doc["files"]["cycles"], [["a/one.py", "b/two.py", "c/three.py"], ["loop/self_ref.py"]])
        self.assertEqual(doc["files"]["breaks"], [{"from": "c/three.py", "to": "a/one.py"},
                                                  {"from": "loop/self_ref.py", "to": "loop/self_ref.py"}])
        self.assertEqual(doc["units"]["cycles"], [["a", "b", "c"]])
        self.assertEqual(doc["units"]["breaks"], [{"from": "c", "to": "a"}])
        units = {u["capability_id"]: (u["depends_on"], u["wave"]) for u in doc["units"]["nodes"]}
        self.assertEqual(units, {"a": (["b"], 3), "b": (["c"], 2), "c": ([], 1), "d": (["a"], 4),
                                 "loop": ([], 1)})
        self.assertEqual(doc["units"]["waves"], [["c", "loop"], ["b"], ["a"], ["d"]])
        again = self.analyze(dict(reversed(list(CYCLE.items()))), list(reversed(caps)))
        self.assertEqual(without_task_id(again), without_task_id(doc))

    def test_graph_updates_the_capability_list_and_prints_a_summary(self):
        c = self.acquired(DAG, [capability("core", ["core/models.py"]), capability("store", ["store/"]),
                                capability("cli", ["cli/run.py", "api/"])])
        doc, stderr = self.graph(c)
        self.assertEqual(stderr.strip(), "recreate graph: 7 files, 4 edges, 0 file cycles, 0 unit cycles, 3 waves")
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(listing, "capability-list"), [])
        self.assertEqual({k["capability_id"]: (k["depends_on"], k["wave"]) for k in listing["capabilities"]},
                         {"core": ([], 1), "store": (["core"], 2), "cli": (["store"], 3)})
        self.assertEqual(doc["task_id"], c.name)
        again, _ = self.graph(c)
        self.assertEqual(again, doc)

    def test_graph_refuses_a_task_without_a_capability_list(self):
        app = write_files(self.tmp / "bare", {"main.py": "import os\n"})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("graph", "--task", str(c))
        self.assertEqual(r.returncode, 2)
        self.assertIn("run recreate capabilities first", r.stderr)
        self.assertFalse((c / "graph.json").exists())

    def test_gate1_packet_shows_the_cycles_of_the_graph(self):
        caps = [capability(c, [p]) for c, p in
                [("a", "a/one.py"), ("b", "b/two.py"), ("c", "c/three.py"), ("d", "d/four.py"),
                 ("loop", "loop/self_ref.py")]]
        c = self.acquired(CYCLE, caps)
        doc, _ = self.graph(c)
        self.assertEqual(doc["cycles"], [
            {"level": "files", "members": ["a/one.py", "b/two.py", "c/three.py"],
             "breaks": [{"from": "c/three.py", "to": "a/one.py"}]},
            {"level": "files", "members": ["loop/self_ref.py"],
             "breaks": [{"from": "loop/self_ref.py", "to": "loop/self_ref.py"}]},
            {"level": "units", "members": ["a", "b", "c"], "breaks": [{"from": "c", "to": "a"}]},
        ])
        r = self.run_recreate("triage", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        packet = json.loads((c / "gate1-packet.json").read_text(encoding="utf-8"))
        self.assertTrue(packet["cycles"]["graph"])
        self.assertEqual(packet["cycles"]["items"], doc["cycles"])

    def test_a_second_graph_run_keeps_a_declared_cycle_and_its_break(self):
        c = self.acquired({"a/one.py": "X = 1\n", "b/two.py": "Y = 2\n"},
                          [capability("a", ["a/"], ["b"]), capability("b", ["b/"], ["a"])])
        first, _ = self.graph(c)
        second, _ = self.graph(c)
        self.assertEqual(first["units"]["cycles"], [["a", "b"]])
        self.assertEqual(second["units"]["cycles"], [["a", "b"]])
        self.assertEqual(second["units"]["breaks"], first["units"]["breaks"])
        self.assertEqual(second["units"]["edges"], first["units"]["edges"])

    def test_graph_records_the_digest_of_the_capability_list_it_wrote(self):
        c = self.acquired(DAG, [capability("core", ["core/"]), capability("store", ["store/"])])
        doc, _ = self.graph(c)
        body = (c / "capabilities.json").read_bytes()
        self.assertEqual(doc["capability_list_sha256"], hashlib.sha256(body).hexdigest())

    def test_graph_reads_the_gate1_state_under_the_transition_lock(self):
        from intakelib.recreate import cmd_graph, curate, state

        c = self.acquired(DAG, [capability("core", ["core/"])])
        held = state.transition

        @contextmanager
        def approved_while_waiting(t):
            with held(t):
                manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
                bind(c, c / "task.json", {**manifest, "gate1": "approved"})
                yield

        with mock.patch.object(state, "transition", approved_while_waiting):
            with self.assertRaises(curate.CurateRefused):
                cmd_graph.run(argparse.Namespace(task=str(c), json=False))
        self.assertFalse((c / "graph.json").exists())

    def test_a_linked_quarantine_folder_is_not_read(self):
        c = self.acquired(DAG, [capability("core", ["core/"])])
        moved = self.tmp / "moved-quarantine"
        (c / "quarantine").rename(moved)
        os.symlink(moved, c / "quarantine")
        doc, _ = self.graph(c)
        self.assertEqual(doc["summary"]["edges"], 0)
        self.assertEqual(doc["files"]["unread"], sorted(n["path"] for n in doc["files"]["nodes"]))

    def test_graph_runs_again_after_an_interrupted_capability_list_record(self):
        from intakelib.recreate import state

        c = self.acquired(DAG, [capability("core", ["core/"]), capability("store", ["store/"])])
        first, _ = self.graph(c)
        t = state.load(str(c))
        entry = state.authority_root(t) / "digests" / "C" / "capabilities.json.json"
        doc = json.loads(entry.read_text(encoding="utf-8"))
        entry.write_text(json.dumps({**doc, "sha256": "f" * 64, "previous": doc["sha256"]}), encoding="utf-8")
        again, _ = self.graph(c)
        self.assertEqual(again["units"], first["units"])
        r = self.run_recreate("triage", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_graph_refuses_a_quarantine_file_that_changed_after_acquire(self):
        c = self.acquired(DAG, [capability("core", ["core/"])])
        target = c / "quarantine" / "src" / "core" / "models.py"
        target.chmod(0o600)
        target.write_text("import store.db\n", encoding="utf-8")
        r = self.run_recreate("graph", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("core/models.py in the quarantine differs from its inventory record", r.stderr)
        self.assertFalse((c / "graph.json").exists())

    def test_graph_refuses_a_task_with_a_gate1_decision(self):
        c = self.acquired(DAG, [capability("core", ["core/"])])
        self.graph(c)
        before = (c / "graph.json").read_bytes(), (c / "capabilities.json").read_bytes()
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        bind(c, c / "task.json", {**manifest, "gate1": "approved"})
        r = self.run_recreate("graph", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("GATE 1", r.stderr)
        self.assertEqual(((c / "graph.json").read_bytes(), (c / "capabilities.json").read_bytes()), before)

    def test_a_capability_list_that_fails_its_schema_publishes_no_graph(self):
        from intakelib.recreate import cmd_graph, state

        c = self.acquired(DAG, [capability("core", ["core/"])])
        self.graph(c)
        before = (c / "graph.json").read_bytes()
        t = state.load(str(c))
        caps = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        doc = json.loads(before)
        doc["summary"]["files"] = 99
        caps["capabilities"][0]["capability_id"] = "Not An Id"
        self.assertIsNotNone(cmd_graph._write(t, doc, caps))
        self.assertEqual((c / "graph.json").read_bytes(), before)

    def test_a_graph_run_that_stops_before_its_record_does_not_block_the_next_run(self):
        from intakelib.recreate import authority, cmd_graph

        c = self.acquired({"a/one.py": "X = 1\n", "b/two.py": "Y = 2\n"},
                          [capability("a", ["a/"], ["b"]), capability("b", ["b/"], ["a"])])
        first, _ = self.graph(c)
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        listing["capabilities"][0]["title"] = "renamed"
        bind(c, c / "capabilities.json", listing)
        held = authority._write_entry

        def stop_at_graph(entry, rel, digest, previous):
            if rel == "C/graph.json" and previous is None:
                raise OSError("disk full")
            held(entry, rel, digest, previous)

        with mock.patch.object(authority, "_write_entry", stop_at_graph):
            with self.assertRaises(OSError):
                cmd_graph.run(argparse.Namespace(task=str(c), json=False))
        again, _ = self.graph(c)
        self.assertEqual(again["units"]["edges"], first["units"]["edges"])
        self.assertEqual(again["units"]["breaks"], first["units"]["breaks"])

    def test_graph_schema_wants_an_integer_version(self):
        doc = self.analyze({"main.py": "import os\n"}, [])
        self.assertEqual(self.schema_errors(doc, "import-graph"), [])
        self.assertNotEqual(self.schema_errors(dict(doc, schema_version=True), "import-graph"), [])
        self.assertNotEqual(self.schema_errors(dict(doc, capability_list_sha256="0" * 64 + "\n"), "import-graph"), [])
        node = {"capability_id": "core\n", "depends_on": [], "wave": 1, "files": []}
        bad = dict(doc, units=dict(doc["units"], nodes=[node]))
        self.assertNotEqual(self.schema_errors(bad, "import-graph"), [])


def tree(root: Path, files: dict[str, str]) -> list[dict]:
    write_files(root, files)
    return [{"path": p, "language": LANGUAGE.get(Path(p).suffix, "text"), "role": "source",
             "sha256": hashlib.sha256(t.encode()).hexdigest(), "bytes": len(t.encode())} for p, t in files.items()]


LANGUAGE = {".py": "python", ".js": "javascript", ".rs": "rust", ".go": "go"}


class ImportCycleTest(unittest.TestCase):
    def test_each_recreate_module_imports_alone(self):
        names = sorted(p.stem for p in (INTAKE_SCRIPTS / "intakelib" / "recreate").glob("*.py"))
        self.assertIn("gate1", names)
        for name in names:
            with self.subTest(module=name):
                r = subprocess.run([sys.executable, "-B", "-c", f"import intakelib.recreate.{name}"],
                                   cwd=INTAKE_SCRIPTS, capture_output=True, text=True, timeout=60)
                self.assertEqual(r.returncode, 0, r.stderr)


class TokenizerTest(unittest.TestCase):
    def refs(self, language: str, text: str) -> list:
        from intakelib.recreate import tokenizer

        return list(tokenizer.scan(language, text).imports)

    def test_regex_after_a_control_condition_is_not_an_import(self):
        self.assertEqual(self.refs("javascript", 'if (ready) /require(".")/.test(text);\n'), [])
        self.assertEqual(self.refs("javascript", 'const n = (a) / 2; require("./x");\n'), [("js", "./x")])

    def test_javascript_imports_accept_line_breaks_and_need_a_literal(self):
        self.assertEqual(self.refs("javascript", 'import { x } from\n  "./helper.js";\n'), [("js", "./helper.js")])
        self.assertEqual(self.refs("javascript", 'const t = require("./theme" + name);\n'), [])
        self.assertEqual(self.refs("javascript", 'const t = require(\n  "./theme"\n);\n'), [("js", "./theme")])
        self.assertEqual(self.refs("javascript", 'import "./side.js";\nconst m = import("./lazy.js");\n'),
                         [("js", "./lazy.js"), ("js", "./side.js")])

    def test_python_raw_string_keeps_an_escaped_delimiter(self):
        text = 'r"""a \\""" b\nimport sibling\n"""\nimport real\n'
        self.assertEqual(self.refs("python", text), [("py", "real:")])

    def test_shell_heredoc_ends_only_at_its_exact_line(self):
        text = "cat <<EOF\nEOF; still inside body\n. helper.sh\nEOF\n. real.sh\n"
        self.assertEqual(self.refs("shell", text), [("sh", "real.sh")])
        tabbed = "cat <<-EOF\n\t. inside.sh\n\tEOF\n. real.sh\n"
        self.assertEqual(self.refs("shell", tabbed), [("sh", "real.sh")])

    def test_ruby_heredoc_ends_only_at_its_exact_line(self):
        text = 't = <<~EOS\n  EOS.more\n  require_relative "inside"\n  EOS\nrequire_relative "real"\n'
        self.assertEqual(self.refs("ruby", text), [("rb-rel", "real")])

    def test_php_close_tag_ends_a_line_comment(self):
        text = "<?php\n$x = 1; // end ?>\nrequire 'helper.php';\n<?php require 'real.php';\n"
        self.assertEqual(self.refs("php", text), [("php-file", "real.php")])
        hashed = "<?php\n# end ?>require 'helper.php';\n"
        self.assertEqual(self.refs("php", hashed), [])

    def test_ruby_percent_string_balances_nested_pairs(self):
        text = 's = %q((nested)\nrequire_relative "helper"\n)\nrequire_relative "real"\n'
        self.assertEqual(self.refs("ruby", text), [("rb-rel", "real")])
        escaped = 's = %q(a \\) b\nrequire_relative "helper"\n)\n'
        self.assertEqual(self.refs("ruby", escaped), [])

    def test_c_include_after_a_comment(self):
        self.assertEqual(self.refs("c", "#include /* a header */ <shop.h>\n"), [("c", "shop.h")])
        self.assertEqual(self.refs("c", '#include /* a header */ "shop.h"\n'), [("c", "shop.h")])

    def test_deep_rust_use_tree_is_a_scan_limit(self):
        from intakelib.recreate import tokenizer

        text = "use a::" + "{b::" * 650 + "c" + "}" * 650 + ";\n"
        with self.assertRaises(tokenizer.ScanLimit):
            tokenizer.scan("rust", text)

    def test_many_import_rows_scan_in_linear_time(self):
        text = "from p import x\n" * 40000
        start = time.monotonic()
        refs = self.refs("python", text)
        self.assertLess(time.monotonic() - start, 5.0)
        self.assertEqual(refs, [("py", "p:x")])

    def test_regex_context_reads_significant_tokens(self):
        self.assertEqual(self.refs("javascript", 'if\n(ready) /require(".")/.test(text);\n'), [])
        self.assertEqual(self.refs("javascript", 'obj.if(a) / 2; require("./b"); x / 3;\n'), [("js", "./b")])
        self.assertEqual(self.refs("javascript", 'n = a\n/ 2; require("./c"); x / 3;\n'), [("js", "./c")])
        self.assertEqual(self.refs("javascript", 'n = o.return / 2; require("./d"); x / 3;\n'), [("js", "./d")])

    def test_javascript_module_operands_must_be_fixed_text(self):
        self.assertEqual(self.refs("javascript", "const t = require(`./theme-${mode}`);\n"), [])
        self.assertEqual(self.refs("javascript", "const t = require(`./theme`);\n"), [("js", "./theme")])
        self.assertEqual(self.refs("javascript", 'const t = require\n("./theme");\n'), [("js", "./theme")])

    def test_javascript_from_needs_an_import_or_export_clause(self):
        self.assertEqual(self.refs("javascript", 'let from\n"use strict";\n'), [])
        self.assertEqual(self.refs("javascript", 'x = y; from "./a";\n'), [])
        for text in ('import a from "./a";\n', 'import * as a from "./a";\n', 'import a, { b as c } from "./a";\n',
                     'import from from "./a";\n', 'export * from "./a";\n', 'export { a, b } from\n"./a";\n',
                     'export * as ns from "./a";\n', 'import type { A } from "./a";\n'):
            with self.subTest(text=text):
                self.assertEqual(self.refs("typescript", text), [("js", "./a")])
        self.assertEqual(self.refs("javascript", 'export const from = 1;\nexport { from };\n"./a";\n'), [])

    def test_python_relative_import_of_the_own_package(self):
        self.assertEqual(self.refs("python", "from . import d\nfrom .. import e as f\n"), [("py", "..:e"), ("py", ".:d")])

    def test_continued_python_string_hides_its_body(self):
        text = "s = r'a \\\nimport sibling'\nimport real\n"
        self.assertEqual(self.refs("python", text), [("py", "real:")])
        plain = "s = 'a \\\nimport sibling'; import real\n"
        self.assertEqual(self.refs("python", plain), [("py", "real:")])

    def test_shell_here_string_is_not_a_heredoc(self):
        self.assertEqual(self.refs("shell", "cat <<<EOF\n. real.sh\n"), [("sh", "real.sh")])
        self.assertEqual(self.refs("shell", 'grep x <<< "$v"\n. real.sh\n'), [("sh", "real.sh")])

    def test_ruby_heredoc_accepts_a_lowercase_delimiter(self):
        text = 't = <<~text\n  require_relative "inside"\ntext\nrequire_relative "real"\n'
        self.assertEqual(self.refs("ruby", text), [("rb-rel", "real")])
        dashed = 't = <<-sql\n  require_relative "inside"\n  sql\nrequire_relative "real"\n'
        self.assertEqual(self.refs("ruby", dashed), [("rb-rel", "real")])

    def test_unclosed_javascript_regex_starts_hit_the_work_limit(self):
        from intakelib.recreate import tokenizer

        start = time.monotonic()
        with self.assertRaises(tokenizer.ScanLimit):
            tokenizer.scan("javascript", "(/[" * 200000)
        self.assertLess(time.monotonic() - start, 5.0)

    def test_nested_comment_openers_scan_in_linear_time(self):
        from intakelib.recreate import tokenizer

        start = time.monotonic()
        tokenizer.scan("rust", "/*" * 200000 + "*/")
        self.assertLess(time.monotonic() - start, 5.0)

    def test_rust_use_trees_charge_the_parse_budget(self):
        from intakelib.recreate import tokenizer

        text = "use a::{" + "x::y::z, " * 40 + "e};\n"
        self.assertEqual(len(tokenizer.scan("rust", text).imports), 2)
        with mock.patch.object(tokenizer, "WORK_PER_TOKEN", 0), mock.patch.object(tokenizer, "WORK_FLOOR", 100):
            with self.assertRaises(tokenizer.ScanLimit):
                tokenizer.scan("rust", text)

    def test_division_after_an_object_literal_is_not_a_regex(self):
        for text in ('const a = { x: 8 } / 2; require("./real"); n / 3;\n',
                     'const a = { x: 8 }\n/ 2; require("./real"); n / 3;\n'):
            with self.subTest(text=text):
                self.assertEqual(self.refs("javascript", text), [("js", "./real")])
        self.assertEqual(self.refs("javascript", 'if (ok) { go(); }\n/require("./fake")/.test(s);\n'), [])
        self.assertEqual(self.refs("javascript", 'function f() {}\n/require("./fake")/.test(s);\n'), [])

    def test_javascript_import_readers_stop_at_the_statement(self):
        self.assertEqual(self.refs("javascript", 'export {}\nlet from\n"./fake"\n'), [])
        self.assertEqual(self.refs("javascript", 'export let from\n"./fake"\n'), [])
        self.assertEqual(self.refs("javascript", 'obj.\nrequire("./fake");\n'), [])
        self.assertEqual(self.refs("javascript", 'const o = { a:\n  require("./real") };\n'), [("js", "./real")])
        self.assertEqual(self.refs("javascript", 'const d = import("./data.json", { with: { type: "json" } });\n'),
                         [("js", "./data.json")])

    def test_ruby_plain_heredoc_accepts_a_lowercase_delimiter(self):
        for word in ("text", "Text"):
            with self.subTest(word=word):
                text = f'x = <<{word}\nrequire_relative "body"\n{word}\nrequire_relative "real"\n'
                self.assertEqual(self.refs("ruby", text), [("rb-rel", "real")])
        shifted = 'n = 1<<bits\nrequire_relative "real"\nbits\nrequire_relative "after"\n'
        self.assertEqual(self.refs("ruby", shifted), [("rb-rel", "after"), ("rb-rel", "real")])

    def test_a_dense_valid_line_stays_inside_the_lexing_budget(self):
        text = "import local\nrows = [" + ", ".join(["record"] * 200) + "]\n"
        self.assertEqual(self.refs("python", text), [("py", "local:")])

    def test_unclosed_clauses_hit_the_work_limit(self):
        from intakelib.recreate import tokenizer

        with self.assertRaises(tokenizer.ScanLimit):
            tokenizer.scan("python", "from p import (\n" * 40000)


class ResolveTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="graph-test-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name).resolve() / "src"

    def analyze(self, files: list[dict], caps: list[dict] | None = None) -> dict:
        from intakelib.recreate import graph

        return graph.analyze(self.root, files, caps or [])

    def deps(self, doc: dict, path: str) -> list[str]:
        return next(n["depends_on"] for n in doc["files"]["nodes"] if n["path"] == path)

    def test_from_import_keeps_the_package_module_for_a_name_it_defines(self):
        files = tree(self.root, {"pkg/__init__.py": "X = 1\n", "pkg/util.py": "", "main.py": "from pkg import util, X\n"})
        self.assertEqual(self.deps(self.analyze(files), "main.py"), ["pkg/__init__.py", "pkg/util.py"])
        only = tree(self.root, {"app.py": "from pkg import util\n"})
        self.assertEqual(self.deps(self.analyze(files + only), "app.py"), ["pkg/__init__.py", "pkg/util.py"])

    def test_python_imports_depend_on_each_package_initializer_on_the_path(self):
        files = tree(self.root, {"a/__init__.py": "", "a/b/__init__.py": "", "a/b/c.py": "", "a/b/d.py": "",
                                 "main.py": "import a.b.c\n", "a/b/e.py": "from . import d\nfrom a.b import c\n"})
        doc = self.analyze(files)
        self.assertEqual(self.deps(doc, "main.py"), ["a/__init__.py", "a/b/__init__.py", "a/b/c.py"])
        self.assertEqual(self.deps(doc, "a/b/e.py"), ["a/b/c.py", "a/b/d.py"])

    def test_a_separately_owned_initializer_comes_in_an_earlier_wave(self):
        files = tree(self.root, {"pkg/__init__.py": "REGISTRY = {}\n", "pkg/util.py": "", "app/main.py":
                                 "from pkg import util\n"})
        caps = [capability("init", ["pkg/__init__.py"]), capability("util", ["pkg/util.py"]),
                capability("app", ["app/"])]
        units = {u["capability_id"]: (u["depends_on"], u["wave"]) for u in self.analyze(files, caps)["units"]["nodes"]}
        self.assertEqual(units["app"], (["init", "util"], 2))

    def test_python_initializers_come_from_the_root_of_the_module(self):
        files = tree(self.root, {"pkg/__init__.py": "", "src/pkg/mod.py": "", "main.py": "import pkg.mod\n"})
        self.assertEqual(self.deps(self.analyze(files), "main.py"), ["src/pkg/mod.py"])

    def test_a_missing_python_leaf_is_unresolved_beside_its_package(self):
        files = tree(self.root, {"pkg/__init__.py": "", "main.py": "import pkg.missing\n"})
        node = next(n for n in self.analyze(files)["files"]["nodes"] if n["path"] == "main.py")
        self.assertEqual((node["depends_on"], node["unresolved"]), ([], 1))

    def test_a_symbol_of_the_own_package_keeps_its_initializer(self):
        files = tree(self.root, {"pkg/__init__.py": "REGISTRY = {}\n", "pkg/main.py": "from pkg import REGISTRY\n"})
        caps = [capability("init", ["pkg/__init__.py"]), capability("app", ["pkg/main.py"])]
        doc = self.analyze(files, caps)
        self.assertEqual(self.deps(doc, "pkg/main.py"), ["pkg/__init__.py"])
        units = {u["capability_id"]: (u["depends_on"], u["wave"]) for u in doc["units"]["nodes"]}
        self.assertEqual(units, {"init": ([], 1), "app": (["init"], 2)})

    def test_a_dense_valid_line_is_read_by_the_graph(self):
        files = tree(self.root, {"local.py": "", "main.py": "import local\nrows = [" + ", ".join(["record"] * 200) + "]\n"})
        doc = self.analyze(files)
        self.assertEqual(self.deps(doc, "main.py"), ["local.py"])
        self.assertEqual(doc["files"]["unread"], [])

    def test_a_source_file_that_differs_from_its_inventory_record_refuses_the_graph(self):
        from intakelib.recreate import graph

        files = tree(self.root, {"pkg/util.py": "", "a.py": "import pkg.util\n"})
        (self.root / "a.py").write_text("import other\n", encoding="utf-8")
        with self.assertRaises(graph.SourceChanged) as caught:
            self.analyze(files)
        self.assertIn("a.py", str(caught.exception))

    def test_many_disjoint_cycles_serialize_in_linear_time(self):
        from intakelib.recreate import graph

        n = 10000
        edges = {f"{k}{side}": {f"{k}{other}"} for k in range(n) for side, other in (("a", "b"), ("b", "a"))}
        layer = graph.layers(sorted(edges), edges)
        start = time.monotonic()
        rows = graph._cycle_rows("files", layer)
        self.assertLess(time.monotonic() - start, 1.0)
        self.assertEqual(len(rows), n)
        self.assertEqual(rows[0], {"level": "files", "members": ["0a", "0b"], "breaks": [{"from": "0b", "to": "0a"}]})

    def test_require_of_the_parent_folder_resolves_the_root_index(self):
        files = tree(self.root, {"index.js": "", "src/a.js": 'require("..");\n'})
        self.assertEqual(self.deps(self.analyze(files), "src/a.js"), ["index.js"])
        outside = tree(self.root, {"b.js": 'require("..");\n'})
        self.assertEqual(self.deps(self.analyze(files + outside), "b.js"), [])

    def test_an_unread_go_mod_gives_no_module_mapping(self):
        files = tree(self.root, {"go.mod": "module example.invalid/shop\n", "store/store.go": "package store\n",
                                 "cmd/main.go": 'package main\nimport "example.invalid/shop/store"\n'})
        self.assertEqual(self.deps(self.analyze(files), "cmd/main.go"), ["store/store.go"])
        unread = [dict(f, sha256=None) if f["path"] == "go.mod" else f for f in files]
        self.assertEqual(self.deps(self.analyze(unread), "cmd/main.go"), [])

    def test_inventory_paths_outside_the_quarantine_are_not_read(self):
        outside = self.root.parent / "outside"
        write_files(outside, {"secret.py": "import pkg.util\n", "inner/b.py": "import pkg.util\n"})
        files = tree(self.root, {"pkg/util.py": "", "a.py": "import pkg.util\n"})
        os.symlink(outside / "inner", self.root / "link")
        absolute = str(outside / "secret.py")
        rows = [*files, *({"path": p, "language": "python", "role": "source", "sha256": "0" * 64, "bytes": 16}
                          for p in ("../outside/secret.py", "link/b.py", absolute, "pkg/../a.py"))]
        doc = self.analyze(rows)
        self.assertEqual(self.deps(doc, "a.py"), ["pkg/util.py"])
        self.assertEqual(self.deps(doc, absolute), [])
        self.assertEqual(doc["files"]["unread"], sorted(["../outside/secret.py", absolute, "link/b.py", "pkg/../a.py"]))

    def test_a_linked_ancestor_below_the_anchor_is_not_read(self):
        from intakelib.recreate import graph

        real = self.root.parent / "real"
        files = tree(real / "src", {"pkg/util.py": "", "a.py": "import pkg.util\n"})
        os.symlink(real, self.root.parent / "quarantine")
        linked = graph.analyze(self.root.parent / "quarantine" / "src", files, [], anchor=self.root.parent)
        self.assertEqual(linked["files"]["unread"], ["a.py", "pkg/util.py"])
        direct = graph.analyze(real / "src", files, [], anchor=self.root.parent)
        self.assertEqual(self.deps(direct, "a.py"), ["pkg/util.py"])

    def test_a_file_over_the_parse_limit_is_unread_and_the_rest_still_resolve(self):
        files = tree(self.root, {"src/lib.rs": "mod net;\n", "src/net.rs": "",
                                 "src/deep.rs": "use a::" + "{b::" * 650 + "c" + "}" * 650 + ";\n"})
        doc = self.analyze(files)
        self.assertEqual(self.deps(doc, "src/lib.rs"), ["src/net.rs"])
        self.assertEqual(doc["files"]["unread"], ["src/deep.rs"])


if __name__ == "__main__":
    unittest.main()
