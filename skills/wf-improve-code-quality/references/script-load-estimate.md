# script: load-estimate

Computes the numbers of the load sizing stage. Python 3.10 or newer,
standard library only. Units are decimal: 1 kB = 1000 bytes,
1 GB = 1000000000 bytes.

Copy the first `python` block to a temporary file, for example
`load_estimate.py`, and run:

```sh
python3 load_estimate.py --users 4000 --actions 20 --requests-per-action 1 --records 4000 --record-kb 2 --years 3
```

Options:

- `--users`: daily active users.
- `--actions`: actions per user per day.
- `--requests-per-action`: server requests per user action, averaged over
  the action mix. Take it from request logs divided by actions, or count
  the requests of each action type and weight each count by how often that
  type occurs. No default.
- `--records`: records written per day.
- `--record-kb`: size of 1 record in kB.
- `--years`: retention in years.
- `--capacity-rps`: the measured peak requests per second that the
  bottleneck resource serves before it saturates. No default.
- `--bottleneck`: the resource that saturates first, found by measurement:
  `cpu`, `db-reads`, `db-writes`, `storage` or `unknown` (the default).

It prints JSON: average and peak requests per second, storage in GB, the
utilization (high peak divided by `--capacity-rps`), and each scaling step
with an action. With no measured capacity every step reads `measure`. With
an unknown bottleneck every step reads `diagnose`. Otherwise a step that
relieves the bottleneck reads `candidate`, and any other step reads
`not for this bottleneck`. The peak factors 2 and 5 are unsourced starting
values. Apply a candidate only when the utilization passes the trigger the
requester agreed, and write that trigger into `System context and load`.

```python
import argparse
import json
import sys

SECONDS_PER_DAY = 86400
DAYS_PER_YEAR = 365
PEAK_LOW = 2
PEAK_HIGH = 5
BOTTLENECKS = ["unknown", "cpu", "db-reads", "db-writes", "storage"]
STEPS = [
    ("bigger machine", {"cpu", "db-reads", "db-writes"}),
    ("cache with expiry and invalidation", {"cpu", "db-reads"}),
    ("read replicas", {"db-reads"}),
    ("sharding", {"db-writes", "storage"}),
]


def step_action(relieves, capacity_rps, bottleneck):
    if capacity_rps is None:
        return "measure"
    if bottleneck == "unknown":
        return "diagnose"
    return "candidate" if bottleneck in relieves else "not for this bottleneck"


def estimate(users, actions, requests_per_action, records, record_kb, years,
             capacity_rps=None, bottleneck="unknown"):
    average = users * actions * requests_per_action / SECONDS_PER_DAY
    peak_high = average * PEAK_HIGH
    storage_gb = records * record_kb * 1000 * DAYS_PER_YEAR * years / 1e9
    utilization = None if capacity_rps is None else round(peak_high / capacity_rps, 2)
    steps = [{"step": name, "action": step_action(relieves, capacity_rps, bottleneck)}
             for name, relieves in STEPS]
    return {
        "average_rps": round(average, 2),
        "peak_rps_low": round(average * PEAK_LOW, 2),
        "peak_rps_high": round(peak_high, 2),
        "storage_gb": round(storage_gb, 2),
        "bottleneck": bottleneck,
        "utilization": utilization,
        "steps": steps,
    }


def parse(argv):
    parser = argparse.ArgumentParser(description="Load sizing arithmetic")
    parser.add_argument("--users", type=float, required=True)
    parser.add_argument("--actions", type=float, required=True)
    parser.add_argument("--requests-per-action", type=float, required=True)
    parser.add_argument("--records", type=float, required=True)
    parser.add_argument("--record-kb", type=float, required=True)
    parser.add_argument("--years", type=float, required=True)
    parser.add_argument("--capacity-rps", type=float, default=None)
    parser.add_argument("--bottleneck", choices=BOTTLENECKS, default="unknown")
    return parser.parse_args(argv)


def main(argv):
    args = parse(argv)
    values = [args.users, args.actions, args.requests_per_action, args.records,
              args.record_kb, args.years]
    if min(values) < 0 or (args.capacity_rps is not None and args.capacity_rps <= 0):
        print("error: inputs must not be negative and --capacity-rps must be above 0", file=sys.stderr)
        return 2
    result = estimate(args.users, args.actions, args.requests_per_action, args.records,
                      args.record_kb, args.years, args.capacity_rps, args.bottleneck)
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

r = ns["estimate"](4000, 20, 1, 4000, 2, 3)
assert r["average_rps"] == 0.93, r
assert r["peak_rps_low"] == 1.85, r
assert r["peak_rps_high"] == 4.63, r
assert r["storage_gb"] == 8.76, r
assert {s["action"] for s in r["steps"]} == {"measure"}, r
assert r["utilization"] is None, r


mix = ns["estimate"](4320, 20, 8, 1, 1, 1, capacity_rps=100, bottleneck="cpu")
assert mix["average_rps"] == 8.0, mix
assert mix["utilization"] == 0.4, mix


def actions_of(result):
    return {s["step"]: s["action"] for s in result["steps"]}


cpu = ns["estimate"](2000000, 50, 1, 1, 1, 1, capacity_rps=100, bottleneck="cpu")
assert actions_of(cpu)["sharding"] == "not for this bottleneck", cpu
assert actions_of(cpu)["read replicas"] == "not for this bottleneck", cpu
assert actions_of(cpu)["bigger machine"] == "candidate", cpu
assert cpu["utilization"] == 57.87, cpu

unknown = ns["estimate"](2000000, 50, 1, 1, 1, 1, capacity_rps=100)
assert {s["action"] for s in unknown["steps"]} == {"diagnose"}, unknown

writes = ns["estimate"](2000000, 50, 1, 1, 1, 1, capacity_rps=100, bottleneck="db-writes")
assert actions_of(writes)["sharding"] == "candidate", writes
assert actions_of(writes)["cache with expiry and invalidation"] == "not for this bottleneck", writes

out = io.StringIO()
with contextlib.redirect_stdout(out):
    code = ns["main"](["--users", "4000", "--actions", "20", "--requests-per-action", "1", "--records", "4000", "--record-kb", "2", "--years", "3"])
assert code == 0
assert json.loads(out.getvalue())["storage_gb"] == 8.76

err = io.StringIO()
with contextlib.redirect_stderr(err):
    code = ns["main"](["--users", "-1", "--actions", "1", "--requests-per-action", "1", "--records", "1", "--record-kb", "1", "--years", "1"])
assert code == 2, code

out = io.StringIO()
with contextlib.redirect_stdout(out):
    code = ns["main"](["--users", "2000000", "--actions", "50", "--requests-per-action", "1", "--records", "1", "--record-kb", "1",
                       "--years", "1", "--capacity-rps", "100", "--bottleneck", "cpu"])
assert code == 0
assert actions_of(json.loads(out.getvalue()))["sharding"] == "not for this bottleneck"

with contextlib.redirect_stderr(io.StringIO()):
    code = ns["main"](["--users", "1", "--actions", "1", "--requests-per-action", "1", "--records", "1", "--record-kb", "1",
                       "--years", "1", "--capacity-rps", "0"])
assert code == 2, code

print("load-estimate: all tests pass")
```
