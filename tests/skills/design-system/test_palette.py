import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
SCRIPT = Path(__file__).resolve().parents[3] / "skills/design-system/scripts/palette.py"
spec = importlib.util.spec_from_file_location("palette", SCRIPT)
palette = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = palette
spec.loader.exec_module(palette)

VECTORS = [
    ("TV-01", "#2563eb", "light", 10, {}, 0.2241, 0.1223, 262.88, False, "#001053", 17.51, 1.20),
    ("TV-02", "#2563eb", "light", 50, {}, 0.5690, 0.1923, 262.88, False, "#366ee6", 4.64, 4.53),
    ("TV-03", "#2563eb", "light", 90, {}, 0.9138, 0.0415, 262.88, True, "#d4e3ff", 1.29, 16.23),
    ("TV-04", "#2563eb", "dark", 50, {}, 0.5690, 0.1635, 262.88, False, "#4171d6", 4.61, 4.56),
    ("TV-05", "#dc2626", "light", 40, {}, 0.4828, 0.1884, 27.33, False, "#b01116", 7.15, 2.94),
    ("TV-06", "#dc2626", "light", 95, {}, 0.9569, 0.0215, 27.33, True, "#ffece9", 1.14, 18.43),
    ("TV-07", "#16a34a", "light", 50, {}, 0.5690, 0.1376, 149.21, False, "#2b8d47", 4.20, 5.00),
    ("TV-08", "#16a34a", "light", 80, {}, 0.8276, 0.0924, 149.21, False, "#9cd8a6", 1.64, 12.79),
    ("TV-09", "#d97706", "light", 20, {}, 0.3103, 0.0845, 51.39, True, "#502100", 13.47, 1.56),
    ("TV-10", "#d97706", "dark", 60, {}, 0.6552, 0.1433, 58.32, False, "#d07723", 3.31, 6.35),
    ("TV-11", "#0d9488", "light", 85, {}, 0.8707, 0.0626, 184.70, False, "#a6e2d9", 1.45, 14.50),
    ("TV-12", "#7c3aed", "dark", 30, {}, 0.3966, 0.1427, 293.01, False, "#4c308b", 9.99, 2.10),
    ("TV-13", "#2563eb", "dark", 20, {"mute": dict(keep=0.5, full_until=25, recover_at=60)}, 0.3103, 0.0661, 262.88, False, "#1e2f52", 13.26, 1.58),
    ("TV-14", "#2563eb", "dark", 40, {"mute": dict(keep=0.5, full_until=25, recover_at=60)}, 0.4828, 0.1116, 262.88, False, "#3c5c9d", 6.54, 3.21),
    ("TV-15", "#2563eb", "light", 50, {"vividness": 100}, 0.5690, 0.2367, 262.88, True, "#2267ff", 4.72, 4.45),
    ("TV-16", "#2563eb", "light", 50, {"vividness": 0}, 0.5690, 0.0, None, False, "#777777", 4.48, 4.69),
    ("TV-17", "#777777", "light", 50, {"kind": "neutral"}, 0.5690, 0.0, None, False, "#777777", 4.48, 4.69),
    ("TV-18", "#777777", "light", 95, {"kind": "neutral", "tint": "warm"}, 0.9569, 0.0085, 75.00, False, "#f4f0eb", 1.13, 18.51),
]


def channel_gap(a, b):
    pa = [int(a[i:i + 2], 16) for i in (1, 3, 5)]
    pb = [int(b[i:i + 2], 16) for i in (1, 3, 5)]
    return max(abs(x - y) for x, y in zip(pa, pb))


def run(*args):
    return subprocess.run(
        [sys.executable, "-I", SCRIPT, *args], capture_output=True, text=True
    )


