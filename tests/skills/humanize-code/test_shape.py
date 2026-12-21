import unittest

from support import functions_of

import shape


class SimilarityTest(unittest.TestCase):
    def setUp(self):
        self.functions = functions_of("similar.rs")

    def test_functions_that_differ_in_names_and_literals_score_high(self):
        ratio = shape.similarity(self.functions["total_price"], self.functions["total_weight"])
        self.assertGreaterEqual(ratio, 0.9)

    def test_unrelated_functions_score_low(self):
        ratio = shape.similarity(self.functions["total_price"], self.functions["render_header"])
        self.assertLess(ratio, 0.5)

    def test_band_names(self):
        self.assertEqual(shape.band(0.95), "same")
        self.assertEqual(shape.band(0.75), "gap")
        self.assertEqual(shape.band(0.55), "related")
        self.assertIsNone(shape.band(0.45))


class UnificationTest(unittest.TestCase):
    def setUp(self):
        self.functions = functions_of("holes.rs")

    def test_one_literal_gives_one_data_hole(self):
        result = shape.unification(self.functions["base"], self.functions["one_literal"])
        self.assertEqual((result["data_holes"], result["structural_holes"]), (1, 0))

    def test_one_statement_gives_one_structural_hole(self):
        result = shape.unification(self.functions["base"], self.functions["one_statement"])
        self.assertEqual((result["data_holes"], result["structural_holes"]), (0, 1))

    def test_template_ratio_drops_with_a_structural_hole(self):
        data = shape.unification(self.functions["base"], self.functions["one_literal"])
        structural = shape.unification(self.functions["base"], self.functions["one_statement"])
        self.assertGreater(data["template_ratio"], structural["template_ratio"])


def functions_in(text):
    import rust_adapter

    return {f.name: f for f in rust_adapter.extract_functions(text, "x.rs")}


class SignatureBucketTest(unittest.TestCase):
    def test_a_tuple_parameter_shares_the_bucket_of_its_fields(self):
        found = functions_in("fn f(pair: (Name, Age)) -> u8 { 1 }\nfn g(age: Age, name: Name) -> u8 { 2 }\n")
        self.assertEqual(shape.signature_bucket(found["f"]), shape.signature_bucket(found["g"]))


class AlphaEqualTest(unittest.TestCase):
    def test_bodies_that_differ_only_in_local_names_are_alpha_equal(self):
        found = functions_in(
            "fn f(items: &[u32]) -> u32 { let total = items.len(); total + 1 }\n"
            "fn g(values: &[u32]) -> u32 { let count = values.len(); count + 1 }\n"
        )
        self.assertEqual(shape.alpha_hash(found["f"]), shape.alpha_hash(found["g"]))

    def test_a_different_free_name_breaks_alpha_equality(self):
        found = functions_in(
            "fn f(items: &[u32]) -> u32 { let total = items.len(); total + 1 }\n"
            "fn g(items: &[u32]) -> u32 { let total = items.capacity(); total + 1 }\n"
        )
        self.assertNotEqual(shape.alpha_hash(found["f"]), shape.alpha_hash(found["g"]))

    def test_a_different_literal_breaks_alpha_equality(self):
        found = functions_in(
            "fn f(items: &[u32]) -> u32 { items.len() as u32 + 1 }\n"
            "fn g(items: &[u32]) -> u32 { items.len() as u32 + 2 }\n"
        )
        self.assertNotEqual(shape.alpha_hash(found["f"]), shape.alpha_hash(found["g"]))


class ComponentTest(unittest.TestCase):
    def setUp(self):
        self.functions = functions_of("components.rs")

    def test_two_independent_groups_give_two_components(self):
        groups = shape.components(self.functions["two_jobs"])
        self.assertEqual([c["statements"] for c in groups], [[0, 1, 2, 6], [3, 4, 5]])

    def test_one_shared_variable_gives_one_component(self):
        self.assertEqual(len(shape.components(self.functions["one_chain"])), 1)

    def test_component_lines(self):
        groups = shape.components(self.functions["two_jobs"])
        self.assertEqual(groups[1]["lines"], [[5, 5], [6, 6], [7, 7]])


class FlagTest(unittest.TestCase):
    def setUp(self):
        self.functions = functions_of("flags.rs")
        self.population = list(self.functions.values())

    def flags_of(self, name):
        return shape.flag_parameters(self.functions[name], self.population)

    def test_bool_used_only_in_a_condition_is_a_flag(self):
        self.assertEqual([f["param"] for f in self.flags_of("render")], ["loud"])

    def test_stored_bool_is_not_a_flag(self):
        self.assertEqual(self.flags_of("store"), [])

    def test_returned_bool_is_not_a_flag(self):
        self.assertEqual(self.flags_of("echo"), [])

    def test_literal_call_sites_are_counted_without_tests(self):
        sites = self.flags_of("render")[0]["literal_call_sites"]
        self.assertEqual(
            sites,
            [{"line": 24, "path": "flags.rs", "value": "true"}, {"line": 28, "path": "flags.rs", "value": "false"}],
        )


class EffectTest(unittest.TestCase):
    def setUp(self):
        self.functions = functions_of("effects.rs")

    def test_each_category_has_its_positive_case(self):
        for category in [
            "fs", "net", "process", "env", "time", "random", "stdio", "panic",
            "mutates_param", "fallible", "async", "unsafe", "lock",
        ]:
            with self.subTest(category=category):
                self.assertEqual(shape.effects(self.functions["uses_" + category]), [category])

    def test_pure_function_has_no_effects(self):
        self.assertEqual(shape.effects(self.functions["pure_sum"]), [])


class FanInTest(unittest.TestCase):
    def setUp(self):
        functions = functions_of("fanin.rs")
        self.rows = shape.fan_in(list(functions.values()))

    def row(self, name):
        return self.rows["fanin.rs::" + name]

    def test_caller_counts(self):
        self.assertEqual(self.row("shared_helper")["callers"], 2)
        self.assertEqual(self.row("step_one")["callers"], 1)

    def test_a_test_caller_does_not_count(self):
        self.assertEqual(self.row("unused_by_code")["callers"], 0)

    def test_single_caller_private(self):
        self.assertTrue(self.row("step_one")["single_caller_private"])
        self.assertFalse(self.row("shared_helper")["single_caller_private"])
        self.assertFalse(self.row("forward")["single_caller_private"])

    def test_pass_through(self):
        self.assertTrue(self.row("forward")["pass_through"])
        self.assertFalse(self.row("step_four")["pass_through"])
        self.assertTrue(self.row("other")["pass_through"])
        self.assertFalse(self.row("entry")["pass_through"])

    def test_entangled_helpers(self):
        self.assertEqual(
            self.row("entry")["private_helpers"],
            ["fanin.rs::step_one", "fanin.rs::step_three", "fanin.rs::step_two"],
        )


if __name__ == "__main__":
    unittest.main()
