from __future__ import annotations

import hashlib
import json
import unittest
from pathlib import Path

from base import RecreateTestCase, bind, write_files

SOURCES = {"src/pets/handlers.py": "def show():\n    return 1\n", "src/orders/handlers.py": "def list_all():\n    return 2\n"}

OPENAPI = {
    "openapi": "3.0.3",
    "info": {"title": "Fixture shop", "version": "1"},
    "paths": {
        "/pets": {
            "get": {"tags": ["pets"], "operationId": "listPets",
                    "parameters": [{"name": "limit", "in": "query"}], "responses": {"200": {}}},
            "post": {"tags": ["pets"], "requestBody": {"content": {}}, "responses": {"201": {}, "400": {}}},
        },
        "/pets/{petId}": {
            "parameters": [{"$ref": "#/components/parameters/PetId"}],
            "get": {"tags": ["pets"], "responses": {"200": {}, "404": {}}},
            "delete": {"tags": ["pets"], "responses": {"204": {}},
                       "parameters": [{"name": "petId", "in": "path", "required": True, "description": "own"}]},
        },
        "/orders": {"get": {"responses": {"200": {}}}},
        "/health": {"get": {"responses": {"200": {}}}},
        "/": {"get": {"responses": {"default": {}}}},
    },
    "components": {"parameters": {"PetId": {"$ref": "#/components/parameters/PetIdBase"},
                                  "PetIdBase": {"name": "petId", "in": "path", "required": True}}},
}

SDL = '''"""A block string that holds type Fake { x: Int }"""
schema { query: Root mutation: Changes }
# type Commented { a: Int }
type Root {
  "a field text with ( and {"
  pet(id: ID!, filter: PetFilter = {kind: "x"}): Pet @deprecated(reason: "old")
  pets: [Pet!]!
}
type Changes { addPet(input: NewPet!): Pet }
extend type Root { owner(name: String): Owner }
type Pet implements Node { id: ID! }
input NewPet { name: String! }
enum Kind { CAT DOG }
union Thing = Pet | Owner
scalar Time
interface Node { id: ID! }
type Owner { name: String }
type Subscription { petAdded: Pet }
'''

YAML = "openapi: 3.0.3\ninfo:\n  title: Fixture\npaths: {}\n"


def openapi(**changes) -> str:
    return json.dumps({**OPENAPI, **changes})


def op(doc: dict, method: str, path: str) -> dict:
    return next(o for o in doc["openapi"]["operations"] if (o["method"], o["path"]) == (method, path))


def document(doc: dict, path: str) -> dict:
    return next(d for d in doc["documents"] if d["path"] == path)


def group(doc: dict, name: str) -> dict:
    return next(g for g in doc["groups"] if g["group"] == name)


def nested(depth: int) -> str:
    return '{"openapi": "3.0.0", "paths": ' + "[" * depth + "]" * depth + "}"


def inventory(root: Path) -> list[dict]:
    files = sorted(p for p in root.rglob("*") if p.is_file())
    return [{"path": p.relative_to(root).as_posix(), "bytes": p.stat().st_size,
             "sha256": hashlib.sha256(p.read_bytes()).hexdigest()} for p in files]


