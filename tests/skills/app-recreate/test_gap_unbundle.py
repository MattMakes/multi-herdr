from __future__ import annotations

import argparse
import hashlib
import io
import json
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import RecreateTestCase, bind, write_files  # noqa: E402

from intakelib import index  # noqa: E402
from intakelib.recreate import authority, cmd_unbundle, state, unbundle  # noqa: E402

TABLE = ('(()=>{var mods={11:(m,x,req)=>{var dep=req(22);m.exports=function(){return dep+1}},'
         '22:function(m){m.exports=/a}"/g.test("x;y")}};function load(k){return mods[k](k)}load(11)})();')
ARRAY_TABLE = "!function(list){list[0]()}([function(a,b){b.one=1},,function(a,b){b.two=2}]);"
PAIRED = '({1:[function(require,module,exports){module.exports=2},{"./two":2}],2:[function(r,m){m.x=1},{}]});'
STRING_KEYS = 'var t={"./src/alpha.js":(e,t)=>{t.a=1},"./src/beta.js":e=>{e.b=2}};'
NESTED = "var t={1:function(m){m.inner={5:function(){},6:function(){}}},2:function(m){m.z=3}};"
METHODS = "var api={open:function(){return 1},close:function(){return 2}};api.open();"
MARKERS = "!function(){// src/alpha.js\nvar a=1;function f(){return a}\n/*! ./src/beta.js */var b=f();}();"
CONCAT = "(function(){/* CONCATENATED MODULE: ./src/gamma.js */var g=1;\n// CONCATENATED MODULE: ./src/delta.js\nvar d=g;})();"
WRAPPERS = 'define("alpha",["beta"],function(b){return{x:b}});define("beta",[],function(){return 2});'
PLAIN = "var total=`sum ${`inner ${count}`}`;if(total){show(total)}else{hide()}"
CAPTURE = "w-0123456789abcdef"


def split(text: str) -> unbundle.Result:
    return unbundle.unbundle(text.encode("utf-8"))


def modules(result: unbundle.Result) -> list[unbundle.OutFile]:
    return [f for f in result.files if f.kind == "module"]


def source_of(raw: bytes, f: unbundle.OutFile) -> bytes:
    return b"".join(raw[a:b] for a, b in f.ranges)


class ShapeTest(unittest.TestCase):
    def test_an_object_table_keyed_by_number_gives_1_module_for_each_entry(self):
        result = split(TABLE)
        self.assertEqual(result.shape, "module-table")
        self.assertEqual([f.key for f in modules(result)], ["11", "22"])
        self.assertEqual(result.unknowns, [])

    def test_a_table_module_holds_exactly_the_bytes_of_its_function(self):
        found = modules(split(TABLE))[1]
        self.assertEqual(source_of(TABLE.encode(), found), b'function(m){m.exports=/a}"/g.test("x;y")}')

    def test_the_bytes_outside_the_modules_go_to_the_rest_file(self):
        rest = [f for f in split(TABLE).files if f.kind == "rest"]
        self.assertEqual([f.path for f in rest], ["rest.js"])
        self.assertIn(b"function load(k)", source_of(TABLE.encode(), rest[0]))

    def test_an_array_of_functions_is_a_table_keyed_by_position_with_holes_counted(self):
        result = split(ARRAY_TABLE)
        self.assertEqual(result.shape, "module-table")
        self.assertEqual([f.key for f in modules(result)], ["0", "2"])

    def test_a_table_of_function_and_dependency_pairs_keeps_only_the_function(self):
        found = modules(split(PAIRED))
        self.assertEqual([f.key for f in found], ["1", "2"])
        self.assertEqual(source_of(PAIRED.encode(), found[1]), b"function(r,m){m.x=1}")

    def test_string_keys_and_arrow_functions_make_a_table(self):
        self.assertEqual([f.key for f in modules(split(STRING_KEYS))], ["./src/alpha.js", "./src/beta.js"])

    def test_a_table_inside_a_module_is_not_a_second_table(self):
        self.assertEqual([f.key for f in modules(split(NESTED))], ["1", "2"])

    def test_an_object_of_methods_keyed_by_words_is_not_a_table(self):
        self.assertEqual(split(METHODS).shape, "unknown")

    def test_marker_comments_cut_the_bundle_at_each_marker(self):
        result = split(MARKERS)
        self.assertEqual(result.shape, "marker-comments")
        self.assertEqual([f.key for f in modules(result)], ["src/alpha.js", "./src/beta.js"])
        self.assertTrue(modules(result)[0].text.startswith("// src/alpha.js\nvar a=1;\n"))

    def test_concatenated_module_markers_name_their_module(self):
        self.assertEqual([f.key for f in modules(split(CONCAT))], ["./src/gamma.js", "./src/delta.js"])

    def test_1_marker_is_not_a_shape(self):
        self.assertEqual(split("// src/alpha.js\nvar a=1;").shape, "unknown")

    def test_repeated_wrapper_calls_give_1_module_for_each_call(self):
        result = split(WRAPPERS)
        self.assertEqual(result.shape, "wrapper-calls")
        self.assertEqual([f.key for f in modules(result)], ["alpha", "beta"])

    def test_1_wrapper_call_is_not_a_shape(self):
        self.assertEqual(split('define("alpha",[],function(){return 1});').shape, "unknown")

    def test_an_unknown_shape_gives_1_whole_file_and_an_unknown(self):
        result = split(PLAIN)
        self.assertEqual([(f.path, f.kind, f.ranges) for f in result.files], [("whole.js", "whole", [(0, len(PLAIN))])])
        self.assertEqual(result.unknowns, [unbundle.UNKNOWN_SHAPE])