class TestVectors(unittest.TestCase):
    def test_vectors(self):
        for vec in VECTORS:
            name, seed, mode, tone, opts, L, C, h, mapped, hexv, cw, ck = vec
            with self.subTest(vector=name):
                got = palette.stop_color(seed, mode, tone, **opts)
                self.assertAlmostEqual(got["L"], L, delta=0.001)
                self.assertAlmostEqual(got["C"], C, delta=0.002)
                if h is not None:
                    self.assertAlmostEqual(got["h"], h, delta=0.5)
                self.assertEqual(got["mapped"], mapped)
                self.assertLessEqual(channel_gap(got["hex"], hexv), 1)
                self.assertAlmostEqual(palette.contrast_ratio(got["hex"], "#ffffff"), cw, delta=0.03)
                self.assertAlmostEqual(palette.contrast_ratio(got["hex"], "#000000"), ck, delta=0.03)

    def test_tone_to_lightness(self):
        for tone, expected in [(5, 0.1769), (10, 0.2241), (20, 0.3103), (50, 0.5690), (80, 0.8276), (90, 0.9138), (95, 0.9569)]:
            with self.subTest(tone=tone):
                self.assertAlmostEqual(palette.tone_lightness(tone), expected, delta=0.0005)

    def test_ends_are_black_and_white(self):
        self.assertEqual(palette.stop_color("#2563eb", "light", 0)["hex"], "#000000")
        self.assertEqual(palette.stop_color("#2563eb", "dark", 100)["hex"], "#ffffff")

    def test_mute_leaves_light_and_neutral_alone(self):
        mute = dict(keep=0.5, full_until=25, recover_at=60)
        plain = palette.stop_color("#2563eb", "light", 20)
        muted = palette.stop_color("#2563eb", "light", 20, mute=mute)
        self.assertEqual(plain["hex"], muted["hex"])


class TestContrast(unittest.TestCase):
    def test_known_ratio(self):
        self.assertAlmostEqual(palette.contrast_ratio("#2563eb", "#ffffff"), 5.17, delta=0.01)
        self.assertAlmostEqual(palette.contrast_ratio("#000000", "#ffffff"), 21.0, delta=0.001)

    def test_report_truncates(self):
        self.assertEqual(palette.truncate_ratio(4.499), 4.49)
        self.assertEqual(palette.truncate_ratio(4.5), 4.5)

    def test_composite(self):
        self.assertEqual(palette.composite("#000000", 0.5, "#ffffff"), "#808080")


class TestValidation(unittest.TestCase):
    def good(self, **over):
        req = {"families": [{"id": "accent", "seed": "#2563eb"}]}
        req.update(over)
        return req

    def test_rejects(self):
        bad = [
            {"families": []},
            {"families": [{"id": "Accent", "seed": "#2563eb"}]},
            {"families": [{"id": "black", "seed": "#2563eb"}]},
            {"families": [{"id": "white", "seed": "#2563eb"}]},
            {"families": [{"id": "a", "seed": "#2563eb"}, {"id": "a", "seed": "#dc2626"}]},
            {"families": [{"id": "a", "seed": "#25"}]},
            {"families": [{"id": "a", "seed": "#2563eb"}], "vividness": 101},
            {"families": [{"id": "a", "seed": "#2563eb"}], "stops": [0, 50, 101]},
            {"families": [{"id": "a", "seed": "#2563eb"}], "stops": [0, 50, 50]},
        ]
        for req in bad:
            with self.subTest(req=req):
                with self.assertRaises(palette.PaletteError):
                    palette.normalize_request(req)

    def test_normalizes(self):
        req = palette.normalize_request(self.good())
        self.assertEqual(req["families"][0]["seed"], "#2563eb")
        self.assertEqual(req["vividness"], 50)
        self.assertEqual(req["modes"], ["light", "dark"])
        self.assertEqual(req["stops"], list(range(0, 101, 5)))
        short = palette.normalize_request({"families": [{"id": "a", "seed": "ABC"}]})
        self.assertEqual(short["families"][0]["seed"], "#aabbcc")

    def test_deterministic(self):
        a = json.dumps(palette.generate(self.good()), sort_keys=True)
        b = json.dumps(palette.generate(self.good()), sort_keys=True)
        self.assertEqual(a, b)