class ContractsCommandTest(RecreateTestCase):
    def acquired(self, files: dict[str, str]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", {**SOURCES, **files})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        return c

    def contracts(self, c: Path) -> dict:
        r = self.run_recreate("contracts", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "contracts"), [])
        self.assertEqual(json.loads((c / "contracts.json").read_text(encoding="utf-8")), doc)
        return doc

    def edits(self, c: Path) -> dict:
        return json.loads((c / "contracts-edits.json").read_text(encoding="utf-8"))

    def test_openapi_operations_list_method_path_parameters_and_responses(self):
        doc = self.contracts(self.acquired({"api/openapi.json": openapi()}))
        self.assertEqual(document(doc, "api/openapi.json"),
                         {"path": "api/openapi.json", "kind": "openapi", "format": "json", "status": "read",
                          "reason": None, "version": "3.0.3"})
        listed = [(o["method"], o["path"]) for o in doc["openapi"]["operations"]]
        self.assertEqual(listed, [("get", "/"), ("get", "/health"), ("get", "/orders"), ("get", "/pets"),
                                  ("post", "/pets"), ("delete", "/pets/{petId}"), ("get", "/pets/{petId}")])
        self.assertEqual(op(doc, "get", "/pets"),
                         {"document": "api/openapi.json", "method": "get", "path": "/pets",
                          "operation_id": "listPets", "group": "pets", "group_source": "tag",
                          "parameters": [{"name": "limit", "in": "query", "required": False}],
                          "unresolved_refs": [], "request_body": False, "responses": ["200"]})
        self.assertTrue(op(doc, "post", "/pets")["request_body"])
        self.assertEqual(op(doc, "post", "/pets")["responses"], ["201", "400"])

    def test_path_parameters_merge_and_local_refs_resolve(self):
        doc = self.contracts(self.acquired({"api/openapi.json": openapi()}))
        expected = [{"name": "petId", "in": "path", "required": True}]
        self.assertEqual(op(doc, "get", "/pets/{petId}")["parameters"], expected)
        self.assertEqual(op(doc, "delete", "/pets/{petId}")["parameters"], expected)

    def test_untagged_operations_group_by_first_path_segment_or_root(self):
        doc = self.contracts(self.acquired({"api/openapi.json": openapi()}))
        self.assertEqual((op(doc, "get", "/orders")["group"], op(doc, "get", "/orders")["group_source"]),
                         ("orders", "path"))
        self.assertEqual((op(doc, "get", "/")["group"], op(doc, "get", "/")["group_source"]), ("root", "root"))

    def test_groups_match_capabilities_by_id(self):
        doc = self.contracts(self.acquired({"api/openapi.json": openapi()}))
        self.assertEqual(group(doc, "pets"), {"group": "pets", "operations": 4, "match": "exact",
                                              "capability_id": "pets"})
        self.assertEqual(group(doc, "health")["match"], "none")
        self.assertIn("group health: no capability matches; no proposal", doc["unknowns"])

    def test_a_group_matches_the_last_part_of_a_capability_id(self):
        app = write_files(self.tmp / "app-suffix", {"shop-pets/a.py": "X = 1\n", "api/openapi.json": openapi()})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        self.assertIn("shop-pets", [cap["capability_id"] for cap in listing["capabilities"]])
        self.assertEqual(group(self.contracts(c), "pets")["match"], "suffix")

    def test_a_group_that_matches_2_capabilities_is_ambiguous(self):
        c = self.acquired({"api/openapi.json": openapi(), "web-health/a.py": "X = 1\n", "app-health/b.py": "Y = 2\n"})
        doc = self.contracts(c)
        self.assertEqual(group(doc, "health"), {"group": "health", "operations": 1, "match": "ambiguous",
                                                "capability_id": None})
        self.assertIn("group health: 2 capabilities match; no proposal", doc["unknowns"])
        self.assertEqual([e["capability_id"] for e in self.edits(c)["edits"]], ["orders", "pets"])

    def test_an_exact_match_wins_over_a_suffix_match(self):
        doc = self.contracts(self.acquired({"api/openapi.json": openapi(), "web-orders/a.py": "X = 1\n"}))
        self.assertEqual((group(doc, "orders")["match"], group(doc, "orders")["capability_id"]), ("exact", "orders"))

    def test_proposals_are_an_edits_file_that_curate_applies(self):
        c = self.acquired({"api/openapi.json": openapi()})
        doc = self.contracts(c)
        edits = self.edits(c)
        self.assertEqual(self.schema_errors(edits, "capability-edits"), [])
        self.assertEqual(doc["proposals"], {"edits_file": "contracts-edits.json", "edits": 2})
        self.assertEqual([e["capability_id"] for e in edits["edits"]], ["orders", "pets"])
        self.ok("curate", "--task", str(c), "--edits", str(c / "contracts-edits.json"), "--json")
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        pets = next(cap for cap in listing["capabilities"] if cap["capability_id"] == "pets")
        self.assertEqual(len(pets["behaviors"]), 4)
        self.assertIn("Given the declared operation POST /pets, when a client calls it, "
                      "then the service answers with a declared status: 201, 400.", pets["behaviors"])
        self.assertIn("GET /pets accepts the declared parameters limit (query) "
                      "and answers only the declared statuses 200.", pets["acceptance_criteria"])

    def test_a_run_with_no_match_removes_the_edits_file_of_an_earlier_run(self):
        c = self.acquired({"api/openapi.json": openapi()})
        self.contracts(c)
        self.assertTrue((c / "contracts-edits.json").is_file())
        listing = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        for cap in listing["capabilities"]:
            cap["capability_id"] = f"zz-{cap['capability_id']}-x"
        bind(c, c / "capabilities.json", listing)
        doc = self.contracts(c)
        self.assertEqual(doc["proposals"], {"edits_file": None, "edits": 0})
        self.assertFalse((c / "contracts-edits.json").exists())

    def test_graphql_sdl_lists_root_operations_arguments_and_types(self):
        doc = self.contracts(self.acquired({"schema/shop.graphql": SDL}))
        self.assertEqual(document(doc, "schema/shop.graphql")["status"], "read")
        self.assertEqual(doc["graphql"]["roots"], {"query": "Root", "mutation": "Changes", "subscription": None})
        self.assertEqual(doc["graphql"]["operations"], [
            {"kind": "mutation", "name": "addPet", "arguments": ["input"], "document": "schema/shop.graphql"},
            {"kind": "query", "name": "owner", "arguments": ["name"], "document": "schema/shop.graphql"},
            {"kind": "query", "name": "pet", "arguments": ["id", "filter"], "document": "schema/shop.graphql"},
            {"kind": "query", "name": "pets", "arguments": [], "document": "schema/shop.graphql"},
        ])
        kinds = {t["name"]: t["kind"] for t in doc["graphql"]["types"]}
        self.assertEqual(kinds, {"Changes": "type", "Kind": "enum", "NewPet": "input", "Node": "interface",
                                 "Owner": "type", "Pet": "type", "Root": "type", "Subscription": "type",
                                 "Thing": "union", "Time": "scalar"})

    def test_graphql_default_roots_apply_without_a_schema_block(self):
        sdl = "type Query { a: Int }\ntype Mutation { b(x: Int): Int }\ntype Subscription { c: Int }\n"
        doc = self.contracts(self.acquired({"api/one.gql": sdl}))
        self.assertEqual([(o["kind"], o["name"]) for o in doc["graphql"]["operations"]],
                         [("mutation", "b"), ("query", "a"), ("subscription", "c")])

    def test_openapi_yaml_is_listed_and_not_read(self):
        doc = self.contracts(self.acquired({"api/openapi.yaml": YAML, "conf/other.yaml": "name: x\n"}))
        self.assertEqual([d["path"] for d in doc["documents"]], ["api/openapi.yaml"])
        self.assertEqual(document(doc, "api/openapi.yaml")["status"], "not_read")
        self.assertIn("api/openapi.yaml: an OpenAPI YAML document is listed and not read", doc["unknowns"])

    def test_swagger_2_is_listed_and_not_read(self):
        doc = self.contracts(self.acquired({"api/swagger.json": json.dumps({"swagger": "2.0", "paths": {}})}))
        self.assertEqual(document(doc, "api/swagger.json")["status"], "not_read")
        self.assertEqual(doc["openapi"]["operations"], [])

    def test_json_that_is_no_contract_is_not_listed(self):
        doc = self.contracts(self.acquired({"conf/settings.json": json.dumps({"paths": {"/a": {}}})}))
        self.assertEqual(doc["documents"], [])
        self.assertEqual(doc["proposals"], {"edits_file": None, "edits": 0})

    def test_a_damaged_document_is_recorded_and_the_others_are_read(self):
        c = self.acquired({"api/openapi.json": openapi(), "api/broken.json": '{"openapi": "3.1.0", "paths": {',
                           "api/bad-shape.json": json.dumps({"openapi": "3.0.0", "paths": ["/a"]}),
                           "api/broken.graphql": "type Query { a: Int\n"})
        doc = self.contracts(c)
        for path in ("api/broken.json", "api/bad-shape.json", "api/broken.graphql"):
            self.assertEqual(document(doc, path)["status"], "damaged", path)
        self.assertEqual(len(doc["openapi"]["operations"]), 7)

    def test_a_json_document_over_the_depth_limit_is_damaged(self):
        doc = self.contracts(self.acquired({"api/deep.json": nested(70)}))
        self.assertEqual(document(doc, "api/deep.json")["status"], "damaged")
        self.assertIn("deeper", document(doc, "api/deep.json")["reason"])

    def test_a_graphql_document_over_the_depth_limit_is_damaged(self):
        doc = self.contracts(self.acquired({"api/deep.graphql": "type Query { a: Int @x(v: " + "[" * 70 + ") }"}))
        self.assertEqual(document(doc, "api/deep.graphql")["status"], "damaged")

    def test_an_external_ref_is_an_unresolved_ref_and_an_unknown(self):
        paths = {"/pets": {"get": {"tags": ["pets"], "responses": {"200": {}},
                                   "parameters": [{"$ref": "other.json#/components/parameters/Q"}]}}}
        doc = self.contracts(self.acquired({"api/openapi.json": openapi(paths=paths)}))
        self.assertEqual(op(doc, "get", "/pets")["unresolved_refs"], ["other.json#/components/parameters/Q"])
        self.assertIn("api/openapi.json: 1 $ref value(s) do not resolve inside the document", doc["unknowns"])

    def test_a_quarantine_file_that_changed_after_acquire_is_refused(self):
        c = self.acquired({"api/openapi.json": openapi()})
        target = c / "quarantine" / "src" / "api" / "openapi.json"
        target.chmod(0o600)
        target.write_text(openapi(paths={}), encoding="utf-8")
        r = self.run_recreate("contracts", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("api/openapi.json in the quarantine differs from its inventory record", r.stderr)
        self.assertFalse((c / "contracts.json").exists())

    def test_an_inventory_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired({"api/openapi.json": openapi()})
        inv = c / "inventory.json"
        inv.chmod(0o600)
        inv.write_text(inv.read_text(encoding="utf-8").replace("openapi.json", "openapi2.json"), encoding="utf-8")
        r = self.run_recreate("contracts", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("inventory.json", r.stderr)
        self.assertFalse((c / "contracts.json").exists())

    def test_a_contracts_record_changed_after_its_authority_entry_is_refused_by_a_gate(self):
        from intakelib.recreate import authority, state

        c = self.acquired({"api/openapi.json": openapi()})
        self.contracts(c)
        record = c / "contracts.json"
        record.chmod(0o600)
        record.write_text(record.read_text(encoding="utf-8").replace("listPets", "otherName"), encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(c)), record)

    def test_a_task_with_no_capability_list_is_refused(self):
        app = write_files(self.tmp / "app-bare", {**SOURCES, "api/openapi.json": openapi()})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("contracts", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("run recreate capabilities first", r.stderr)

    def test_the_summary_on_stdout_holds_counts_only(self):
        c = self.acquired({"api/openapi.json": openapi(), "schema/shop.graphql": SDL})
        r = self.run_recreate("contracts", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        summary = json.loads(r.stdout)
        self.assertEqual((summary["openapi_operations"], summary["graphql_operations"], summary["proposed_edits"]),
                         (7, 4, 2))
        self.assertNotIn("listPets", r.stdout)


class ContractsLimitTest(unittest.TestCase):
    def setUp(self) -> None:
        import tempfile

        self._tmp = tempfile.TemporaryDirectory(prefix="recreate-contracts-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def analyze(self, files: dict[str, str], **limits) -> dict:
        from intakelib.recreate import contracts

        write_files(self.root, files)
        bounded = contracts.DEFAULT_LIMITS._replace(**limits)
        return contracts.analyze(self.root, inventory(self.root), ["pets"], bounded)[0]

    def test_a_document_over_the_size_limit_is_not_read(self):
        doc = self.analyze({"api/openapi.json": openapi()}, document_bytes=64)
        self.assertEqual(doc["documents"][0]["status"], "not_read")
        self.assertIn("64", doc["documents"][0]["reason"])

    def test_the_operation_limit_cuts_the_list_and_sets_truncated(self):
        doc = self.analyze({"api/openapi.json": openapi()}, operations=3)
        self.assertEqual(len(doc["openapi"]["operations"]), 3)
        self.assertTrue(doc["truncated"])
        self.assertIn("the operations limit of 3 cut the list", doc["unknowns"])

    def test_the_document_limit_cuts_the_list_and_sets_truncated(self):
        doc = self.analyze({"a/one.graphql": "type Query { a: Int }\n", "b/two.graphql": "scalar T\n"}, documents=1)
        self.assertEqual([d["path"] for d in doc["documents"]], ["a/one.graphql"])
        self.assertTrue(doc["truncated"])

    def test_a_ref_loop_stops_and_is_unresolved(self):
        loop = {"parameters": {"A": {"$ref": "#/components/parameters/B"}, "B": {"$ref": "#/components/parameters/A"}}}
        paths = {"/pets": {"get": {"parameters": [{"$ref": "#/components/parameters/A"}], "responses": {}}}}
        doc = self.analyze({"api/openapi.json": openapi(paths=paths, components=loop)})
        self.assertEqual(doc["openapi"]["operations"][0]["unresolved_refs"], ["#/components/parameters/A"])


if __name__ == "__main__":
    unittest.main()
