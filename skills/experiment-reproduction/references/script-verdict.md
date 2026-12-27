# Verdict script

Copy the first code block to `reproductions/<slug>/scripts/verdict.py`. It uses
only the Python 3.10+ standard library, reads two JSON files and prints a
Markdown table. The forms of both files are in `references/documents.md`.

```sh
python3 reproductions/<slug>/scripts/verdict.py reproductions/<slug>/criteria.json reproductions/<slug>/results/results.json
```

Run it once at plan time without the second argument. Every claim then shows
`not tested`, and the last line gives the fingerprint of the criteria. Log that
fingerprint. The same value at report time shows that the criteria file did not
change in between.

Exit codes: 0 means that verdicts were printed, whatever they are. 2 means that
an input is wrong, and the message says where.

## Script

```python
import hashlib
import json
import sys
from decimal import Decimal

MODES = ("within", "at_least", "at_most")


def reject_constant(name):
    raise ValueError(f"{name} is not a usable number")


def parse(raw):
    return json.loads(raw, parse_float=Decimal, parse_constant=reject_constant)


def is_number(value):
    return isinstance(value, (int, Decimal)) and not isinstance(value, bool)


def validate_check(check):
    name = check["id"]
    if not is_number(check["expected"]):
        raise ValueError(f"check {name}: expected must be a number")
    if not is_number(check["tolerance"]) or check["tolerance"] < 0:
        raise ValueError(f"check {name}: tolerance must be a number, 0 or more")
    if check["mode"] not in MODES:
        raise ValueError(f"check {name}: mode must be one of {', '.join(MODES)}")


def validate(criteria, results):
    if not criteria["claims"]:
        raise ValueError("criteria hold no claims")
    seen = set()
    for claim in criteria["claims"]:
        if not claim["checks"]:
            raise ValueError(f"claim {claim['id']}: no checks")
        for check in claim["checks"]:
            validate_check(check)
            if check["id"] in seen:
                raise ValueError(f"check {check['id']}: id is used twice")
            seen.add(check["id"])
    for name, result in results.items():
        if name not in seen:
            raise ValueError(f"result {name}: no such check in the criteria")
        if result["measured"] is not None and not is_number(result["measured"]):
            raise ValueError(f"result {name}: measured must be a number or null")


def passes(check, measured):
    low = check["expected"] - check["tolerance"]
    high = check["expected"] + check["tolerance"]
    if check["mode"] == "at_least":
        return measured >= low
    if check["mode"] == "at_most":
        return measured <= high
    return low <= measured <= high


def judge(claim, results):
    ran = [check for check in claim["checks"] if check["id"] in results]
    if not ran:
        return "not tested"
    usable = [c for c in ran if results[c["id"]]["measured"] is not None]
    if any(not passes(c, results[c["id"]]["measured"]) for c in usable):
        return "not reproduced"
    if len(usable) < len(claim["checks"]):
        return "inconclusive"
    return "reproduced"


def render(criteria, results):
    lines = [
        "| Claim | Check | Mode | Expected | Tolerance | Measured | Verdict |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for claim in criteria["claims"]:
        verdict = judge(claim, results)
        for check in claim["checks"]:
            measured = results.get(check["id"], {}).get("measured")
            cells = [
                claim["id"],
                check["id"],
                check["mode"],
                check["expected"],
                check["tolerance"],
                "none" if measured is None else measured,
                verdict,
            ]
            lines.append("| " + " | ".join(str(cell) for cell in cells) + " |")
    return "\n".join(lines)


def main(argv):
    if len(argv) not in (1, 2):
        print("usage: verdict.py criteria.json [results.json]", file=sys.stderr)
        return 2
    try:
        with open(argv[0], "rb") as handle:
            raw = handle.read()
        criteria = parse(raw)
        results = {}
        if len(argv) == 2:
            with open(argv[1], "rb") as handle:
                results = parse(handle.read())
        validate(criteria, results)
    except KeyError as error:
        print(f"error: missing key {error}", file=sys.stderr)
        return 2
    except (AttributeError, TypeError) as error:
        print(f"error: wrong JSON structure: {error}", file=sys.stderr)
        return 2
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    print(render(criteria, results))
    print(f"\ncriteria sha256: {hashlib.sha256(raw).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

## Test

Save the second block as `test_verdict.py` beside `verdict.py` and run it with
`python3`.

```python
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("verdict.py")