class TestGenerate(unittest.TestCase):
    SEEDS = ["--seed", "accent=#2563eb", "--seed", "danger=#dc2626", "--seed", "success=#15803d", "--seed", "warning=#b45309", "--seed", "info=#0d9488"]

    def test_ramp_is_monotonic(self):
        out = palette.generate({"families": [{"id": "accent", "seed": "#2563eb"}]})
        ramp = out["families"]["accent"]["light"]
        lums = [palette.luminance(ramp[str(t)]) for t in sorted(int(k) for k in ramp)]
        self.assertEqual(lums, sorted(lums))
        self.assertTrue(out["diagnostics"]["accent"]["light"]["monotonic"])

    def test_roles_cover_shadcn_names(self):
        req = {"families": [
            {"id": "accent", "seed": "#2563eb"},
            {"id": "danger", "seed": "#dc2626"},
            {"id": "success", "seed": "#16a34a"},
            {"id": "warning", "seed": "#d97706"},
            {"id": "info", "seed": "#0d9488"},
        ]}
        out = palette.generate(req)
        for mode in ("light", "dark"):
            roles = out["roles"][mode]
            for name in ("background", "foreground", "card", "muted", "muted-foreground", "border", "input", "ring",
                         "primary", "primary-foreground", "destructive", "destructive-foreground",
                         "success", "success-foreground", "warning", "warning-foreground", "info", "info-foreground"):
                self.assertIn(name, roles)

    def test_generated_roles_pass_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "ramp.json")
            res = run("ramp", *self.SEEDS, "--json", path)
            self.assertEqual(res.returncode, 0, res.stderr)
            checked = run("check", path)
            self.assertEqual(checked.returncode, 0, checked.stdout)
            self.assertIn("pass", checked.stdout)
            self.assertNotIn("FAIL", checked.stdout)

    def test_neutral_roles_use_the_specified_stops_and_alpha(self):
        out = palette.generate({"families": [{"id": "brand", "seed": "#2563eb"}]})
        roles = out["roles"]["dark"]
        neutral = out["families"]["neutral"]["dark"]
        self.assertEqual(roles["surface"], neutral["15"])
        self.assertEqual(roles["disabled-text"], neutral["35"])
        self.assertEqual(roles["primary-icon"], neutral["100"])
        self.assertEqual(roles["skeleton"], neutral["35"])
        self.assertEqual(roles["strong-border"], neutral["35"])
        self.assertEqual(roles["overlay-hover"], "#ffffff0d")
        self.assertEqual(roles["overlay-pressed"], "#ffffff1a")
        self.assertGreaterEqual(palette.contrast_ratio(roles["secondary-icon"], roles["surface"]), 3)

    def test_contrast_records_show_stop_and_grounds(self):
        out = palette.generate({"families": [{"id": "brand", "seed": "#2563eb"}]})
        record = next(row for row in out["contrast"] if row["token"] == "input" and row["mode"] == "light")
        self.assertEqual(record["preferred_stop"], 60)
        self.assertEqual(record["chosen_stop"], 55)
        self.assertIn("moved to stop 55", record["note"])
        self.assertIn(out["roles"]["light"]["surface"], record["grounds"])
        self.assertEqual(record["need"], 3)
        self.assertTrue(record["pass"])


def pin(stop, color, policy="pin-exact", **options):
    return dict(mode="light", stop=stop, hex=color, policy=policy, **options)


def generate_brand(*pins):
    return palette.generate({"families": [{"id": "brand", "seed": "#2563eb", "pins": pins}]})


