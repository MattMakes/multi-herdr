from __future__ import annotations

import json
import sys
import time
from pathlib import Path

from base import INTAKE_SCRIPTS, RecreateTestCase, bind, write_files

FRAMEWORKS = {
    "src/pages/users/[id].tsx": "export default function P() { return null }\n",
    "src/pages/_app.tsx": "export default function A() { return null }\n",
    "src/pages/api/items.ts": "export default function h() {}\n",
    "web/app/(shop)/cart/page.tsx": "export default function C() { return null }\n",
    "web/app/api/orders/route.ts": "export function GET() {}\n",
    "kit/src/routes/blog/[slug]/+page.svelte": "<h1>post</h1>\n",
    "client/router.js": (
        "const routes = [\n"
        "  { path: '/about', component: About },\n"
        "  { path: 'help' },\n"
        "  { path: '/old', redirect: '/about' },\n"
        "];\n"
        "createRouter({ routes });\n"
    ),
    "client/App.jsx": (
        '<Route path="/settings" element={x} />\n'
        '<Redirect from="/legacy" to="/settings" />\n'
        '<Link to="/settings?tab=1">s</Link>\n'
        "navigate('/home');\n"
        "fetch(`/api/items/${id}`);\n"
    ),
    "server/index.js": (
        "app.get('/health', h);\n"
        "app.post('/login', h);\n"
        "app.use('/assets', express.static('pub'));\n"
        "cache.get('/nope');\n"
    ),
    "py/urls.py": "urlpatterns = [\n    path('reports/', views.listing),\n]\n",
    "py/api.py": '@app.route("/export")\ndef export():\n    return 1\n',
    "jvm/Orders.java": 'class Orders {\n  @PostMapping("/orders")\n  void make() {}\n}\n',
    "gosrv/main.go": 'package main\n\nfunc main() {\n\thttp.HandleFunc("/status", f)\n}\n',
}

EXPECTED = {
    ("/users/:id", None, "page", "derived", "file-route", "src/pages/users/[id].tsx", None),
    ("/api/items", None, "api", "derived", "file-route", "src/pages/api/items.ts", None),
    ("/cart", None, "page", "derived", "file-route", "web/app/(shop)/cart/page.tsx", None),
    ("/api/orders", None, "api", "derived", "file-route", "web/app/api/orders/route.ts", None),
    ("/blog/:slug", None, "page", "derived", "file-route", "kit/src/routes/blog/[slug]/+page.svelte", None),
    ("/about", None, "page", "declared", "route-table", "client/router.js", 2),
    ("/help", None, "page", "derived", "route-table", "client/router.js", 3),
    ("/old", None, "redirect", "declared", "route-table", "client/router.js", 4),
    ("/settings", None, "page", "declared", "route-element", "client/App.jsx", 1),
    ("/legacy", None, "redirect", "declared", "route-element", "client/App.jsx", 2),
    ("/settings", None, "page", "guessed", "navigation", "client/App.jsx", 2),
    ("/settings", None, "page", "guessed", "navigation", "client/App.jsx", 3),
    ("/home", None, "page", "guessed", "navigation", "client/App.jsx", 4),
    ("/api/items/:param", None, "api", "guessed", "request", "client/App.jsx", 5),
    ("/health", "GET", "unknown", "declared", "server", "server/index.js", 1),
    ("/login", "POST", "api", "declared", "server", "server/index.js", 2),
    ("/assets", None, "static", "declared", "server", "server/index.js", 3),
    ("/reports", None, "unknown", "derived", "django", "py/urls.py", 2),
    ("/export", None, "unknown", "declared", "server", "py/api.py", 1),
    ("/orders", "POST", "api", "declared", "server", "jvm/Orders.java", 2),
    ("/status", None, "unknown", "declared", "server", "gosrv/main.go", 4),
}

SPLIT_APP = {
    "web/users.js": "app.get('/users', h);\napp.get('/users/:id', h);\n",
    "web/orders.js": "app.get('/orders', h);\n",
    "web/orders_admin.js": "app.post('/orders/:id', h);\n",
    "web/util.js": "export const n = 1;\n",
}