class FormatTest(unittest.TestCase):
    def test_formatting_changes_only_white_space(self):
        for text in (TABLE, MARKERS, WRAPPERS, PLAIN, PAIRED):
            with self.subTest(text=text[:20]):
                joined = "".join(f.text for f in split(text).files)
                self.assertEqual(sorted(index.tokens(joined)), sorted(index.tokens(text)))

    def test_braces_and_statements_get_new_lines_and_indents(self):
        self.assertEqual(split("if(a){b();c()}else{d()}").files[0].text, "if(a){\n  b();\n  c()\n}else{\n  d()\n}\n")

    def test_a_for_header_stays_on_1_line(self):
        self.assertEqual(split("for(i=0;i<n;i++){x()}").files[0].text, "for(i=0;i<n;i++){\n  x()\n}\n")

    def test_a_new_line_of_the_bundle_stays(self):
        self.assertEqual(split("a=b\n(c)").files[0].text, "a=b\n(c)\n")

    def test_literals_keep_their_braces_and_semicolons(self):
        text = 'x="{;}";y=`{;}${z}`;w=/[{;}]/g;'
        self.assertEqual(split(text).files[0].text, 'x="{;}";\ny=`{;}${z}`;\nw=/[{;}]/g;\n')

    def test_identifiers_are_not_renamed(self):
        self.assertIn("var dep=req(22);", modules(split(TABLE))[0].text)

    def test_ranges_are_byte_offsets_after_multibyte_text(self):
        text = 'var s="\N{LATIN SMALL LETTER E WITH ACUTE}\N{EURO SIGN}";' + WRAPPERS
        raw = text.encode("utf-8")
        found = modules(unbundle.unbundle(raw))
        self.assertTrue(source_of(raw, found[0]).startswith(b'define("alpha"'))


class DamagedTest(unittest.TestCase):
    def assert_refused(self, raw: bytes, code: str) -> None:
        with self.assertRaises(unbundle.Refused) as caught:
            unbundle.unbundle(raw)
        self.assertEqual(caught.exception.code, code)

    def test_an_unterminated_string_is_damaged(self):
        self.assert_refused(b'var a="open;', "bundle_damaged")

    def test_an_unterminated_comment_is_damaged(self):
        self.assert_refused(b"var a=1;/* open", "bundle_damaged")

    def test_an_unterminated_template_is_damaged(self):
        self.assert_refused(b"var a=`open ${b}", "bundle_damaged")

    def test_an_unbalanced_brace_is_damaged(self):
        self.assert_refused(b"function f(){return 1", "bundle_damaged")

    def test_a_mismatched_bracket_is_damaged(self):
        self.assert_refused(b"f(a]", "bundle_damaged")

    def test_a_nul_byte_is_refused(self):
        self.assert_refused(b"var a=1;\0", "bundle_binary")

    def test_text_that_is_not_utf8_is_refused(self):
        self.assert_refused(b"var a='\xff';", "bundle_not_utf8")


