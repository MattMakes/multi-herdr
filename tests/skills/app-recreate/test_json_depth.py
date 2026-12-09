from __future__ import annotations

import unittest
from pathlib import Path

from base import RecreateTestCase
from intakelib.recreate import (acquire_app, app_audit, capabilities, cdp, curate, export, gate1, sourcemap,
                                standin, web_observe)

DEEP = "[" * 100000 + "]" * 100000
DOC = '{"version": 3, "name": "pkg", "main": "index.js", "license": "MIT", "sources": [], "deep": ' + DEEP + "}"
READ_CAP = 1 << 20


class DeepJsonIsRefused(RecreateTestCase):
    def manifest(self) -> Path:
        path = self.tmp / "package.json"
        path.write_text(DOC, encoding="utf-8")
        return path

    def test_an_audit_log_line(self) -> None:
        with self.assertRaisesRegex(app_audit.AuditError, "it is not JSON"):
            app_audit._parse(DOC, 1)

    def test_a_web_capture(self) -> None:
        self.assertIsNone(curate._capture_doc(DOC.encode("utf-8")))

    def test_a_file_in_the_export_destination(self) -> None:
        with self.assertRaisesRegex(export.ExportRefused, "is not valid JSON"):
            export._parse_dest(DOC.encode("utf-8"), "capabilities.json")

    def test_a_cdp_answer(self) -> None:
        with self.assertRaisesRegex(cdp.CdpError, "the endpoint sent malformed JSON"):
            cdp._json_object(DOC, "protocol")

    def test_the_entries_of_a_package_manifest(self) -> None:
        self.manifest()
        self.assertIsNone(capabilities._read_entries("package.json", {"root": self.tmp, "read_cap": READ_CAP}))

    def test_the_name_of_a_package_manifest(self) -> None:
        self.manifest()
        self.assertIsNone(capabilities._declared_name("package.json", {"root": self.tmp, "read_cap": READ_CAP}))

    def test_a_file_that_the_operator_names_to_web(self) -> None:
        with self.assertRaises(web_observe.WebError) as caught:
            web_observe.read_json_input(str(self.manifest()), READ_CAP, "scenario_invalid")
        self.assertEqual(caught.exception.code, "scenario_invalid")

    def test_a_captured_body(self) -> None:
        self.assertIs(standin.parsed(DOC), standin.UNPARSED)

    def test_a_gate_1_decision_file(self) -> None:
        with self.assertRaisesRegex(gate1.Gate1Refused, "is not valid JSON"):
            gate1.read_decision(str(self.manifest()))

    def test_a_source_map(self) -> None:
        with self.assertRaises(sourcemap.SourceMapError) as caught:
            sourcemap._load(DOC.encode("utf-8"))
        self.assertEqual(caught.exception.code, "map_invalid")

    def test_a_manifest_in_the_inventory(self) -> None:
        self.manifest()
        item = {"path": "package.json", "sha256": "0" * 64}
        self.assertEqual(acquire_app._manifest_error(self.tmp, item, READ_CAP), "the manifest does not parse")

    def test_the_licence_of_a_package_manifest(self) -> None:
        self.assertIsNone(acquire_app._manifest_licence(self.manifest(), DOC))


if __name__ == "__main__":
    unittest.main()