MERGE_APP = {
    "alpha/users.js": "app.get('/users', h);\n",
    "alpha/shop.js": "app.get('/shop', h);\n",
    "alpha/shop_more.js": "app.get('/shop/more', h);\n",
    "beta/users.js": "app.put('/users/:id', h);\n",
    "beta/cart.js": "app.get('/cart', h);\n",
    "beta/cart_more.js": "app.get('/cart/more', h);\n",
}

BUNDLE = 'fetch("/api/items");\nnavigate("/checkout");\n'


def row_key(row: dict) -> tuple:
    src = row["source"]
    return (row["pattern"], row["method"], row["classification"], row["confidence"], row["rule"], src["path"],
            src["line"])


class RoutesTest(RecreateTestCase):
    def task(self, files: dict[str, str]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        return c

    def routes(self, c: Path, *extra: str) -> dict:
        r = self.run_recreate("routes", "--task", str(c), "--json", *extra)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "routes"), [])
        self.assertEqual(json.loads((c / "routes.json").read_text(encoding="utf-8")), doc)
        return doc

    def refused(self, c: Path, text: str, *extra: str) -> None:
        r = self.run_recreate("routes", "--task", str(c), *extra)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(text, r.stderr)

    def edits(self, c: Path) -> list[dict]:
        doc = json.loads((c / "route-edits.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(doc, "capability-edits"), [])
        return doc["edits"]

    def curated(self, c: Path) -> dict[str, dict]:
        r = self.run_recreate("curate", "--task", str(c), "--edits", str(c / "route-edits.json"))
        self.assertEqual(r.returncode, 0, r.stderr)
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        return {cap["capability_id"]: cap for cap in listing["capabilities"]}

    def owner(self, c: Path, path: str) -> str:
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        return next(cap["capability_id"] for cap in listing["capabilities"]
                    if path in {p["path"] for p in cap["placements"]})

    def bundled(self, c: Path, text: str) -> str:
        folder = write_files(self.tmp / f"bundle-{len(list(self.tmp.glob('bundle-*')))}", {"main.js": text})
        r = self.run_recreate("web", "bundle", "--task", str(c), "--bundle", str(folder))
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)["capture_id"]

    def test_framework_routes_get_a_source_line_class_and_confidence(self):
        doc = self.routes(self.task(FRAMEWORKS))
        self.assertEqual({row_key(r) for r in doc["routes"]}, EXPECTED)
        self.assertEqual(len(doc["routes"]), len(EXPECTED))
        self.assertTrue(all(r["source"]["origin"] == "tree" for r in doc["routes"]))
        self.assertEqual(doc["summary"]["routes"], len(EXPECTED))
        self.assertFalse(doc["summary"]["truncated"])
        self.assertEqual(doc["unread"], [])

    def test_groups_join_api_and_version_segments_and_skip_params(self):
        doc = self.routes(self.task({"srv/main.js": (
            "app.get('/api/v1/users/:id', h);\napp.get('/:lang/about', h);\napp.get('/', h);\n"
            "app.get('/api/v1/users', h);\n")}))
        groups = {g["group"]: g["routes"] for g in doc["groups"]}
        self.assertEqual(groups, {"api-v1-users": 2, "about": 1, "root": 1})

    def test_a_static_file_and_a_query_are_classified(self):
        doc = self.routes(self.task({"ui/nav.js": "navigate('/logo.png');\nfetch('/data?x=1#y');\n"}))
        self.assertEqual({(r["pattern"], r["classification"]) for r in doc["routes"]},
                         {("/logo.png", "static"), ("/data", "unknown")})

    def test_text_that_is_not_a_route_gives_no_row(self):
        c = self.task({"ui/misc.js": (
            "cache.get('/users');\nconst cfg = { path: '/tmp' };\nfetch('//cdn.example.invalid/x');\n"
            "navigate('https://example.invalid/x');\nlist.push('relative');\nlocation == '/eq';\n"),
            "py/tools.py": "path('reports/')\n"})
        doc = self.routes(c)
        self.assertEqual(doc["routes"], [])
        self.assertEqual(doc["edits"], None)
        self.assertFalse((c / "route-edits.json").exists())

    def test_a_folder_capability_is_split_by_route_group(self):
        c = self.task(SPLIT_APP)
        source = self.owner(c, "web/users.js")
        doc = self.routes(c)
        self.assertEqual(doc["edits"]["count"], 1)
        [edit] = self.edits(c)
        self.assertEqual((edit["op"], edit["capability_id"]), ("split", source))
        self.assertEqual([(p["capability_id"], p["files"]) for p in edit["parts"]],
                         [("routes-users", ["web/users.js"])])
        caps = self.curated(c)
        self.assertEqual([p["path"] for p in caps["routes-users"]["placements"]], ["web/users.js"])
        self.assertEqual(sorted(p["path"] for p in caps[source]["placements"]),
                         ["web/orders.js", "web/orders_admin.js", "web/util.js"])

    def test_parts_of_one_group_from_two_capabilities_are_merged(self):
        c = self.task(MERGE_APP)
        alpha, beta = self.owner(c, "alpha/users.js"), self.owner(c, "beta/users.js")
        self.assertNotEqual(alpha, beta)
        self.routes(c)
        ops = [(e["op"], e["capability_id"], e.get("from"),
                [(p["capability_id"], p["files"]) for p in e.get("parts", [])]) for e in self.edits(c)]
        self.assertEqual(ops, [
            ("split", alpha, None, [("routes-users", ["alpha/users.js"])]),
            ("split", beta, None, [("routes-users-2", ["beta/users.js"])]),
            ("merge", "routes-users", ["routes-users-2"], []),
        ])
        caps = self.curated(c)
        self.assertEqual(sorted(p["path"] for p in caps["routes-users"]["placements"]),
                         ["alpha/users.js", "beta/users.js"])
        self.assertNotIn("routes-users-2", caps)

    def test_a_new_id_that_exists_gets_a_number(self):
        c = self.task({**SPLIT_APP, "routes-users/keep.js": "export const k = 1;\n"})
        self.assertEqual(self.owner(c, "routes-users/keep.js"), "routes-users")
        self.routes(c)
        [edit] = self.edits(c)
        self.assertEqual(edit["parts"][0]["capability_id"], "routes-users-2")

    def test_routes_of_a_stored_script_get_an_add_edit(self):
        c = self.task({"README.md": "# app\n"})
        capture = self.bundled(c, BUNDLE)
        doc = self.routes(c)
        self.assertEqual({(r["pattern"], r["rule"], r["source"]["origin"], r["source"]["line"]) for r in doc["routes"]},
                         {("/api/items", "request", "script", 1), ("/checkout", "navigation", "script", 2)})
        self.assertTrue(all(r["source"]["path"].startswith(f"runs/{capture}/scripts/") for r in doc["routes"]))
        self.assertEqual(doc["inputs"]["captures"], [capture])
        self.assertEqual([(e["op"], e["capability_id"], e["captures"]) for e in self.edits(c)],
                         [("add", "routes-api-items", [capture]), ("add", "routes-checkout", [capture])])
        caps = self.curated(c)
        self.assertIn("routes-checkout", caps)

    def test_a_second_run_gives_the_same_record_and_prints_a_summary(self):
        c = self.task(SPLIT_APP)
        first = self.routes(c)
        self.assertEqual(self.routes(c), first)
        r = self.run_recreate("routes", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        brief = json.loads(r.stdout)
        self.assertEqual((brief["routes"], brief["groups"], brief["edits"]), (4, 2, 1))
        self.assertEqual(r.stderr.strip(),
                         "recreate routes: 4 routes in 2 groups from 4 files and 0 script(s), 0 unread, 1 edits")

    def test_a_task_without_a_capability_list_is_refused(self):
        app = write_files(self.tmp / "bare", {"main.js": "app.get('/x', h);\n"})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.refused(c, "run recreate capabilities first")
        self.assertFalse((c / "routes.json").exists())

    def test_a_folder_that_is_not_a_task_is_refused(self):
        folder = self.tmp / "plain"
        folder.mkdir()
        self.refused(folder, "not an intake task")

    def test_a_limit_below_one_is_refused(self):
        c = self.task(SPLIT_APP)
        self.refused(c, "must be 1 or more", "--max-file-bytes", "0")
        self.refused(c, "must be 1 or more", "--max-routes", "0")

    def test_a_source_file_that_changed_after_acquire_is_refused(self):
        c = self.task(SPLIT_APP)
        target = c / "quarantine" / "src" / "web" / "users.js"
        target.chmod(0o600)
        target.write_text("app.get('/other', h);\n", encoding="utf-8")
        self.refused(c, "web/users.js in the quarantine differs from its inventory record")
        self.assertFalse((c / "routes.json").exists())

    def test_a_script_that_changed_after_its_capture_is_refused(self):
        c = self.task({"README.md": "# app\n"})
        capture = self.bundled(c, BUNDLE)
        [script] = (c / "runs" / capture / "scripts").glob("*.js")
        script.chmod(0o600)
        script.write_text("navigate('/other');\n", encoding="utf-8")
        self.refused(c, "differs from its capture record")

    def test_a_capability_list_changed_after_its_record_is_refused(self):
        c = self.task(SPLIT_APP)
        path = c / "capabilities.json"
        path.chmod(0o600)
        path.write_text(path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.refused(c, "changed after the recreate step that recorded it")

    def test_a_capture_changed_after_its_record_is_refused(self):
        c = self.task({"README.md": "# app\n"})
        capture = self.bundled(c, BUNDLE)
        path = c / "runs" / capture / "capture.json"
        path.chmod(0o600)
        path.write_text(path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.refused(c, "changed after the recreate step that recorded it")

    def test_a_damaged_capability_list_is_refused(self):
        c = self.task(SPLIT_APP)
        bind(c, c / "capabilities.json", {"schema_version": 1, "capabilities": "none"})
        self.refused(c, "capabilities.json fails capability-list.schema.json")

    def test_a_deeply_nested_inventory_is_refused(self):
        c = self.task(SPLIT_APP)
        deep: object = []
        for _ in range(80):
            deep = [deep]
        doc = json.loads((c / "inventory.json").read_text(encoding="utf-8"))
        bind(c, c / "inventory.json", {**doc, "dependencies": deep})
        self.refused(c, "nests deeper than")

    def test_the_record_written_is_bound_to_its_authority_entry(self):
        c = self.task(SPLIT_APP)
        self.routes(c)
        sys.path.insert(0, str(INTAKE_SCRIPTS))
        from intakelib.recreate import authority, state

        t = state.load(str(c))
        for name in ("routes.json", "route-edits.json"):
            authority.check(t, c / name)
        path = c / "routes.json"
        path.chmod(0o600)
        path.write_text(path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(t, path)

    def test_a_file_over_the_byte_limit_is_unread_and_the_rest_are_read(self):
        c = self.task({**SPLIT_APP, "web/big.js": "app.get('/big', h);\n" + "x = 1;\n" * 20})
        doc = self.routes(c, "--max-file-bytes", "60")
        self.assertEqual(doc["unread"], [{"origin": "tree", "path": "web/big.js", "reason": "too-large"}])
        self.assertNotIn("/big", {r["pattern"] for r in doc["routes"]})
        self.assertIn("/users", {r["pattern"] for r in doc["routes"]})
        self.assertTrue(any("1 file(s) were not read" in u for u in doc["unknowns"]))

    def test_the_route_limit_stops_the_scan_and_says_so(self):
        doc = self.routes(self.task(SPLIT_APP), "--max-routes", "2")
        self.assertEqual(len(doc["routes"]), 2)
        self.assertTrue(doc["summary"]["truncated"])
        self.assertTrue(any("stopped at 2 routes" in u for u in doc["unknowns"]))

    def test_a_pattern_over_the_length_limit_gives_no_row(self):
        doc = self.routes(self.task({"srv/long.js": "app.get('/" + "a" * 600 + "', h);\napp.get('/ok', h);\n"}))
        self.assertEqual([r["pattern"] for r in doc["routes"]], ["/ok"])

    def test_unclosed_route_elements_scan_in_linear_time(self):
        c = self.task({"ui/many.jsx": "<Route " * 50000 + "\n"})
        start = time.monotonic()
        doc = self.routes(c)
        self.assertLess(time.monotonic() - start, 30)
        self.assertEqual(doc["routes"], [])

    def test_the_record_lists_its_inputs_and_the_static_unknown(self):
        c = self.task(SPLIT_APP)
        doc = self.routes(c)
        self.assertEqual(doc["task_id"], c.name)
        self.assertRegex(doc["inputs"]["inventory_sha256"], r"^[0-9a-f]{64}$")
        self.assertRegex(doc["inputs"]["capability_list_sha256"], r"^[0-9a-f]{64}$")
        self.assertIn("Static analysis only: no route was requested and no code of the app ran.", doc["unknowns"])