class TestPins(unittest.TestCase):
    def test_seed_pin_matches_role_and_ramp(self):
        out = palette.generate({"families": [{"id": "accent", "seed": "#3366ee"}]})
        stop = str(out["seed_stops"]["accent"])
        for mode in ("light", "dark"):
            self.assertEqual(out["families"]["accent"][mode][stop], "#3366ee")
            self.assertEqual(out["roles"][mode]["primary"], "#3366ee")

    def test_gray_role_seed_uses_neutral_ramp(self):
        out = palette.generate({"families": [{"id": "accent", "seed": "#777777"}]})
        ramp = out["families"]["accent"]["light"]
        self.assertEqual(ramp["50"], "#777777")
        self.assertLess(palette.hex_to_oklch(ramp["40"])[1], 0.001)
        self.assertEqual(out["roles"]["light"]["background"], "#f1f1f1")

    def test_two_exact_pins_interpolate_source_and_spread(self):
        out = generate_brand(pin(30, "#4a385c"), pin(75, "#bdb6a8"))
        ramp = out["families"]["brand"]["light"]
        self.assertEqual(ramp["30"], "#4a385c")
        self.assertEqual(ramp["75"], "#bdb6a8")
        self.assertNotEqual(ramp["50"], "#366ee6")
        self.assertEqual(ramp["5"], palette.stop_color("#4a385c", "light", 5)["hex"])
        self.assertEqual(ramp["100"], "#ffffff")

    def test_pin_sources_mix_hue_across_zero(self):
        out = generate_brand(pin(30, "#573047", "pin-near", max_delta_e=100),
                             pin(70, "#cf927c", "pin-near", max_delta_e=100))
        ramp = out["families"]["brand"]["light"]
        hue = palette.hex_to_oklch(ramp["50"])[2]
        self.assertAlmostEqual(hue, 12.6, delta=1)
        self.assertEqual(ramp["95"], palette.stop_color("#cf927c", "light", 95)["hex"])

    def test_pull_moves_thirty_five_percent_toward_pin(self):
        out = generate_brand(pin(50, "#6e6e6e", "pin-pull"))
        received = out["families"]["brand"]["light"]["50"]
        self.assertLessEqual(channel_gap(received, "#847241"), 1)

    def test_near_reports_received_color_within_tolerance(self):
        out = generate_brand(pin(50, "#6e6e6e", "pin-near", max_delta_e=1))
        diagnostic, = out["diagnostics"]["brand"]["light"]["pins"]
        received = out["families"]["brand"]["light"]["50"]
        self.assertEqual(diagnostic["received"], received)
        self.assertAlmostEqual(diagnostic["delta_e"], palette.delta_e(received, "#6e6e6e"))
        self.assertLessEqual(diagnostic["delta_e"], 1)

    def test_nonmonotonic_pins_reject_only_the_affected_family(self):
        out = generate_brand(pin(30, "#dddddd"), pin(70, "#222222"))
        self.assertNotIn("brand", out["families"])
        self.assertIn("neutral", out["families"])
        self.assertIn("brand light ramp is not monotonic after pins", out["errors"])

    def test_pins_reject_duplicate_mode_and_stop(self):
        with self.assertRaisesRegex(palette.PaletteError, "duplicate pin"):
            generate_brand(pin(50, "#777777"), pin(50, "#808080"))

    def test_pins_reject_colored_endpoint(self):
        with self.assertRaisesRegex(palette.PaletteError, "pin at stop 0"):
            generate_brand(pin(0, "#222222"))

    def test_cli_pin_is_exact(self):
        res = run("ramp", "--seed", "brand=#2563eb", "--pin", "brand:light:50=#777777:pin-exact")
        self.assertEqual(res.returncode, 0, res.stderr)
        self.assertEqual(json.loads(res.stdout)["families"]["brand"]["light"]["50"], "#777777")


