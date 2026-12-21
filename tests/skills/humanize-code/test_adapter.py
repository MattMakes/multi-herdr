import unittest

from support import fixture_text, functions_of

import rust_adapter

LEXER_SAMPLE = r"""fn lexer_sample<'a>(input: &'a str) -> Vec<Vec<u8>> {
    let plain = "a \"quoted\" } brace";
    let raw = r#"raw "with" quotes { and } braces"#;
    let ch = '}';
    let escaped = '\'';
    // a line comment with fn hidden() { }
    /* a block /* nested */ comment with { */
    let byte = b'x';
    let nested: Vec<Vec<u8>> = Vec::new();
    nested
}
"""


class TokenizerTest(unittest.TestCase):
    def setUp(self):
        self.tokens = rust_adapter.tokenize(LEXER_SAMPLE)
        self.texts = [t.text for t in self.tokens]

    def kinds_of(self, text):
        return [t.kind for t in self.tokens if t.text == text]

    def test_strings_are_single_literals(self):
        self.assertIn('"a \\"quoted\\" } brace"', self.texts)
        self.assertEqual(self.kinds_of('"a \\"quoted\\" } brace"'), ["literal"])

    def test_raw_string_is_one_literal(self):
        self.assertIn('r#"raw "with" quotes { and } braces"#', self.texts)

    def test_char_literals_are_literals(self):
        self.assertEqual(self.kinds_of("'}'"), ["literal"])
        self.assertEqual(self.kinds_of("'\\''"), ["literal"])
        self.assertEqual(self.kinds_of("b'x'"), ["literal"])

    def test_lifetimes_are_not_char_literals(self):
        self.assertEqual(self.kinds_of("'a"), ["lifetime", "lifetime"])

    def test_comments_are_dropped(self):
        self.assertNotIn("hidden", self.texts)
        self.assertNotIn("block", self.texts)
        self.assertNotIn("comment", self.texts)

    def test_braces_inside_text_do_not_count(self):
        self.assertEqual(self.texts.count("{"), 1)
        self.assertEqual(self.texts.count("}"), 1)

    def test_nested_generics_close_one_by_one(self):
        self.assertNotIn(">>", self.texts)
        self.assertEqual(self.texts.count(">"), 5)

    def test_lines_follow_comments(self):
        byte = next(t for t in self.tokens if t.text == "byte")
        self.assertEqual(byte.line, 8)


class FunctionRecordTest(unittest.TestCase):
    def setUp(self):
        self.functions = functions_of("functions.rs")

    def test_finds_every_function_with_qualified_names(self):
        self.assertEqual(
            sorted(self.functions),
            [
                "Counter::fmt",
                "Counter::increment",
                "Counter::outer",
                "Counter::outer::inner",
                "bounded",
                "free_function",
                "tests::counts_up",
            ],
        )

    def test_line_spans(self):
        spans = {name: (f.start_line, f.end_line) for name, f in self.functions.items()}
        self.assertEqual(spans["free_function"], (1, 3))
        self.assertEqual(spans["Counter::increment"], (10, 12))
        self.assertEqual(spans["Counter::outer"], (14, 19))
        self.assertEqual(spans["Counter::outer::inner"], (15, 17))
        self.assertEqual(spans["Counter::fmt"], (23, 25))
        self.assertEqual(spans["tests::counts_up"], (33, 35))

    def test_test_functions_are_marked(self):
        tests = sorted(n for n, f in self.functions.items() if f.is_test)
        self.assertEqual(tests, ["tests::counts_up"])

    def test_visibility(self):
        self.assertEqual(self.functions["free_function"].visibility, "pub")
        self.assertEqual(self.functions["Counter::outer"].visibility, "private")
        self.assertEqual(self.functions["Counter::fmt"].visibility, "pub")

    def test_params_and_return_type(self):
        increment = self.functions["Counter::increment"]
        self.assertEqual(increment.params, [("self", "&mut Self"), ("by", "u32")])
        self.assertEqual(self.functions["Counter::fmt"].return_type, "std::fmt::Result")
        self.assertEqual(
            self.functions["Counter::fmt"].params[1], ("f", "&mut std::fmt::Formatter<'_>")
        )

    def test_where_clause_does_not_hide_the_function(self):
        bounded = self.functions["bounded"]
        self.assertEqual((bounded.start_line, bounded.end_line), (38, 43))
        self.assertEqual((bounded.generics, bounded.return_type), (["T"], "T"))

    def test_ids_carry_the_path(self):
        self.assertEqual(self.functions["free_function"].id, "functions.rs::free_function")

    def test_statements_have_line_spans(self):
        outer = self.functions["Counter::outer"]
        self.assertEqual([(s.start_line, s.end_line) for s in outer.statements], [(15, 17), (18, 18)])


if __name__ == "__main__":
    unittest.main()
