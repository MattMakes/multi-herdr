# Script: range-merge illustration

A teaching example in standard-library Python 3.10+. It is not a tool for the
user's project, and it does not stand in for Hypothesis, proptest or
fast-check. It shows the whole loop on one function:

1. `merge_faulty` overwrites the running end with each new end. Simple
   overlap tests pass, but when a later range lies fully within an earlier
   range, the earlier range loses its tail.
2. `covered` is the coverage oracle: every integer that some range includes. A
   correct merge never changes it.
3. `draw_ranges` builds valid ranges directly over small values, so nested
   and touching ranges are common and no draw is discarded.
4. `search` runs the properties with a fixed seed and `shrink` removes ranges
   until no single range can be removed without losing the failure. The
   endpoints are not shrunk.
5. `PINNED_EXAMPLES` holds the shrunk counterexample, which always runs.
6. `coverage_by_probes` is the large-domain version of the oracle: it checks
   endpoints and the open segments between them instead of every point. On
   real values it probes exact midpoints (`Fraction`), so no midpoint
   overflows or rounds onto an endpoint. With `integers=True` it probes 1
   integer inside each gap that holds one, so it finds no false gap between
   3 and 4.
7. `merge` keeps the larger end and passes coverage, well-formed sorted
   disjoint output (each start at most its end), idempotence and order
   independence.

Ranges are closed: `(10, 18)` covers 10 through 18.

```python
import random
from fractions import Fraction


def merge_faulty(ranges):
    result = []
    for lo, hi in sorted(ranges):
        if not result or lo > result[-1][1]:
            result.append((lo, hi))
            continue
        result[-1] = (result[-1][0], hi)
    return result


def merge(ranges):
    result = []
    for lo, hi in sorted(ranges):
        if not result or lo > result[-1][1]:
            result.append((lo, hi))
            continue
        first, last = result[-1]
        result[-1] = (first, last if last > hi else hi)
    return result


def covered(ranges):
    return {point for lo, hi in ranges for point in range(lo, hi + 1)}


def contains(ranges, value):
    return any(start <= value <= end for start, end in ranges)


def probe_points(*range_lists, integers=False):
    edges = sorted({Fraction(edge) for ranges in range_lists for pair in ranges for edge in pair})
    neighbours = zip(edges, edges[1:])
    if integers:
        middles = [left + 1 for left, right in neighbours if right - left > 1]
    else:
        middles = [(left + right) / 2 for left, right in neighbours]
    return edges + middles


def coverage_by_probes(merge_fn, ranges, integers=False):
    result = merge_fn(ranges)
    return all(
        contains(ranges, point) == contains(result, point)
        for point in probe_points(ranges, result, integers=integers)
    )


def draw_ranges(rng, max_count=6, low=0, high=20, max_width=6):
    drawn = []
    for _ in range(rng.randint(0, max_count)):
        start = rng.randint(low, high)
        drawn.append((start, start + rng.randint(0, max_width)))
    return drawn


def broken_rules(merge_fn, ranges):
    result = merge_fn(ranges)
    broken = []
    if covered(result) != covered(ranges):
        broken.append("coverage")
    if any(lo > hi for lo, hi in result) or any(
        left[1] >= right[0] for left, right in zip(result, result[1:])
    ):
        broken.append("sorted-disjoint")
    if merge_fn(result) != result:
        broken.append("idempotent")
    if merge_fn(list(reversed(ranges))) != result:
        broken.append("order")
    return broken


def shrink(merge_fn, ranges):
    current = list(ranges)
    changed = True
    while changed:
        changed = False
        for index in range(len(current)):
            smaller = current[:index] + current[index + 1:]
            if broken_rules(merge_fn, smaller):
                current = smaller
                changed = True
                break
    return current


def search(merge_fn, seed=0, runs=500):
    rng = random.Random(seed)
    for _ in range(runs):
        ranges = draw_ranges(rng)
        if broken_rules(merge_fn, ranges):
            return shrink(merge_fn, ranges)
    return None


PINNED_EXAMPLES = [[(10, 18), (12, 14)]]


def main():
    for name, merge_fn in (("merge_faulty", merge_faulty), ("merge", merge)):
        found = search(merge_fn)
        pinned = [broken_rules(merge_fn, case) for case in PINNED_EXAMPLES]
        print(name, "search:", found, "pinned:", pinned)


if __name__ == "__main__":
    main()
```