def check(name="top1", expected=81.0, tolerance=0.5, mode="within"):
    return {"id": name, "expected": expected, "tolerance": tolerance, "mode": mode}


class VerdictTest(unittest.TestCase):
    def run_script(self, checks, results=None):
        criteria = {"claims": [{"id": "c1", "claim": "x", "checks": checks}]}
        with tempfile.TemporaryDirectory() as folder:
            paths = [Path(folder, "criteria.json")]
            paths[0].write_text(json.dumps(criteria))
            if results is not None:
                paths.append(Path(folder, "results.json"))
                paths[1].write_text(json.dumps(results))
            return subprocess.run(
                [sys.executable, str(SCRIPT), *map(str, paths)],
                capture_output=True,
                text=True,
            )

    def verdict(self, checks, results=None):
        done = self.run_script(checks, results)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.splitlines()[2].split(" | ")[-1].removesuffix(" |")

    def test_value_outside_tolerance_is_not_reproduced(self):
        done = self.run_script([check()], {"top1": {"measured": 78.2}})
        row = "| c1 | top1 | within | 81.0 | 0.5 | 78.2 | not reproduced |"
        self.assertIn(row, done.stdout)

    def test_limits_are_inclusive_without_rounding_error(self):
        near = [check(expected=0.3, tolerance=0.1)]
        self.assertEqual(self.verdict(near, {"top1": {"measured": 0.4}}), "reproduced")
        self.assertEqual(self.verdict(near, {"top1": {"measured": 0.2}}), "reproduced")
        self.assertEqual(
            self.verdict(near, {"top1": {"measured": 0.4001}}), "not reproduced"
        )

    def test_one_sided_modes(self):
        high = {"top1": {"measured": 90}}
        low = {"top1": {"measured": 70}}
        self.assertEqual(self.verdict([check(mode="at_least")], high), "reproduced")
        self.assertEqual(self.verdict([check(mode="at_least")], low), "not reproduced")
        self.assertEqual(self.verdict([check(mode="at_most")], low), "reproduced")
        self.assertEqual(self.verdict([check(mode="at_most")], high), "not reproduced")

    def test_skipped_check_blocks_reproduced(self):
        checks = [check(), check("top5")]
        self.assertEqual(
            self.verdict(checks, {"top1": {"measured": 81}}), "inconclusive"
        )

    def test_failed_check_outranks_skipped_check(self):
        checks = [check(), check("top5")]
        self.assertEqual(
            self.verdict(checks, {"top1": {"measured": 10}}), "not reproduced"
        )

    def test_run_without_value_is_inconclusive(self):
        self.assertEqual(
            self.verdict([check()], {"top1": {"measured": None}}), "inconclusive"
        )

    def test_no_run_is_not_tested(self):
        self.assertEqual(self.verdict([check()]), "not tested")

    def test_fingerprint_changes_with_the_tolerance(self):
        first = self.run_script([check()]).stdout.splitlines()[-1]
        again = self.run_script([check()]).stdout.splitlines()[-1]
        wider = self.run_script([check(tolerance=3)]).stdout.splitlines()[-1]
        self.assertEqual(first, again)
        self.assertNotEqual(first, wider)

    def test_bad_input_exits_2(self):
        incomplete = check()
        del incomplete["tolerance"]
        cases = [
            ([], None),
            ([incomplete], None),
            ([check(tolerance=-1)], None),
            ([check(mode="close")], None),
            ([check(), check()], None),
            ([check()], {"other": {"measured": 1}}),
            ([check()], {"top1": {"measured": float("nan")}}),
            ([check()], {"top1": {"measured": "81"}}),
            ([check()], {"top1": 78.2}),
            ([check()], [78.2]),
        ]
        for checks, results in cases:
            with self.subTest(checks=checks, results=results):
                done = self.run_script(checks, results)
                self.assertEqual(done.returncode, 2)
                self.assertTrue(done.stderr.startswith("error: "))


if __name__ == "__main__":
    unittest.main()
```
