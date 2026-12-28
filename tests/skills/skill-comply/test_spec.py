import copy
import json
import unittest

from support import FIXTURES, TempCase
from comply_lib.spec import load_spec, parse_spec, save_spec, spec_data, spec_digest
from comply_lib.text import ComplyError

VALID = json.loads((FIXTURES / "test_first.spec.yaml").read_text(encoding="utf-8"))


def changed(path, value):
    data = copy.deepcopy(VALID)
    place = data
    for key in path[:-1]:
        place = place[key]
    place[path[-1]] = value
    return data


BAD_FIELDS = {
    "domains is text": (("domains",), "example.com"),
    "each domain": (("domains",), ["*"]),
    "a wildcard domain": (("domains",), ["*.example.com"]),
    "an address": (("domains",), ["93.184.216.34"]),
    "a number for an address": (("domains",), ["2130706433"]),
    "a hexadecimal address": (("domains",), ["0x7f.0x0.0x0.0x1"]),
    "an IPv6 address": (("domains",), ["[::1]"]),
    "a name with no dot": (("domains",), ["localhost"]),
    "a name that ends with a dot": (("domains",), ["localhost."]),
    "a URL": (("domains",), ["https://example.com"]),
    "a port": (("domains",), ["example.com:22"]),
    "blank id": (("id",), " "),
    "name is a number": (("name",), 3),
    "no source": (("source_rule",), None),
    "version is a boolean": (("version",), True),
    "unknown mode": (("mode",), "strict"),
    "no steps": (("steps",), []),
    "steps is a map": (("steps",), {}),
    "blank step id": (("steps", 0, "id"), ""),
    "blank description": (("steps", 0, "description"), "  "),
    "required is text": (("steps", 0, "required"), "false"),
    "blank detector": (("steps", 0, "detector", "description"), ""),
    "repeated step id": (("steps", 1, "id"), "write_test"),
    "unknown order step": (("steps", 1, "detector", "after_step"), "nothing"),
    "order names itself": (("steps", 1, "detector", "after_step"), "run_test_red"),
    "same step before and after": (("steps", 1, "detector", "before_step"), "write_test"),
    "threshold is text": (("scoring", "threshold_promote_to_hook"), "0.6"),
    "threshold is a boolean": (("scoring", "threshold_promote_to_hook"), True),
    "threshold is above 1": (("scoring", "threshold_promote_to_hook"), 1.5),
    "threshold is very large": (("scoring", "threshold_promote_to_hook"), 10**400),
    "threshold is not a number": (("scoring", "threshold_promote_to_hook"), float("nan")),
}


class SpecValidationTest(unittest.TestCase):
    def test_accepts_the_example(self):
        spec = parse_spec(VALID, "x")
        self.assertEqual([s.id for s in spec.steps], ["write_test", "run_test_red", "write_impl", "run_test_green", "refactor"])
        self.assertEqual(spec.steps[1].after_step, "write_test")
        self.assertIsNone(spec.steps[0].after_step)

    def test_refuses_each_bad_field(self):
        for name, (path, value) in BAD_FIELDS.items():
            with self.subTest(name), self.assertRaisesRegex(ComplyError, "spec.yaml"):
                parse_spec(changed(path, value), "spec.yaml")

    def test_refuses_a_cycle_of_order_limits_over_3_steps(self):
        data = copy.deepcopy(VALID)
        data["steps"][0]["detector"] = {"description": "d", "after_step": "run_test_green"}
        with self.assertRaisesRegex(ComplyError, "cycle"):
            parse_spec(data, "x")

    def test_a_rubric_has_no_order_limits(self):
        with self.assertRaisesRegex(ComplyError, "rubric"):
            parse_spec(changed(("mode",), "rubric"), "x")


class SpecFileTest(TempCase):
    def test_save_and_load_give_an_equal_spec_and_leave_out_unset_limits(self):
        spec = parse_spec(changed(("name",), "été"), "x")
        path = self.tmp / "spec.yaml"
        save_spec(path, spec)
        self.assertEqual(load_spec(path), spec)
        text = path.read_text(encoding="utf-8")
        self.assertIn("été", text)
        self.assertNotIn("null", text)
        self.assertEqual(list(spec_data(spec)["steps"][0]["detector"]), ["description", "before_step"])

    def test_the_domains_are_in_the_file_and_in_the_digest_only_when_a_person_named_them(self):
        closed, named = parse_spec(VALID, "x"), parse_spec(changed(("domains",), ["docs.example.com"]), "x")
        path = self.tmp / "spec.yaml"
        save_spec(path, named)
        self.assertEqual((load_spec(path).domains, closed.domains), (("docs.example.com",), ()))
        self.assertNotIn("domains", spec_data(closed))
        self.assertNotEqual(spec_digest(named), spec_digest(closed))

    def test_never_replaces_a_file_or_a_link_to_nothing(self):
        spec = parse_spec(VALID, "x")
        old = self.write("spec.yaml", "old")
        link = self.tmp / "link.yaml"
        link.symlink_to(self.tmp / "nothing")
        for path in (old, link):
            with self.subTest(path.name), self.assertRaises(ComplyError):
                save_spec(path, spec)
        self.assertEqual(old.read_text(), "old")
        self.assertFalse((self.tmp / "nothing").exists())

    def test_a_missing_or_broken_file_is_named(self):
        broken = self.write("broken.yaml", "steps: [")
        for path in (self.tmp / "missing.yaml", broken):
            with self.subTest(path.name), self.assertRaisesRegex(ComplyError, path.name):
                load_spec(path)


if __name__ == "__main__":
    unittest.main()