class TestCli(unittest.TestCase):
    def test_help_exits_zero(self):
        for sub in ("ramp", "contrast", "check"):
            with self.subTest(sub=sub):
                self.assertEqual(run(sub, "--help").returncode, 0)

    def test_contrast_command(self):
        res = run("contrast", "#2563eb", "#ffffff")
        self.assertEqual(res.returncode, 0)
        self.assertEqual(res.stdout.strip(), "5.16")

    def test_ramp_css_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            css = os.path.join(tmp, "p.css")
            res = run("ramp", "--seed", "accent=#2563eb", "--css", css)
            self.assertEqual(res.returncode, 0, res.stderr)
            text = open(css).read()
            self.assertIn(":root", text)
            self.assertIn(".dark", text)
            self.assertIn("--color-accent-50:", text)

    def test_ramp_rejects_bad_seed(self):
        res = run("ramp", "--seed", "accent=nothex")
        self.assertNotEqual(res.returncode, 0)

    def test_ramp_rejects_role_without_inner_stop(self):
        res = run("ramp", "--seed", "accent=#2563eb", "--stops", "0,100")
        self.assertEqual(res.returncode, 2)
        self.assertIn("role families require an inner stop", res.stderr)

    def test_ramp_rejects_neutral_with_reserved_role_id(self):
        res = run("ramp", "--seed", "blue=#2563eb", "--neutral", "accent=#777777")
        self.assertEqual(res.returncode, 2)
        self.assertIn("neutral family cannot use role id accent", res.stderr)

    def test_check_fails_on_low_contrast(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "tokens.json")
            with open(path, "w") as fh:
                json.dump({"light": {"background": "#ffffff", "foreground": "#cccccc"}}, fh)
            res = run("check", path)
            self.assertEqual(res.returncode, 1)
            self.assertIn("FAIL", res.stdout)

    def test_check_fails_when_a_passing_pair_has_missing_roles(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "tokens.json")
            with open(path, "w") as fh:
                json.dump({"light": {"background": "#ffffff", "foreground": "#111111"}}, fh)
            res = run("check", path)
            self.assertEqual(res.returncode, 1)
            self.assertIn("light foreground on background 18.88 need 4.5 pass", res.stdout)
            self.assertIn("light primary-foreground on primary", res.stdout)
            self.assertIn("missing primary-foreground, primary", res.stdout)
            self.assertIn("dark missing mode", res.stdout)

    def test_check_reports_a_missing_token_for_the_selected_mode(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "tokens.json")
            with open(path, "w") as fh:
                json.dump({"light": {"background": "#ffffff", "foreground": "#111111"}}, fh)
            res = run("check", path, "--modes", "light")
            self.assertEqual(res.returncode, 1)
            self.assertIn("light foreground on card missing card", res.stdout)
            self.assertNotIn("dark ", res.stdout)

    def test_check_measures_translucent_tint_over_surface(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "tokens.json")
            tokens = {"background": "#ffffff", "surface": "#000000", "card": "#ffffff",
                      "warning-muted": "#ffffff40", "warning-muted-foreground": "#000000"}
            with open(path, "w") as fh:
                json.dump({"dark": tokens}, fh)
            res = run("check", path, "--modes", "dark")
            self.assertEqual(res.returncode, 1)
            self.assertIn("dark warning-muted-foreground on warning-muted over surface 2.02 need 4.5 FAIL", res.stdout)

    def test_check_requires_the_neutral_primary_icon_without_an_accent(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "palette.json")
            out = palette.generate({"modes": ["light"], "families": [{"id": "brand", "seed": "#2563eb"}]})
            del out["roles"]["light"]["primary-icon"]
            with open(path, "w") as fh:
                json.dump(out, fh)
            res = run("check", path)
            self.assertEqual(res.returncode, 1)
            self.assertIn("light primary-icon on background missing primary-icon", res.stdout)

    def test_derive_keeps_explicit_content_and_inherits_other_fills(self):
        with tempfile.TemporaryDirectory() as tmp:
            base_path = os.path.join(tmp, "base.json")
            tokens_path = os.path.join(tmp, "tokens.json")
            base = run("ramp", *TestGenerate.SEEDS, "--json", base_path)
            self.assertEqual(base.returncode, 0, base.stderr)
            with open(base_path) as fh:
                original = json.load(fh)["roles"]["light"]
            with open(tokens_path, "w") as fh:
                json.dump({"light": {"warning": "#dd9000", "warning-foreground": "#111111"}}, fh)
            res = run("derive", tokens_path, "--base", base_path)
            self.assertEqual(res.returncode, 0, res.stderr)
            roles = json.loads(res.stdout)["roles"]["light"]
            self.assertEqual(roles["warning"], "#dd9000")
            self.assertEqual(roles["warning-foreground"], "#111111")
            self.assertEqual(roles["success"], original["success"])
            self.assertEqual(roles["warning-muted"], original["warning-muted"])
            self.assertGreaterEqual(palette.contrast_ratio(roles["warning-text"], roles["surface"]), 4.58)
            self.assertNotEqual(roles["warning-text"], original["warning-text"])
            self.assertEqual(roles["warning-icon"], roles["warning-text"])
            self.assertEqual(roles["warning-border"], roles["warning-text"])


if __name__ == "__main__":
    unittest.main()
