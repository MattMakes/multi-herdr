# script: load-estimate

Computes the numbers of the load sizing stage. Python 3.10 or newer,
standard library only. Units are decimal: 1 kB = 1000 bytes,
1 GB = 1000000000 bytes.

Copy the first `python` block to a temporary file, for example
`load_estimate.py`, and run:

```sh
python3 load_estimate.py --users 4000 --actions 20 --records 4000 --record-kb 2 --years 3
```

Options:

- `--users`: daily active users.
- `--actions`: actions per user per day.
- `--records`: records written per day.
- `--record-kb`: size of 1 record in kB.
- `--years`: retention in years.
- `--node-rps`: requests per second that 1 machine of the current size
  serves. Default 100, an unsourced placeholder. Replace it with a measured
  number when one exists.

It prints JSON: average and peak requests per second, storage in GB, and
each scaling step with `apply` or `defer` and the peak rate that triggers
it. A step triggers at a share of `--node-rps`: bigger machine at 70
percent, cache at 100 percent, read replicas at 200 percent, sharding at 400
percent. These shares and the peak factors 2 and 5 are unsourced starting
values. Write the agreed triggers into
`System context and load`.

```python
import argparse
import json
import sys

SECONDS_PER_DAY = 86400
DAYS_PER_YEAR = 365
PEAK_LOW = 2
PEAK_HIGH = 5
STEPS = [
    ("bigger machine", 0.7),
    ("cache with expiry and invalidation", 1.0),
    ("read replicas", 2.0),
    ("sharding", 4.0),
]


def estimate(users, actions, records, record_kb, years, node_rps=100.0):
    average = users * actions / SECONDS_PER_DAY
    peak_low = average * PEAK_LOW
    peak_high = average * PEAK_HIGH
    storage_gb = records * record_kb * 1000 * DAYS_PER_YEAR * years / 1e9
    steps = []
    for name, share in STEPS:
        trigger = node_rps * share
        steps.append({
            "step": name,
            "trigger_peak_rps": round(trigger, 2),
            "action": "apply" if peak_high >= trigger else "defer",
        })
    return {
        "average_rps": round(average, 2),
        "peak_rps_low": round(peak_low, 2),
        "peak_rps_high": round(peak_high, 2),
        "storage_gb": round(storage_gb, 2),
        "steps": steps,
    }


def parse(argv):
    parser = argparse.ArgumentParser(description="Load sizing arithmetic")
    parser.add_argument("--users", type=float, required=True)
    parser.add_argument("--actions", type=float, required=True)
    parser.add_argument("--records", type=float, required=True)
    parser.add_argument("--record-kb", type=float, required=True)
    parser.add_argument("--years", type=float, required=True)
    parser.add_argument("--node-rps", type=float, default=100.0)
    return parser.parse_args(argv)


def main(argv):
    args = parse(argv)
    values = [args.users, args.actions, args.records, args.record_kb, args.years]
    if min(values) < 0 or args.node_rps <= 0:
        print("error: inputs must not be negative and --node-rps must be above 0", file=sys.stderr)
        return 2
    result = estimate(args.users, args.actions, args.records, args.record_kb, args.years, args.node_rps)
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

## Test

The second `python` block is the test. It reads this file, writes the first
block to a temporary file, loads it, and checks it. Run it from the folder that holds the skill folder:

```sh
python3 -I -c "import os,re,runpy,sys,tempfile;p=sys.argv[1];b=re.findall(r'\`{3}python\n(.*?)\`{3}',open(p).read(),re.S);t=os.path.join(tempfile.mkdtemp(),'test.py');open(t,'w').write(b[1]);runpy.run_path(t,init_globals={'MD':p},run_name='__main__')" wf-improve-code-quality/references/script-load-estimate.md
```

```python
import contextlib
import io
import json
import os
import re
import runpy
import tempfile

blocks = re.findall(r"`{3}python\n(.*?)`{3}", open(MD).read(), re.S)
module_path = os.path.join(tempfile.mkdtemp(), "load_estimate.py")
with open(module_path, "w", encoding="utf-8") as handle:
    handle.write(blocks[0])
ns = runpy.run_path(module_path, run_name="load_estimate")

r = ns["estimate"](4000, 20, 4000, 2, 3)
assert r["average_rps"] == 0.93, r
assert r["peak_rps_low"] == 1.85, r
assert r["peak_rps_high"] == 4.63, r
assert r["storage_gb"] == 8.76, r
actions = {s["step"]: s["action"] for s in r["steps"]}
assert actions["read replicas"] == "defer", actions
assert actions["sharding"] == "defer", actions
assert actions["bigger machine"] == "defer", actions

big = ns["estimate"](2000000, 50, 1, 1, 1, node_rps=100)
big_actions = {s["step"]: s["action"] for s in big["steps"]}
assert big_actions["bigger machine"] == "apply", big
assert big_actions["sharding"] == "apply", big

out = io.StringIO()
with contextlib.redirect_stdout(out):
    code = ns["main"](["--users", "4000", "--actions", "20", "--records", "4000", "--record-kb", "2", "--years", "3"])
assert code == 0
assert json.loads(out.getvalue())["storage_gb"] == 8.76

err = io.StringIO()
with contextlib.redirect_stderr(err):
    code = ns["main"](["--users", "-1", "--actions", "1", "--records", "1", "--record-kb", "1", "--years", "1"])
assert code == 2, code

print("load-estimate: all tests pass")
```
