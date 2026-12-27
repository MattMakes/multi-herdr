# Verdict script

Copy the Python block to `scripts/verdict.py` in the target's folder. It uses
only the standard library of Python 3.9 or later, reads two JSON files and
prints a Markdown table. The forms of both files are in
`references/documents.md`. Run it from the target's folder:

```sh
python3 scripts/verdict.py criteria.json results/results.json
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