class LimitTest(unittest.TestCase):
    def test_a_bundle_over_the_byte_limit_is_refused(self):
        with mock.patch.object(unbundle, "MAX_BUNDLE_BYTES", 10):
            with self.assertRaises(unbundle.Refused) as caught:
                unbundle.unbundle(b"var a=1;var b=2;")
        self.assertEqual(caught.exception.code, "bundle_too_large")

    def test_more_modules_than_the_limit_are_refused(self):
        with mock.patch.object(unbundle, "MAX_MODULES", 1):
            with self.assertRaises(unbundle.Refused) as caught:
                split(TABLE)
        self.assertEqual(caught.exception.code, "too_many_modules")

    def test_more_tokens_than_the_limit_are_refused(self):
        with mock.patch.object(unbundle, "MAX_TOKENS", 3):
            with self.assertRaises(unbundle.Refused) as caught:
                split("var a=1;")
        self.assertEqual(caught.exception.code, "too_many_tokens")

    def test_formatted_output_over_the_limit_is_refused(self):
        with mock.patch.object(unbundle, "MAX_OUTPUT_BYTES", 8):
            with self.assertRaises(unbundle.Refused) as caught:
                split(PLAIN)
        self.assertEqual(caught.exception.code, "output_too_large")

    def test_template_literals_nested_over_the_limit_are_refused(self):
        with mock.patch.object(unbundle, "MAX_TEMPLATE_NESTING", 1):
            with self.assertRaises(unbundle.Refused) as caught:
                split("x=`a${`b`}`;")
        self.assertEqual(caught.exception.code, "template_nesting")

    def test_the_indent_stops_at_its_limit(self):
        with mock.patch.object(unbundle, "MAX_INDENT", 1):
            text = split("a(){b(){c()}}").files[0].text
        self.assertIn("\n  c()", text)
        self.assertNotIn("\n    c()", text)