## Test

Run from the folder that holds the skill folder. The command reads this file,
takes the second Python block (the test) and runs it. The test loads the first
block (the script) from the same file. Each block goes to a new temporary folder.

```
python3 -I -c "import os,re,runpy,sys,tempfile;s=open(sys.argv[1]).read();p=os.path.join(tempfile.mkdtemp(),'t.py');open(p,'w').write(re.findall(r'\x60\x60\x60python\n(.*?)\x60\x60\x60',s,re.S)[1]);runpy.run_path(p,run_name='__main__')" property-testing/references/script-range-merge.md
```

```python
import os
import re
import runpy
import sys
import tempfile

fence = "`" * 3
source = open(sys.argv[1], encoding="utf-8").read()
blocks = re.findall(fence + r"python\n(.*?)" + fence, source, re.S)
script_path = os.path.join(tempfile.mkdtemp(), "range_merge.py")
with open(script_path, "w", encoding="utf-8") as handle:
    handle.write(blocks[0])
script = runpy.run_path(script_path, run_name="range_merge")

checks = 0


def check(condition, label):
    global checks
    if not condition:
        print("FAIL:", label)
        sys.exit(1)
    checks += 1


nested = [(10, 18), (12, 14)]
check(script["covered"](nested) == set(range(10, 19)), "input covers 10..18")
check(script["merge_faulty"](nested) == [(10, 14)], "faulty merge ends at 14")
check("coverage" in script["broken_rules"](script["merge_faulty"], nested), "oracle catches nested bug")
check(script["merge"](nested) == [(10, 18)], "correct merge keeps 18")
check(script["broken_rules"](script["merge"], nested) == [], "correct merge passes all rules")
check(script["merge_faulty"]([(1, 5), (3, 8)]) == [(1, 8)], "faulty merge passes simple overlap")

for case in script["PINNED_EXAMPLES"]:
    check(script["broken_rules"](script["merge_faulty"], case) != [], "pinned case fails faulty merge")
    check(script["broken_rules"](script["merge"], case) == [], "pinned case passes correct merge")

for seed in range(20):
    check(script["search"](script["merge"], seed=seed) is None, "correct merge survives seed %d" % seed)

found = script["search"](script["merge_faulty"], seed=0)
check(found is not None, "search finds the faulty merge")
check(len(found) == 2, "shrunk case has 2 ranges")
check(script["search"](script["merge_faulty"], seed=0) == found, "fixed seed repeats the same case")

rng = script["random"].Random(7)
sizes = set()
for _ in range(2000):
    drawn = script["draw_ranges"](rng)
    sizes.add(len(drawn))
    check(all(0 <= start <= end <= 26 for start, end in drawn), "generated ranges are valid and small")
check(0 in sizes, "generator yields empty lists")

check(not script["coverage_by_probes"](script["merge_faulty"], nested), "probe oracle catches nested bug")
check(script["coverage_by_probes"](script["merge"], nested), "probe oracle passes correct merge")
floats = [(0.5, 9.25), (1.0, 2.0)]
check(not script["coverage_by_probes"](script["merge_faulty"], floats), "probe oracle works on floats")
check(script["coverage_by_probes"](script["merge"], floats), "probe oracle passes correct float merge")

after_one = 1.0 + 2.0 ** -52
check(not script["coverage_by_probes"](lambda ranges: [(1.0, after_one)], [(1.0, 1.0), (after_one, after_one)]), "probe oracle sees a gap between adjacent floats")
check(not script["coverage_by_probes"](lambda ranges: [(1e308, 1.7e308)], [(1e308, 1e308), (1.7e308, 1.7e308)]), "probe oracle sees a gap near the float maximum")
touching = [(1, 3), (4, 6)]
check(script["coverage_by_probes"](lambda ranges: [(1, 6)], touching, integers=True), "integer probes find no gap between 3 and 4")
check(not script["coverage_by_probes"](lambda ranges: [(1, 6)], [(1, 3), (5, 6)], integers=True), "integer probes see the missing 4")
check(script["broken_rules"](lambda ranges: [(10, 18), (30, 25)], nested) == ["sorted-disjoint"], "shape rule rejects an inverted output range")

print("ok", checks, "checks")
```
