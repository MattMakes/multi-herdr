from __future__ import annotations

import json
import unittest
from pathlib import Path

from base import RecreateTestCase, write_files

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
    return json.dumps({k: v for k, v in doc.items() if k != "task_id"}, sort_keys=True)


class ImportGraphTest(RecreateTestCase):
    def acquired(self, files: dict[str, str], capabilities: list[dict]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        listing["capabilities"] = capabilities
        (c / "capabilities.json").write_text(json.dumps(listing), encoding="utf-8")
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


if __name__ == "__main__":
    unittest.main()