class CommandTest(RecreateTestCase):
    def acquired(self, bundle: str) -> Path:
        app = write_files(self.tmp / "app", {"web/app.js": bundle, "README.md": "fixture\n"})
        return Path(self.ok("acquire", str(app))["task_dir"])

    def unbundled(self, c: Path, rel: str = "quarantine/src/web/app.js") -> dict:
        self.ok("unbundle", "--task", str(c), "--input", rel)
        return json.loads(next((c / "unbundle").glob("b-*/unbundle.json")).read_text(encoding="utf-8"))

    def unbundle(self, c: Path, rel: str = "quarantine/src/web/app.js"):
        return self.run_recreate("unbundle", "--task", str(c), "--input", rel)

    def captured(self, c: Path, bundle: bytes) -> str:
        digest = hashlib.sha256(bundle).hexdigest()
        rel = f"runs/{CAPTURE}/scripts/{digest}.js"
        write_files(c, {rel: bundle})
        bind(c, c / "runs" / CAPTURE / "capture.json",
             {"capture_id": CAPTURE, "scripts": [{"path": rel, "sha256": digest, "bytes": len(bundle)}]})
        return rel

    def test_the_record_passes_its_schema_and_its_authority_entry(self):
        c = self.acquired(TABLE)
        doc = self.unbundled(c)
        self.assertEqual(self.schema_errors(doc, "unbundle"), [])
        t = state.load(str(c))
        authority.check(t, c / "unbundle" / doc["bundle_id"] / "unbundle.json")
        self.assertEqual(doc["shape"], "module-table")

    def test_each_file_and_range_has_the_digest_of_its_bytes(self):
        c = self.acquired(TABLE)
        doc = self.unbundled(c)
        folder = c / "unbundle" / doc["bundle_id"]
        for row in doc["files"]:
            self.assertEqual(hashlib.sha256((folder / row["path"]).read_bytes()).hexdigest(), row["sha256"])
            for r in row["ranges"]:
                self.assertEqual(hashlib.sha256(TABLE.encode()[r["start"]:r["end"]]).hexdigest(), r["sha256"])

    def test_the_input_names_its_origin_and_digest(self):
        c = self.acquired(TABLE)
        doc = self.unbundled(c)
        self.assertEqual(doc["input"], {"path": "quarantine/src/web/app.js", "origin": "quarantine",
                                        "sha256": hashlib.sha256(TABLE.encode()).hexdigest(), "bytes": len(TABLE)})
        self.assertEqual(doc["bundle_id"], "b-" + doc["input"]["sha256"][:16])

    def test_each_range_is_added_to_the_wall_and_the_wall_stays_complete(self):
        c = self.acquired(TABLE)
        doc = self.unbundled(c)
        prints = authority.trusted(state.load(str(c)), c / "fingerprints.json").doc
        names = [n for n in prints["coverage"]["fingerprinted"] if n.startswith("unbundle/")]
        self.assertEqual(len(names), sum(len(f["ranges"]) for f in doc["files"]))
        self.assertTrue(prints["coverage"]["complete"])

    def test_a_captured_script_is_an_input(self):
        c = self.acquired(PLAIN)
        rel = self.captured(c, WRAPPERS.encode())
        doc = self.unbundled(c, rel)
        self.assertEqual((doc["input"]["origin"], doc["shape"]), ("capture", "wrapper-calls"))

    def test_a_second_run_reuses_the_valid_record(self):
        c = self.acquired(TABLE)
        first = self.unbundled(c)
        r = self.unbundle(c)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("already unbundled", r.stderr)
        self.assertEqual(json.loads(r.stdout)["bundle_id"], first["bundle_id"])

    def test_a_path_that_no_record_lists_is_refused(self):
        c = self.acquired(TABLE)
        r = self.unbundle(c, "quarantine/src/web/other.js")
        self.assertEqual(r.returncode, 2)
        self.assertIn("not listed", r.stderr)

    def test_a_path_outside_the_known_places_is_refused(self):
        c = self.acquired(TABLE)
        for rel in ("inventory.json", "/etc/hosts", "quarantine/src/../inventory.json"):
            with self.subTest(rel=rel):
                self.assertEqual(self.unbundle(c, rel).returncode, 2)

    def test_a_bundle_that_changed_after_its_record_is_refused(self):
        c = self.acquired(TABLE)
        rel = self.captured(c, TABLE.encode())
        (c / rel).write_bytes(PLAIN.encode())
        r = self.unbundle(c, rel)
        self.assertEqual(r.returncode, 2)
        self.assertIn("changed after its record", r.stderr)

    def test_a_capture_record_that_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired(TABLE)
        rel = self.captured(c, TABLE.encode())
        record = c / "runs" / CAPTURE / "capture.json"
        record.write_text(record.read_text(encoding="utf-8") + " ", encoding="utf-8")
        r = self.unbundle(c, rel)
        self.assertEqual(r.returncode, 2)
        self.assertIn("capture.json", r.stderr)

    def test_a_wall_that_changed_after_its_authority_entry_is_refused_and_nothing_is_written(self):
        c = self.acquired(TABLE)
        prints = c / "fingerprints.json"
        prints.write_text(prints.read_text(encoding="utf-8") + " ", encoding="utf-8")
        r = self.unbundle(c)
        self.assertEqual(r.returncode, 2)
        self.assertFalse((c / "unbundle").exists())

    def test_an_own_record_that_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired(TABLE)
        doc = self.unbundled(c)
        record = c / "unbundle" / doc["bundle_id"] / "unbundle.json"
        record.write_text(record.read_text(encoding="utf-8").replace("module-table", "unknown"), encoding="utf-8")
        r = self.unbundle(c)
        self.assertEqual(r.returncode, 3)
        self.assertIn("no valid record", r.stderr)

    def test_an_output_folder_with_no_record_is_refused(self):
        c = self.acquired(TABLE)
        (c / "unbundle" / ("b-" + hashlib.sha256(TABLE.encode()).hexdigest()[:16])).mkdir(parents=True)
        self.assertEqual(self.unbundle(c).returncode, 3)

    def test_a_damaged_bundle_is_refused_and_nothing_is_written(self):
        c = self.acquired("function f(){return 1")
        before = (c / "fingerprints.json").read_bytes()
        r = self.unbundle(c)
        self.assertEqual(r.returncode, 3)
        self.assertIn("bundle_damaged", r.stderr)
        self.assertFalse((c / "unbundle").exists())
        self.assertEqual((c / "fingerprints.json").read_bytes(), before)

    def test_a_bundle_over_the_recorded_size_limit_is_refused_before_it_is_read(self):
        c = self.acquired(TABLE)
        args = argparse.Namespace(task=str(c), input="quarantine/src/web/app.js", json=False)
        with mock.patch.object(unbundle, "MAX_BUNDLE_BYTES", 10), redirect_stderr(io.StringIO()) as err:
            with redirect_stdout(io.StringIO()):
                self.assertEqual(cmd_unbundle.run(args), 3)
        self.assertIn("bundle_too_large", err.getvalue())

    def test_a_record_that_fails_its_schema_is_an_internal_error(self):
        c = self.acquired(TABLE)
        args = argparse.Namespace(task=str(c), input="quarantine/src/web/app.js", json=False)
        with mock.patch.object(unbundle, "UNKNOWN_SHAPE", ""), mock.patch.object(unbundle, "MIN_MODULES", 99):
            with redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO()):
                self.assertEqual(cmd_unbundle.run(args), 1)
        self.assertFalse((c / "unbundle").exists())


if __name__ == "__main__":
    unittest.main()
