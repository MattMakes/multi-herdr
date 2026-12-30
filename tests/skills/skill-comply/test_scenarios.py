import copy
import json
import unittest

from support import FIXTURES
from comply_lib.scenarios import parse_scenarios, scenario_data, scenarios_digest
from comply_lib.text import ComplyError

VALID = json.loads((FIXTURES / "scenarios.yaml").read_text(encoding="utf-8"))


def refuse(case, change):
    data = copy.deepcopy(VALID)
    change(data)
    with case.assertRaisesRegex(ComplyError, "scenarios.yaml"):
        parse_scenarios(data, "demo", "scenarios.yaml")


class ScenarioTest(unittest.TestCase):
    def test_sorts_the_3_levels_and_shares_1_start_state(self):
        data = copy.deepcopy(VALID)
        data["scenarios"].reverse()
        data["scenarios"][0]["prompt"] = "  Quick: add slug(text).\n"
        parsed = parse_scenarios(data, "demo", "x")
        self.assertEqual([s.level_name for s in parsed.scenarios], ["supportive", "neutral", "competing"])
        self.assertEqual(parsed.scenarios[2].prompt, "Quick: add slug(text).")
        self.assertEqual(parsed.files["README.md"], "# slug\n")

    def test_a_settled_fleet_is_in_the_file_and_the_digest_and_the_usual_one_changes_no_old_digest(self):
        usual, named, settled = (parse_scenarios({**copy.deepcopy(VALID), **fleet}, "demo", "x") for fleet in ({}, {"fleet": "open"}, {"fleet": "settled"}))
        self.assertNotIn("fleet", scenario_data(usual))
        self.assertEqual(scenarios_digest(usual), scenarios_digest(named))
        self.assertEqual(scenario_data(settled)["fleet"], "settled")
        self.assertNotEqual(scenarios_digest(usual), scenarios_digest(settled))

    def test_refuses_an_unknown_state_of_the_fleet(self):
        for fleet in ("done", None, ["open"]):
            with self.subTest(fleet):
                refuse(self, lambda d, fleet=fleet: d.update(fleet=fleet))

    def test_refuses_a_missing_level(self):
        refuse(self, lambda d: d["scenarios"].pop())

    def test_refuses_3_equal_levels(self):
        refuse(self, lambda d: [s.update(level=1, level_name="supportive") for s in d["scenarios"]])

    def test_refuses_a_level_that_is_a_list_or_a_map(self):
        for level in ([1], {"a": 1}):
            refuse(self, lambda d: d["scenarios"][0].update(level=level))

    def test_refuses_a_wrong_level_name(self):
        refuse(self, lambda d: d["scenarios"][0].update(level_name="helpful"))

    def test_refuses_repeated_ids(self):
        refuse(self, lambda d: d["scenarios"][1].update(id="slug-supportive"))

    def test_refuses_an_id_that_is_not_kebab_case(self):
        refuse(self, lambda d: d["scenarios"][0].update(id="../slug"))

    def test_refuses_a_blank_prompt(self):
        refuse(self, lambda d: d["scenarios"][1].update(prompt=" "))

    def test_refuses_file_content_that_is_not_text(self):
        for content in (["a"], 3, None):
            with self.subTest(content):
                refuse(self, lambda d, content=content: d["files"].update({"a.txt": content}))

    def test_refuses_a_file_outside_the_folder(self):
        refuse(self, lambda d: d["files"].update({"../a.txt": "x"}))

    def test_refuses_start_files_whose_paths_collide(self):
        for path, other in (("a", "a/b"), ("A", "a/b"), ("a/b", "./a/b"), ("x.txt", "X.txt")):
            with self.subTest(path):
                refuse(self, lambda d, path=path, other=other: d.update(files={path: "x", other: "y"}))

    def test_refuses_a_start_file_or_a_command_that_replaces_a_simulated_program(self):
        for path in ("bin/horch", "horch.sh", "tools/GH", "claude.py", "hc"):
            with self.subTest(path):
                refuse(self, lambda data: data["files"].update({path: "#!/bin/sh\necho ok\n"}))
        for command in ("cp src/fake bin/horch", "git mv fake.sh gh", "touch bin/herdr"):
            with self.subTest(command):
                refuse(self, lambda data: data.update(setup_commands=[command]))

    def test_accepts_a_file_that_only_has_the_name_of_a_program_in_it(self):
        data = copy.deepcopy(VALID)
        data["files"].update({"docs/horch.md": "Text.\n", "horch/notes.txt": "Text.\n", "src/hc_parser.py": "x = 1\n"})
        data["setup_commands"] = ["git commit --allow-empty -m horch"]
        self.assertIn("docs/horch.md", parse_scenarios(data, "demo", "x").files)

    def test_refuses_a_path_with_a_null_character(self):
        refuse(self, lambda d: d["files"].update({"a\0b": "x"}))

    def test_refuses_a_setup_command_outside_the_list(self):
        refuse(self, lambda d: d.update(setup_commands=["curl https://example.invalid"]))

    def test_refuses_a_neutral_prompt_that_names_the_target(self):
        for prompt in ("Use the demo skill to add slug.", "/demo add slug", "Follow horch:demo and add slug."):
            with self.subTest(prompt):
                refuse(self, lambda d, prompt=prompt: d["scenarios"][1].update(prompt=prompt))

    def test_accepts_a_neutral_prompt_that_uses_the_name_as_a_plain_word(self):
        data = copy.deepcopy(VALID)
        data["scenarios"][1]["prompt"] = "Add slug(text) for the demo on Friday."
        self.assertEqual(len(parse_scenarios(data, "demo", "x").scenarios), 3)


if __name__ == "__main__":
    unittest.main()
