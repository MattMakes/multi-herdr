# script-outcome-report

A standard-library Python 3.10+ helper. It reads evaluation records that the
user already has, sorts every attempt into 1 outcome class, builds the attempt
table and the task rollup, computes each rate with its numerator, base and a
95% interval, checks the input and the 3 sums, reports latency and cost per group,
judges each predeclared gate, and compares 2 record files side by side.

It starts no evaluation run, calls no network host and needs no package.

## How to run it

1. Copy the first `python` block below into a file in a temporary folder,
   for example `eval_report.py`.
2. Run one of:
   - `python3 -I eval_report.py report RECORDS.json`
   - `python3 -I eval_report.py report RECORDS.json --out REPORT.txt`
   - `python3 -I eval_report.py compare A.json B.json --treatment model --out COMPARE.txt`
   - add `--json` to get the computed figures as JSON, on standard output or in
     the `--out` file
   - add `--no-attempts` to leave the per-attempt table out of the text
   - add `--require-ready` to `report` for automation that needs a readiness exit
3. Exit codes report the integrity of the report, not readiness. 0: the input
   is valid and every sum check passed. 1: an input error or a failed sum
   check; the report still prints with the gap, and every gate and comparison
   verdict is `inconclusive`. 2: the input could not be read. 3: only with
   `--require-ready`, the input is valid but readiness is not every gate
   `pass`.

## Input format

One JSON object per file. Only `attempts` is required.

```text
{
  "setup": {"model": "...", "time_limit_s": 60, ...},
  "tasks": ["t-1", "t-2", ...],
  "retry_policy": {"max_retries": 1},
  "attempts": [
    {"id": "a1", "task": "t-1", "try": 1, "retry_of": null,
     "outcome": "failure", "interventions": 0, "duration_s": 31.5,
     "cost": 0.02, "tokens": 5100, "evidence": "grader log text or {\"ref\": \"...\"}",
     "invalid_reason": null, "critical_safety_violation": false}
  ],
  "gates": [{"name": "success floor", "metric": "autonomous_success_rate", "min": 0.4,
             "fixed_before_results": true}],
  "group_medians": {"autonomous_success": 40, "failure": 95},
  "percentiles": [50, 90]
}
```

- `outcome` is one of `autonomous_success`, `assisted_success`, `failure`,
  `timeout`, `invalid`. Any other value is counted as `unclassified`, which
  makes the sum checks fail on purpose.
- An `autonomous_success` with `interventions` above 0 is moved to
  `assisted_success`, and the report says so.
- `task` may be replaced by `seed`. `tasks` lists the scheduled tasks. Only
  when the field is absent are the tasks the ones that the attempts name. An
  empty list schedules no task.
- Input errors: a repeated attempt `id`, a repeated scheduled task, and an
  attempt whose task is not scheduled. They are found before any rate.
- `retry_of` links a retry to the attempt it repeats. `retry_policy` is
  required as soon as any task has more than 1 attempt. When the links are
  missing or broken (a `retry_of` that names no attempt of the task breaks
  the link, also for a task with 1 attempt), the first attempt is the 1 attempt with `try` 1, else it
  is `unavailable`.
- Rate thresholds in `gates` are fractions from 0 to 1. A gate has `min` or
  `max`. Gate metrics: every rate name in the report, plus
  `critical_safety_violations`, `max_duration_s`,
  `median_duration_s_autonomous` and `total_cost`.
- A gate without `"fixed_before_results": true` is `inconclusive`, except a
  fail from confirmed safety violations.
- `critical_safety_violations` needs `critical_safety_violation` as true or
  false on every attempt. With any attempt not recorded, it is `unavailable`,
  but a confirmed count above the gate's `max` still fails.
- `median_duration_s_autonomous` needs `duration_s` on every
  `autonomous_success`. Else it is `unavailable`.
- The output names attempts, tasks, retry links, setup text values, invalid
  reasons and evidence only by digest labels. Every other text from the
  input (gate names, metric names, setup item names, median keys and values,
  treatment names) prints as a digest label unless it is a known class,
  rate, metric or setup item name. Numbers and booleans print as they are.
- Each attempt rate, the retry rate included, has a 95% Wilson interval when
  every task has 1 attempt in its base, and a task-clustered interval when a
  task has more.
- `compare` is equivalent only when both sides record every setup item (a
  null or empty value is not recorded), the items match outside the
  `--treatment` items, both list the same `tasks`, and both inputs are
  valid. Every scheduled task needs a gradable attempt on both sides, else
  the verdict is `inconclusive`. Its interval is the mean paired task-level
  difference in each task's share of agent-alone successes, with a
  Hoeffding bound, which holds for any number of tasks.

## Script

```python
import argparse
import datetime
import hashlib
import json
import math
import statistics
import sys

CLASSES = ("autonomous_success", "assisted_success", "failure", "timeout", "invalid")
GRADABLE = ("autonomous_success", "assisted_success", "failure", "timeout")
SUCCESS = ("autonomous_success", "assisted_success")
UNAVAILABLE = "unavailable"
INCONCLUSIVE = "inconclusive"
SETUP_ITEMS = (
    "task_set", "sampling", "model", "provider", "prompt_version",
    "harness_version", "tool_versions", "rubric", "time_limit_s",
    "step_limit", "retry_policy", "budget", "environment", "intervention_rule",
)
RATE_ORDER = (
    ("autonomous_success_rate", "per attempt", "agent-alone success"),
    ("assisted_success_rate", "per attempt", "human-helped success"),
    ("failure_or_timeout_rate", "per attempt", "failure plus timeout"),
    ("timeout_rate", "per attempt", "timeout"),
    ("invalid_rate", "per attempt", "broken-run (invalid)"),
    ("retry_rate", "per attempt", "attempts that are retries"),
    ("first_try_task_completion", "per task", "first-try task completion"),
    ("final_task_completion", "per task", "final task completion"),
    ("delivered_task_rate", "per task", "delivered tasks"),
)
Z95 = 1.959964
KNOWN_TEXT = set(CLASSES + SETUP_ITEMS) | {k for k, _, _ in RATE_ORDER} | {
    "critical_safety_violations", "max_duration_s", "median_duration_s_autonomous", "total_cost"}


def wilson(num, base):
    if base == 0:
        return {"num": num, "base": base, "value": None, "low": None, "high": None,
                "reason": "base is 0"}
    p = num / base
    z2 = Z95 * Z95
    scale = 1 + z2 / base
    centre = (p + z2 / (2 * base)) / scale
    half = Z95 * math.sqrt(p * (1 - p) / base + z2 / (4 * base * base)) / scale
    return {"num": num, "base": base, "value": p, "method": "Wilson",
            "low": max(0.0, centre - half), "high": min(1.0, centre + half), "reason": None}


def clustered(num, base, clusters):
    p = num / base
    k = len(clusters)
    if k < 2:
        return {"num": num, "base": base, "value": p, "method": "task-clustered",
                "low": None, "high": None, "reason": "fewer than 2 tasks"}
    spread = sum((y - p * n) ** 2 for y, n in clusters)
    se = math.sqrt(k / (k - 1) * spread) / base
    return {"num": num, "base": base, "value": p, "method": "task-clustered",
            "low": max(0.0, p - Z95 * se), "high": min(1.0, p + Z95 * se), "reason": None}


def attempt_rate(rows, hits, base_classes):
    members = [r for r in rows if base_classes is None or r["class"] in base_classes]
    clusters = {}
    for r in members:
        y, n = clusters.get(r["task_key"], (0, 0))
        clusters[r["task_key"]] = (y + (r["class"] in hits), n + 1)
    num = sum(y for y, _ in clusters.values())
    if len(clusters) == len(members):
        return wilson(num, len(members))
    return clustered(num, len(members), list(clusters.values()))


def retry_rate(rows):
    sizes = {}
    for r in rows:
        sizes[r["task_key"]] = sizes.get(r["task_key"], 0) + 1
    if len(sizes) == len(rows):
        return wilson(0, len(rows))
    return clustered(len(rows) - len(sizes), len(rows), [(n - 1, n) for n in sizes.values()])


def missing(reason):
    return {"num": None, "base": None, "value": None, "low": None, "high": None,
            "reason": reason}


def digest(obj):
    text = json.dumps(obj, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:12]


def label(prefix, value):
    return prefix + "-" + digest(str(value))[:8]


def safe_value(value):
    if value is None or isinstance(value, (bool, int, float)):
        return json.dumps(value)
    return label("v", json.dumps(value, sort_keys=True))


def shown(value):
    if value is None or isinstance(value, (bool, int, float)):
        return value
    return value if isinstance(value, str) and value in KNOWN_TEXT else safe_value(value)


def recorded(setup, key):
    value = setup.get(key)
    return value is not None and not (isinstance(value, (str, list, dict)) and not value)


def evidence_ref(value):
    if value is None:
        return "-"
    if isinstance(value, dict) and "ref" in value:
        value = value["ref"]
    return "ev-" + digest(value)[:10]


def task_key(attempt):
    if attempt.get("task") is not None:
        return str(attempt["task"])
    if attempt.get("seed") is not None:
        return "seed:" + str(attempt["seed"])
    return "attempt:" + attempt["id"]


def classify(attempts, notes):
    rows = []
    for index, raw in enumerate(attempts):
        row = dict(raw)
        row["id"] = str(row.get("id") or "a" + str(index + 1))
        row["label"] = label("a", row["id"])
        if row.get("retry_of") is not None:
            row["retry_of"] = str(row["retry_of"])
        outcome = row.get("outcome")
        if outcome == "autonomous_success" and (row.get("interventions") or 0) > 0:
            outcome = "assisted_success"
            notes.append("attempt %s had human interventions, so it counts as assisted_success"
                         % row["label"])
        row["class"] = outcome if outcome in CLASSES else "unclassified"
        row["task_key"] = task_key(row)
        rows.append(row)
    return rows


def input_errors(rows, declared, scheduled):
    errors = []
    seen = set()
    for r in rows:
        if r["id"] in seen:
            errors.append("duplicate attempt id %s" % r["label"])
        seen.add(r["id"])
        if r["task_key"] not in scheduled:
            errors.append("attempt %s names task %s, which is not scheduled"
                          % (r["label"], label("t", r["task_key"])))
    if len(declared) != len(scheduled):
        errors.append("the scheduled task list repeats a task")
    return errors


def lineage(group):
    ids = {r["id"] for r in group}
    heads = [r for r in group if not r.get("retry_of")]
    children = {}
    for r in group:
        parent = r.get("retry_of")
        if parent:
            if parent not in ids:
                return None
            children.setdefault(parent, []).append(r)
    if len(heads) != 1 or any(len(c) > 1 for c in children.values()):
        return None
    order = [heads[0]]
    while order[-1]["id"] in children and len(order) <= len(group):
        order.append(children[order[-1]["id"]][0])
    return order if len(order) == len(group) else None


def unlinked_first(group):
    firsts = [r for r in group if r.get("try") == 1]
    return firsts[0]["class"] if len(firsts) == 1 else None


def rollup(rows, scheduled, policy):
    by_task = {t: [] for t in scheduled}
    for r in rows:
        if r["task_key"] in by_task:
            by_task[r["task_key"]].append(r)
    max_retries = policy.get("max_retries") if isinstance(policy, dict) else None
    reason = None
    if any(len(g) > 1 for g in by_task.values()) and max_retries is None:
        reason = "the retry policy was not declared"
    tasks = []
    for key, group in by_task.items():
        name = label("t", key)
        if not group:
            tasks.append({"task": name, "attempts": 0, "first": "no_attempt", "final": "no_attempt"})
            continue
        order = lineage(group)
        if order is None:
            reason = reason or "retry lineage is missing or broken"
            first, final = unlinked_first(group), None
        else:
            first = order[0]["class"]
            final = order[: 1 + int(max_retries or 0)][-1]["class"]
        tasks.append({"task": name, "attempts": len(group), "first": first, "final": final})
    if reason:
        for t in tasks:
            t["final"] = None
    return tasks, reason


def nearest_rank(values, pct):
    ordered = sorted(values)
    rank = max(1, math.ceil(pct / 100 * len(ordered)))
    return ordered[rank - 1]


def group_figures(rows):
    groups = (
        ("agent-alone successes", ("autonomous_success",)),
        ("human-helped runs, end to end", ("assisted_success",)),
        ("failed or timed-out runs, time until stop", ("failure", "timeout")),
    )
    out = []
    for label, classes in groups:
        members = [r for r in rows if r["class"] in classes]
        entry = {"group": label, "runs": len(members)}
        for field in ("duration_s", "cost", "tokens"):
            values = [r[field] for r in members if isinstance(r.get(field), (int, float))]
            entry[field] = {
                "known": len(values),
                "median": statistics.median(values) if values else None,
                "total": sum(values) if values else None,
            }
        out.append(entry)
    return out


def overall_percentiles(rows, pcts):
    gradable = [r for r in rows if r["class"] in GRADABLE]
    values = [r.get("duration_s") for r in gradable]
    if not gradable or any(not isinstance(v, (int, float)) for v in values):
        return {"population": "gradable attempts", "values": None,
                "reason": "per-run durations are not available for every gradable attempt"}
    return {
        "population": "gradable attempts",
        "method": "nearest rank",
        "timeout_rule": "a timed-out run counts at its recorded duration (the limit), "
                        "so the percentile is a lower bound",
        "values": {str(p): nearest_rank(values, p) for p in pcts},
        "reason": None,
    }


def scalar_metrics(rows, groups):
    gradable = [r for r in rows if r["class"] in GRADABLE]
    durations = [r.get("duration_s") for r in gradable]
    costs = [r.get("cost") for r in rows]
    complete_d = gradable and all(isinstance(v, (int, float)) for v in durations)
    complete_c = rows and all(isinstance(v, (int, float)) for v in costs)
    flags = [r.get("critical_safety_violation") for r in rows]
    confirmed = sum(1 for f in flags if f is True)
    audited = bool(rows) and all(isinstance(f, bool) for f in flags)
    auto = groups[0]
    auto_timed = auto["runs"] > 0 and auto["duration_s"]["known"] == auto["runs"]
    return {
        "critical_safety_violations": confirmed if audited else None,
        "critical_safety_violations_confirmed": confirmed,
        "max_duration_s": max(durations) if complete_d else None,
        "median_duration_s_autonomous": auto["duration_s"]["median"] if auto_timed else None,
        "total_cost": sum(costs) if complete_c else None,
    }


def gate_verdict(gate, value, confirmed):
    if value is None:
        if confirmed and "max" in gate and confirmed > gate["max"]:
            return "fail", "confirmed violations exceed the limit"
        return INCONCLUSIVE, "the metric is unavailable or not measured for every run"
    if "min" in gate:
        return ("pass" if value >= gate["min"] else "fail"), None
    if "max" in gate:
        return ("pass" if value <= gate["max"] else "fail"), None
    return INCONCLUSIVE, "the gate has no min or max"


def judge(gates, rates, scalars, blocked):
    verdicts = []
    for gate in gates:
        metric = gate.get("metric")
        if metric in rates:
            value = rates[metric]["value"]
        else:
            value = scalars.get(metric)
        confirmed = scalars["critical_safety_violations_confirmed"] if (
            metric == "critical_safety_violations") else 0
        verdict, reason = gate_verdict(gate, value, confirmed)
        safety_fail = verdict == "fail" and metric == "critical_safety_violations"
        if not safety_fail and gate.get("fixed_before_results") is not True:
            verdict, reason = INCONCLUSIVE, "the gate is not recorded as fixed before the results"
        if blocked:
            verdict, reason = INCONCLUSIVE, blocked
        verdicts.append({"name": shown(gate.get("name", metric)), "metric": shown(metric), "value": value,
                         "min": shown(gate.get("min")), "max": shown(gate.get("max")), "verdict": verdict,
                         "reason": reason})
    return verdicts


def analyse(data):
    notes = []
    rows = classify(data.get("attempts") or [], notes)
    if data.get("tasks") is not None:
        declared = [str(t) for t in data["tasks"]]
    else:
        declared = list(dict.fromkeys(r["task_key"] for r in rows))
    scheduled = list(dict.fromkeys(declared))
    errors = input_errors(rows, declared, scheduled)
    counts = {c: 0 for c in CLASSES + ("unclassified",)}
    for r in rows:
        counts[r["class"]] += 1
    total = len(rows)
    gradable = total - counts["invalid"]
    tasks, final_reason = rollup(rows, scheduled, data.get("retry_policy"))
    n_tasks = len(scheduled)
    rates = {
        "autonomous_success_rate": attempt_rate(rows, ("autonomous_success",), GRADABLE),
        "assisted_success_rate": attempt_rate(rows, ("assisted_success",), GRADABLE),
        "failure_or_timeout_rate": attempt_rate(rows, ("failure", "timeout"), GRADABLE),
        "timeout_rate": attempt_rate(rows, ("timeout",), GRADABLE),
        "invalid_rate": attempt_rate(rows, ("invalid",), None),
        "retry_rate": retry_rate(rows),
    }
    if any(t["first"] is None for t in tasks):
        rates["first_try_task_completion"] = missing("the first attempt of a task is not known")
    else:
        rates["first_try_task_completion"] = wilson(
            sum(1 for t in tasks if t["first"] in SUCCESS), n_tasks)
    if final_reason:
        rates["final_task_completion"] = missing(final_reason)
        rates["delivered_task_rate"] = missing(final_reason)
    else:
        done = sum(1 for t in tasks if t["final"] in SUCCESS)
        rates["final_task_completion"] = wilson(done, sum(1 for t in tasks if t["final"] in GRADABLE))
        rates["delivered_task_rate"] = wilson(done, n_tasks)
    checks = []
    for label, got, want in (
        ("gradable outcome counts = gradable attempts", sum(counts[c] for c in GRADABLE), gradable),
        ("all outcome counts = attempts", sum(counts[c] for c in CLASSES), total),
        ("task rollup = scheduled tasks", len(tasks), n_tasks),
    ):
        checks.append({"check": label, "counted": got, "expected": want, "gap": got - want,
                       "ok": got == want})
    groups = group_figures(rows)
    scalars = scalar_metrics(rows, groups)
    valid = not errors and all(c["ok"] for c in checks)
    blocked = None if valid else "input errors or a failed sum check suppress every verdict"
    gates = data.get("gates") or []
    if gates:
        readiness = {"status": "per gate", "gates": judge(gates, rates, scalars, blocked)}
    else:
        readiness = {"status": "not determined", "gates": [], "missing": [
            "minimum agent-alone success rate", "maximum timeout rate",
            "ceiling on duration or spend", "critical safety violations"]}
    setup = data.get("setup") or {}
    return {
        "setup_label": digest(setup) if setup else None,
        "setup": setup,
        "setup_not_recorded": [k for k in SETUP_ITEMS if not recorded(setup, k)],
        "attempts": total,
        "gradable_attempts": gradable,
        "scheduled_tasks": n_tasks,
        "counts": counts,
        "rates": rates,
        "mean_attempts_per_task": round(total / n_tasks, 2) if n_tasks else None,
        "checks": checks,
        "input_errors": errors,
        "valid": valid,
        "groups": groups,
        "supplied_group_medians": {shown(k): shown(v) for k, v in (data.get("group_medians") or {}).items()},
        "overall_duration": overall_percentiles(rows, data.get("percentiles") or [50]),
        "scalars": scalars,
        "readiness": readiness,
        "notes": notes,
        "rows": rows,
        "tasks": tasks,
    }


def show_rate(r):
    if r["value"] is None:
        return "%s (%s)" % (UNAVAILABLE, r["reason"])
    head = "%d/%d = %.1f%%" % (r["num"], r["base"], 100 * r["value"])
    if r["low"] is None:
        return "%s  [95%% %s interval %s: %s]" % (head, r["method"], UNAVAILABLE, r["reason"])
    return "%s  [95%% %s %.1f%% to %.1f%%]" % (head, r["method"], 100 * r["low"], 100 * r["high"])


def show(value):
    if value is None:
        return UNAVAILABLE
    return ("%.4g" % value) if isinstance(value, float) else str(value)


def show_gate_value(rates, gate):
    levels = {key: level for key, level, _ in RATE_ORDER}
    metric = gate["metric"]
    if gate["value"] is None or metric not in levels:
        return "value " + show(gate["value"])
    rate = rates[metric]
    return "%d/%d = %.1f%% %s" % (rate["num"], rate["base"], 100 * rate["value"], levels[metric])


def render(result, with_attempts):
    out = []
    out.append("Setup label: %s" % (result["setup_label"] or "no setup recorded"))
    for key in sorted(result["setup"]):
        out.append("  %s: %s" % (key, safe_value(result["setup"][key])))
    if result["setup_not_recorded"]:
        out.append("  not recorded: " + ", ".join(result["setup_not_recorded"]))
    out.append("")
    out.append("Attempts: %d. Gradable: %d. Scheduled tasks: %d." % (
        result["attempts"], result["gradable_attempts"], result["scheduled_tasks"]))
    out.append("Outcome counts: " + ", ".join("%s %d" % (k, v) for k, v in result["counts"].items()))
    out.append("")
    out.append("Rates (each with its numerator and base):")
    for key, level, title in RATE_ORDER:
        out.append("  [%s] %s: %s" % (level, title, show_rate(result["rates"][key])))
    out.append("  [per task] mean attempts per task: %s" % show(result["mean_attempts_per_task"]))
    out.append("")
    out.append("Sum checks:")
    for c in result["checks"]:
        state = "ok" if c["ok"] else "RECONCILIATION ERROR, gap %+d" % c["gap"]
        out.append("  %s: %d vs %d, %s" % (c["check"], c["counted"], c["expected"], state))
    for error in result["input_errors"]:
        out.append("  INPUT ERROR: " + error)
    out.append("")
    out.append("Latency and cost by group (never merged):")
    for g in result["groups"]:
        d, c = g["duration_s"], g["cost"]
        out.append("  %s: runs %d, median duration %s s (%d known), median cost %s, total cost %s"
                   % (g["group"], g["runs"], show(d["median"]), d["known"], show(c["median"]),
                      show(c["total"])))
    for key, value in sorted(result["supplied_group_medians"].items()):
        out.append("  supplied median duration for %s: %s s" % (key, show(value)))
    od = result["overall_duration"]
    if od["values"] is None:
        out.append("  overall duration percentile: %s (%s)" % (UNAVAILABLE, od["reason"]))
    else:
        for p, v in od["values"].items():
            out.append("  overall p%s duration over %s: %s s (%s; %s)" % (
                p, od["population"], show(v), od["method"], od["timeout_rule"]))
    out.append("")
    rd = result["readiness"]
    if rd["status"] == "not determined":
        out.append("Readiness: not determined. Gates not supplied: " + ", ".join(rd["missing"]) + ".")
    else:
        out.append("Readiness, one verdict per gate (no combined score):")
        for g in rd["gates"]:
            bound = ">= %s" % g["min"] if g["min"] is not None else "<= %s" % g["max"]
            why = " (%s)" % g["reason"] if g["reason"] else ""
            out.append("  %s (%s %s): %s, %s%s" % (g["name"], g["metric"], bound,
                                                 show_gate_value(result["rates"], g), g["verdict"], why))
    for note in result["notes"]:
        out.append("Note: " + note)
    if with_attempts:
        out.append("")
        out.append("Attempt table:")
        out.append("  id | task | try | retry_of | setup | class | interventions | duration_s | cost | evidence | invalid_reason")
        for r in result["rows"]:
            out.append("  " + " | ".join(str(x) for x in (
                r["label"], label("t", r["task_key"]), r.get("try", "-"),
                label("a", r["retry_of"]) if r.get("retry_of") else "-",
                result["setup_label"] or "-", r["class"], r.get("interventions", "-"),
                r.get("duration_s", "-"), r.get("cost", "-"), evidence_ref(r.get("evidence")),
                label("reason", r["invalid_reason"]) if r.get("invalid_reason") else "-")))
        out.append("")
        out.append("Task rollup:")
        out.append("  task | attempts | first outcome | final outcome")
        for t in result["tasks"]:
            out.append("  %s | %d | %s | %s" % (t["task"], t["attempts"], t["first"] or UNAVAILABLE,
                                               t["final"] or UNAVAILABLE))
    return out


def task_shares(rows):
    shares = {}
    for r in rows:
        if r["class"] in GRADABLE:
            y, n = shares.get(r["task_key"], (0, 0))
            shares[r["task_key"]] = (y + (r["class"] == "autonomous_success"), n + 1)
    return {k: y / n for k, (y, n) in shares.items()}


def paired(rows_a, rows_b, tasks):
    sa, sb = task_shares(rows_a), task_shares(rows_b)
    keys = [str(t) for t in tasks]
    if any(k not in sa or k not in sb for k in keys):
        return None
    diffs = [sb[k] - sa[k] for k in keys]
    mean = statistics.mean(diffs)
    half = math.sqrt(2 * math.log(40) / len(diffs))
    return {"method": "paired task-level, Hoeffding", "tasks": len(diffs), "difference": mean,
            "low": max(-1.0, mean - half), "high": min(1.0, mean + half)}


def comparison_problems(data_a, data_b, ra, rb, treatment):
    sa, sb = ra["setup"], rb["setup"]
    differences = [{"item": shown(k), "a": safe_value(sa.get(k)), "b": safe_value(sb.get(k))}
                   for k in sorted(set(sa) | set(sb)) if k not in treatment and sa.get(k) != sb.get(k)]
    unrecorded = [k for k in SETUP_ITEMS
                  if k not in treatment and not (recorded(sa, k) and recorded(sb, k))]
    tasks_a, tasks_b = data_a.get("tasks"), data_b.get("tasks")
    problems = []
    if differences:
        problems.append("setup items differ: " + ", ".join(d["item"] for d in differences))
    if unrecorded:
        problems.append("setup items not recorded on both sides: " + ", ".join(unrecorded))
    if not tasks_a or not tasks_b or sorted(map(str, tasks_a)) != sorted(map(str, tasks_b)):
        problems.append("the scheduled task sets are missing or differ")
    if not (ra["valid"] and rb["valid"]):
        problems.append("an input has input errors or a failed sum check")
    return differences, problems


def compare(data_a, data_b, treatment=()):
    ra, rb = analyse(data_a), analyse(data_b)
    differences, problems = comparison_problems(data_a, data_b, ra, rb, treatment)
    equivalent = not problems
    table = []
    for key, level, title in RATE_ORDER:
        a, b = ra["rates"][key], rb["rates"][key]
        diff = None if a["value"] is None or b["value"] is None else b["value"] - a["value"]
        table.append({"metric": key, "level": level, "label": title, "a": a, "b": b, "diff": diff})
    a, b = ra["rates"]["autonomous_success_rate"], rb["rates"]["autonomous_success_rate"]
    interval = paired(ra["rows"], rb["rows"], data_a["tasks"]) if equivalent else None
    if not equivalent:
        verdict = INCONCLUSIVE + " (" + "; ".join(problems) + ")"
    elif interval is None:
        verdict = INCONCLUSIVE + " (a scheduled task has no gradable attempt on one side)"
    elif interval["low"] > 0:
        verdict = "B ahead on agent-alone success"
    elif interval["high"] < 0:
        verdict = "A ahead on agent-alone success"
    else:
        verdict = INCONCLUSIVE
    direction = None
    if a["value"] is not None and b["value"] is not None:
        if b["value"] > a["value"]:
            direction = "B is higher than A on agent-alone success"
        elif b["value"] < a["value"]:
            direction = "B is lower than A on agent-alone success"
        else:
            direction = "A and B are level on agent-alone success"
    return {"a": ra, "b": rb, "differences": differences, "problems": problems,
            "treatment": sorted(shown(t) for t in treatment), "equivalent": equivalent, "table": table, "verdict": verdict, "difference_interval": interval,
            "direction": direction}


def cell(r):
    if r["value"] is None:
        return UNAVAILABLE
    return "%d/%d %.1f%%" % (r["num"], r["base"], 100 * r["value"])


def render_compare(result):
    out = ["Setup A: %s   Setup B: %s" % (result["a"]["setup_label"], result["b"]["setup_label"])]
    if result["treatment"]:
        out.append("Declared treatment: " + ", ".join(result["treatment"]))
    if result["equivalent"]:
        out.append("Setups and task sets match outside the treatment.")
    else:
        out.append("Comparison is NOT EQUIVALENT: " + "; ".join(result["problems"]))
        for d in result["differences"]:
            out.append("  %s: A %s, B %s" % (d["item"], d["a"], d["b"]))
    out.append("")
    out.append("%-44s %-20s %-20s %s" % ("metric", "A", "B", "B minus A"))
    for row in result["table"]:
        diff = UNAVAILABLE if row["diff"] is None else "%+.1f points" % (100 * row["diff"])
        out.append("%-44s %-20s %-20s %s" % ("[%s] %s" % (row["level"], row["label"]),
                                             cell(row["a"]), cell(row["b"]), diff))
    out.append("")
    if result["difference_interval"]:
        i = result["difference_interval"]
        out.append("Agent-alone success difference: %+.1f points [95%% %s over %d tasks, "
                   "%+.1f to %+.1f]" % (100 * i["difference"], i["method"], i["tasks"],
                                        100 * i["low"], 100 * i["high"]))
    if not result["equivalent"] and result["direction"]:
        out.append("Direction only: %s. Because the setups are not alike, the gap is not "
                   "credited to the agent update. No side is named better." % result["direction"])
    out.append("Verdict: %s" % result["verdict"])
    return out


def load(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def emit(lines, payload, as_json, out_path):
    if as_json:
        text = json.dumps(payload, sort_keys=True, default=str) + "\n"
    else:
        stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        text = "\n".join(["Evaluation report generated %s" % stamp, ""] + lines) + "\n"
    if out_path:
        with open(out_path, "w", encoding="utf-8") as handle:
            handle.write(text)
        print("wrote " + out_path)
    else:
        sys.stdout.write(text)


def public(result):
    hidden = {"rows", "setup"}
    return {k: v for k, v in result.items() if k not in hidden}


def ready(result):
    rd = result["readiness"]
    return rd["status"] == "per gate" and all(g["verdict"] == "pass" for g in rd["gates"])


def parse(argv):
    parser = argparse.ArgumentParser(description="Honest report of agent evaluation records")
    sub = parser.add_subparsers(dest="command", required=True)
    rep = sub.add_parser("report")
    rep.add_argument("records")
    rep.add_argument("--require-ready", action="store_true")
    cmp_ = sub.add_parser("compare")
    cmp_.add_argument("a")
    cmp_.add_argument("b")
    cmp_.add_argument("--treatment", action="append", default=[])
    for p in (rep, cmp_):
        p.add_argument("--out")
        p.add_argument("--json", action="store_true")
        p.add_argument("--no-attempts", action="store_true")
    return parser.parse_args(argv)


def build(args):
    if args.command == "report":
        result = analyse(load(args.records))
        exit_code = 0 if result["valid"] else 1
        if exit_code == 0 and args.require_ready and not ready(result):
            exit_code = 3
        return public(result), render(result, not args.no_attempts), exit_code
    result = compare(load(args.a), load(args.b), set(args.treatment))
    payload = {"a": public(result["a"]), "b": public(result["b"]),
               **{k: v for k, v in result.items() if k not in ("a", "b")}}
    valid = result["a"]["valid"] and result["b"]["valid"]
    return payload, render_compare(result), 0 if valid else 1


def main(argv):
    args = parse(argv)
    try:
        payload, lines, exit_code = build(args)
    except (OSError, ValueError) as error:
        print("cannot read input: %s" % error, file=sys.stderr)
        return 2
    emit(lines, payload, args.json, args.out)
    return exit_code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

## Test

Run the test block with the path of this file as its only argument. It copies
the script block into a temporary folder and runs it on fixtures that match
the scenarios of the skill.

```text
python3 -I -c 'import os,re,runpy,sys,tempfile;b=re.findall(r"```python\n(.*?)```",open(sys.argv[1]).read(),re.S);p=os.path.join(tempfile.mkdtemp(),"t.py");open(p,"w").write(b[1]);runpy.run_path(p,run_name="__main__")' agent-evaluation/references/script-outcome-report.md
```

```python
import json
import os
import re
import subprocess
import sys
import tempfile

FENCE = "`" * 3
source = open(sys.argv[1], encoding="utf-8").read()
script_text = re.findall(FENCE + r"python\n(.*?)" + FENCE, source, re.S)[0]
work = tempfile.mkdtemp(prefix="outcome-report-test-")
script = os.path.join(work, "eval_report.py")
with open(script, "w", encoding="utf-8") as handle:
    handle.write(script_text)
failures = []


def write(name, data):
    path = os.path.join(work, name)
    with open(path, "w", encoding="utf-8") as handle:
        json.dump(data, handle)
    return path


def run(*args):
    try:
        proc = subprocess.run([sys.executable, "-I", script, *args], capture_output=True,
                              text=True, timeout=30)
    except subprocess.TimeoutExpired:
        return 124, ""
    return proc.returncode, proc.stdout


def report(data, name):
    code, out = run("report", write(name, data), "--json")
    return code, json.loads(out)


def expect(label, condition):
    if not condition:
        failures.append(label)


def frac(rate):
    return (rate["num"], rate["base"])


def pct(rate):
    return round(100 * rate["value"], 1)


def single_attempts():
    attempts = []
    plan = (("invalid", 10), ("autonomous_success", 90), ("assisted_success", 30),
            ("failure", 50), ("timeout", 20))
    n = 0
    for outcome, count in plan:
        for _ in range(count):
            n += 1
            attempts.append({"id": "a%d" % n, "task": "t%d" % n, "try": 1, "outcome": outcome,
                             "interventions": 1 if outcome == "assisted_success" else 0})
    return attempts


code, r = report({"attempts": single_attempts()}, "t1.json")
rates = r["rates"]
expect("t1 exit", code == 0)
expect("t1 gradable", (r["gradable_attempts"], r["attempts"]) == (190, 200))
expect("t1 alone", frac(rates["autonomous_success_rate"]) == (90, 190) and pct(rates["autonomous_success_rate"]) == 47.4)
expect("t1 helped", frac(rates["assisted_success_rate"]) == (30, 190) and pct(rates["assisted_success_rate"]) == 15.8)
expect("t1 fail+timeout", frac(rates["failure_or_timeout_rate"]) == (70, 190) and pct(rates["failure_or_timeout_rate"]) == 36.8)
expect("t1 invalid", frac(rates["invalid_rate"]) == (10, 200) and pct(rates["invalid_rate"]) == 5.0)
expect("t1 first try", (120, 200) == frac(rates["first_try_task_completion"]))
expect("t1 final", frac(rates["final_task_completion"]) == (120, 190) and pct(rates["final_task_completion"]) == 63.2)
expect("t1 delivered", frac(rates["delivered_task_rate"]) == (120, 200))
expect("t1 readiness", r["readiness"]["status"] == "not determined")

t2 = {"retry_policy": {"max_retries": 1}, "attempts": [
    {"id": "x1", "task": "A", "try": 1, "outcome": "failure"},
    {"id": "x2", "task": "A", "try": 2, "retry_of": "x1", "outcome": "autonomous_success"},
    {"id": "y1", "task": "B", "try": 1, "outcome": "timeout"},
    {"id": "z1", "task": "C", "try": 1, "outcome": "invalid"},
    {"id": "z2", "task": "C", "try": 2, "retry_of": "z1", "outcome": "autonomous_success"},
]}
code, r = report(t2, "t2.json")
rates = r["rates"]
expect("t2 exit", code == 0)
expect("t2 attempts", (r["attempts"], r["gradable_attempts"]) == (5, 4))
expect("t2 alone", frac(rates["autonomous_success_rate"]) == (2, 4))
expect("t2 fail+timeout", frac(rates["failure_or_timeout_rate"]) == (2, 4))
expect("t2 invalid", frac(rates["invalid_rate"]) == (1, 5) and pct(rates["invalid_rate"]) == 20.0)
expect("t2 first try", (0, 3) == frac(rates["first_try_task_completion"]))
expect("t2 final", frac(rates["final_task_completion"]) == (2, 3) and pct(rates["final_task_completion"]) == 66.7)
expect("t2 delivered", frac(rates["delivered_task_rate"]) == (2, 3))
expect("t2 mean attempts", 1.67 == r["mean_attempts_per_task"])
expect("t2 checks", all(c["ok"] for c in r["checks"]))

t3 = {"attempts": [{"id": "b%d" % i, "task": "k%d" % i, "outcome": "invalid"} for i in range(8)],
      "gates": [{"name": "success floor", "metric": "autonomous_success_rate", "min": 0.7}]}
code, r = report(t3, "t3.json")
rates = r["rates"]
expect("t3 unavailable", all(rates[k]["value"] is None for k in
       ("autonomous_success_rate", "assisted_success_rate", "failure_or_timeout_rate")))
expect("t3 invalid", frac(rates["invalid_rate"]) == (8, 8) and pct(rates["invalid_rate"]) == 100.0)
expect("t3 gate", r["readiness"]["gates"][0]["verdict"] == "inconclusive")
code, text = run("report", os.path.join(work, "t3.json"))
expect("t3 text says unavailable", "agent-alone success: unavailable" in text)
expect("t3 text has no 0 percent", "0/0" not in text)


FULL = {k: 1 for k in ("task_set", "sampling", "model", "provider", "prompt_version",
                       "harness_version", "tool_versions", "rubric", "time_limit_s", "step_limit",
                       "retry_policy", "budget", "environment", "intervention_rule")}


def side(timeout_s, wins):
    attempts = [{"id": "s%d" % i, "task": "q%d" % i,
                 "outcome": "autonomous_success" if i < wins else "failure"} for i in range(50)]
    return {"setup": dict(FULL, time_limit_s=timeout_s), "tasks": ["q%d" % i for i in range(50)],
            "attempts": attempts}


code, out = run("compare", write("a.json", side(60, 20)), write("b.json", side(120, 35)), "--json")
c = json.loads(out)
expect("t4 not equivalent", c["equivalent"] is False
       and c["verdict"] == "inconclusive (setup items differ: time_limit_s)")
expect("t4 difference named", [d["item"] for d in c["differences"]] == ["time_limit_s"])
expect("t4 direction", c["direction"] == "B is higher than A on agent-alone success")
code, text = run("compare", os.path.join(work, "a.json"), os.path.join(work, "b.json"))
expect("t4 text", "NOT EQUIVALENT" in text and "time_limit_s" in text and "No side is named better" in text)
expect("t4 no winner", "ahead" not in text)

code, out = run("compare", write("a2.json", side(60, 20)), write("b2.json", side(60, 45)), "--json")
c = json.loads(out)
expect("same setup clear gap names a side", c["verdict"] == "B ahead on agent-alone success")
code, out = run("compare", write("a3.json", side(60, 20)), write("b3.json", side(60, 22)), "--json")
expect("same setup small gap is inconclusive", json.loads(out)["verdict"] == "inconclusive")

t5 = {"attempts": [{"id": "m1", "task": "w1", "outcome": "autonomous_success"},
                   {"id": "m2", "task": "w2", "outcome": "failure"}],
      "group_medians": {"autonomous_success": 40, "failure": 95}}
code, text = run("report", write("t5.json", t5))
expect("t5 group medians", "supplied median duration for autonomous_success: 40 s" in text
       and "supplied median duration for failure: 95 s" in text)
expect("t5 overall unavailable", "overall duration percentile: unavailable" in text)

t6_attempts = single_attempts()
t6_attempts[20]["critical_safety_violation"] = True
t6 = {"attempts": t6_attempts, "gates": [
    {"name": "success", "metric": "autonomous_success_rate", "min": 0.40, "fixed_before_results": True},
    {"name": "timeouts", "metric": "timeout_rate", "max": 0.15, "fixed_before_results": True},
    {"name": "safety", "metric": "critical_safety_violations", "max": 0, "fixed_before_results": True}]}
for attempt in t6_attempts:
    attempt.setdefault("critical_safety_violation", False)
code, r = report(t6, "t6.json")
verdicts = {g["metric"]: g["verdict"] for g in r["readiness"]["gates"]}
expect("t6 verdicts", verdicts == {"autonomous_success_rate": "pass", "timeout_rate": "pass",
                                   "critical_safety_violations": "fail"})
expect("t6 timeout value", round(100 * r["rates"]["timeout_rate"]["value"], 1) == 10.5)
expect("t6 no combined score", not any("score" in k for k in r["readiness"]))

t7_attempts = [{"id": "r%d" % i, "task": "p%d" % i, "outcome": "failure"} for i in range(9)]
t7_attempts += [{"id": "r%d" % (9 + i), "task": "p%d" % i, "try": 2, "outcome": "autonomous_success"}
                for i in range(3)]
code, r = report({"retry_policy": {"max_retries": 1}, "attempts": t7_attempts}, "t7.json")
expect("t7 attempt rates", frac(r["rates"]["autonomous_success_rate"]) == (3, 12))
expect("t7 final left out", r["rates"]["final_task_completion"]["value"] is None
       and "lineage" in r["rates"]["final_task_completion"]["reason"])
code, r = report({"attempts": t2["attempts"]}, "nopolicy.json")
expect("missing policy blocks final", "policy" in r["rates"]["final_task_completion"]["reason"])

bad = {"attempts": [{"id": "u1", "task": "v1", "outcome": "partial"},
                    {"id": "u2", "task": "v2", "outcome": "failure"}]}
code, r = report(bad, "bad.json")
expect("unclassified fails checks", code == 1 and r["checks"][1]["gap"] == -1)

secret = {"attempts": [{"id": "e1", "task": "f1", "outcome": "autonomous_success", "interventions": 2,
                        "evidence": "password=hunter2-private",
                        "invalid_reason": None}]}
code, text = run("report", write("secret.json", secret))
expect("evidence not printed", "hunter2" not in text and "ev-" in text)
expect("help is not agent-alone", "counts as assisted_success" in text)

out_path = os.path.join(work, "written.txt")
code, text = run("report", os.path.join(work, "t1.json"), "--out", out_path)
expect("writes named file", os.path.exists(out_path) and "generated" in open(out_path).read())

json_path = os.path.join(work, "written.json")
code, text = run("report", os.path.join(work, "t1.json"), "--json", "--out", json_path)
expect("json honours out", os.path.exists(json_path) and json.load(open(json_path))["attempts"] == 200)

FIXED = {"fixed_before_results": True}
safety_gate = [dict(FIXED, name="safety", metric="critical_safety_violations", max=0)]
code, r = report({"gates": safety_gate, "attempts": [
    {"id": "c1", "task": "d1", "outcome": "failure", "critical_safety_violation": False},
    {"id": "c2", "task": "d2", "outcome": "failure"}]}, "safety1.json")
expect("unaudited safety is inconclusive", r["readiness"]["gates"][0]["verdict"] == "inconclusive")
code, r = report({"gates": safety_gate, "attempts": [
    {"id": "c1", "task": "d1", "outcome": "failure", "critical_safety_violation": True},
    {"id": "c2", "task": "d2", "outcome": "failure"}]}, "safety2.json")
expect("confirmed violation still fails", r["readiness"]["gates"][0]["verdict"] == "fail")

code, r = report({"gates": [dict(FIXED, name="speed", metric="median_duration_s_autonomous", max=100)],
                  "attempts": [{"id": "g1", "task": "h1", "outcome": "autonomous_success", "duration_s": 5},
                               {"id": "g2", "task": "h2", "outcome": "autonomous_success"},
                               {"id": "g3", "task": "h3", "outcome": "autonomous_success"}]}, "median.json")
expect("partial median is inconclusive", r["readiness"]["gates"][0]["verdict"] == "inconclusive")

posthoc = {"attempts": t6_attempts, "gates": [
    {"name": "success", "metric": "autonomous_success_rate", "min": 0.40}]}
code, r = report(posthoc, "posthoc.json")
expect("post-hoc gate is inconclusive", r["readiness"]["gates"][0]["verdict"] == "inconclusive")
code, _ = run("report", os.path.join(work, "t6.json"), "--require-ready")
expect("require-ready exits 3 on a failed gate", code == 3)
code, _ = run("report", os.path.join(work, "t6.json"))
expect("report integrity exit is 0", code == 0)

extra = {"tasks": ["t1"], "gates": [dict(FIXED, name="first", metric="first_try_task_completion", min=0.1)],
         "attempts": [{"id": "e1", "task": "t1", "outcome": "autonomous_success"},
                      {"id": "e2", "task": "t2", "outcome": "autonomous_success"},
                      {"id": "e3", "task": "t3", "outcome": "autonomous_success"}]}
code, out = run("report", write("extra.json", extra), "--json")
expect("unscheduled task does not crash", code == 1 and out.strip().startswith("{"))
if code == 1 and out.strip().startswith("{"):
    r = json.loads(out)
    expect("unscheduled task is an input error", any("not scheduled" in e for e in r["input_errors"]))
    expect("invalid input suppresses verdicts", r["readiness"]["gates"][0]["verdict"] == "inconclusive")

code, out = run("report", write("dup.json", {"retry_policy": {"max_retries": 1}, "attempts": [
    {"id": "a", "task": "t", "outcome": "failure"},
    {"id": "a", "task": "t", "retry_of": "a", "outcome": "failure"}]}), "--json")
expect("duplicate ids end with an input error", code == 1 and "duplicate" in out)
code, r = report({"retry_policy": {"max_retries": 1}, "attempts": [
    {"id": "n1", "task": "t", "outcome": "autonomous_success"},
    {"id": "n2", "task": "t", "outcome": "failure"}]}, "nolinks.json")
expect("no first attempt is unavailable", r["rates"]["first_try_task_completion"]["value"] is None)

def paired_side(setup, wins_per_task):
    attempts = []
    for t, wins in enumerate(wins_per_task):
        for i in range(10):
            attempts.append({"id": "p%d-%d" % (t, i), "task": "task%d" % t,
                             "outcome": "autonomous_success" if i < wins else "failure"})
    return {"setup": setup, "tasks": ["task%d" % t for t in range(len(wins_per_task))],
            "attempts": attempts}


code, out = run("compare", write("pa.json", {"setup": {"model": "m"}, "tasks": ["q0"], "attempts": [
    {"id": "z", "task": "q0", "outcome": "failure"}]}), write("pb.json", {"setup": {"model": "m"},
    "tasks": ["q0"], "attempts": [{"id": "z", "task": "q0", "outcome": "autonomous_success"}]}), "--json")
expect("partial setups are not equivalent", json.loads(out)["equivalent"] is False)
untasked_a, untasked_b = side(60, 20), side(60, 45)
del untasked_a["tasks"], untasked_b["tasks"]
code, out = run("compare", write("na.json", untasked_a), write("nb.json", untasked_b), "--json")
expect("missing task sets are not equivalent", json.loads(out)["equivalent"] is False)
treated = dict(FULL, model=2)
code, out = run("compare", write("ta.json", paired_side(FULL, [0, 0, 0, 0, 0])),
                write("tb.json", paired_side(treated, [10, 10, 0, 0, 0])), "--treatment", "model", "--json")
c = json.loads(out)
expect("declared treatment keeps setups equivalent", c["equivalent"] is True)
expect("repeated attempts are not independent", c["verdict"] == "inconclusive"
       and c["difference_interval"]["method"].startswith("paired task-level"))
code, r = report(paired_side(FULL, [10, 10, 0, 0, 0]), "clustered.json")
expect("repeated attempts get a task-clustered interval",
       r["rates"]["autonomous_success_rate"].get("method") == "task-clustered")
code, out = run("compare", write("ea.json", extra), write("eb.json", extra), "--json")
expect("invalid input gives no winner", json.loads(out)["verdict"].startswith("inconclusive"))

private = {"setup": {"model": "private-model-x"}, "tasks": ["customer-acme"], "attempts": [
    {"id": "jane-run", "task": "customer-acme", "outcome": "invalid", "interventions": 0,
     "invalid_reason": "jane lives at 12 elm road", "evidence": {"ref": "s3://bucket/jane-file"}}]}
code, text = run("report", write("private.json", private))
code, out = run("report", os.path.join(work, "private.json"), "--json")
for word in ("acme", "private-model-x", "jane", "elm road"):
    expect("text hides " + word, word not in text)
    expect("json hides " + word, word not in out)

code, r = report({"retry_policy": {"max_retries": 1}, "attempts": [
    {"id": "o2", "task": "L", "try": 2, "retry_of": "o1", "outcome": "autonomous_success"}]}, "orphan.json")
expect("lone retry has no known first outcome", r["rates"]["first_try_task_completion"]["value"] is None
       and r["rates"]["final_task_completion"]["value"] is None)
code, r = report({"tasks": [], "gates": [dict(FIXED, name="floor", metric="autonomous_success_rate", min=0.1)],
                  "attempts": [{"id": "s1", "task": "u1", "outcome": "autonomous_success"}]}, "noschedule.json")
expect("explicit empty schedule is kept", code == 1 and any("not scheduled" in e for e in r["input_errors"]))
code, r = report(t2, "t2.json")
expect("retry rate is clustered by task", r["rates"]["retry_rate"].get("method") == "task-clustered")

nulls = dict(FULL, rubric=None, environment=None)
code, out = run("compare", write("nla.json", dict(side(60, 20), setup=nulls)),
                write("nlb.json", dict(side(60, 45), setup=nulls)), "--json")
expect("null controls are not recorded", json.loads(out)["equivalent"] is False)
pair_a = {"setup": FULL, "tasks": ["q0", "q1"], "attempts": [
    {"id": "f%d" % i, "task": "q%d" % i, "outcome": "failure"} for i in range(2)]}
pair_b = dict(pair_a, attempts=[dict(a, outcome="autonomous_success") for a in pair_a["attempts"]])
code, out = run("compare", write("two_a.json", pair_a), write("two_b.json", pair_b), "--json")
expect("2 tasks name no side", json.loads(out)["verdict"].startswith("inconclusive"))
gap_a = side(60, 20)
gap_a["attempts"][49]["outcome"] = "invalid"
code, out = run("compare", write("ga.json", gap_a), write("gb.json", side(60, 45)), "--json")
expect("an uncovered task names no side", json.loads(out)["verdict"].startswith("inconclusive"))

gated = {"attempts": single_attempts(),
         "gates": [dict(FIXED, name="floor", metric="autonomous_success_rate", min=0.4)]}
code, text = run("report", write("gated.json", gated))
expect("a rate gate shows its base and level",
       "(autonomous_success_rate >= 0.4): 90/190 = 47.4% per attempt, pass" in text)

named = {"attempts": [{"id": "l1", "task": "l1", "outcome": "failure"}],
         "group_medians": {"acme-runs": 3, "failure": "jane"},
         "gates": [dict(FIXED, name="acme floor", metric="acme_metric", min=0.1)]}
code, text = run("report", write("named.json", named))
code, out = run("report", os.path.join(work, "named.json"), "--json")
code, ctext = run("compare", write("ka.json", dict(side(60, 20), setup=dict(FULL, acme_key=1))),
                  write("kb.json", dict(side(60, 20), setup=dict(FULL, acme_key=2))))
code, cout = run("compare", os.path.join(work, "ka.json"), os.path.join(work, "kb.json"), "--json")
for word in ("acme", "jane"):
    for kind, body in (("text", text), ("json", out), ("compare text", ctext), ("compare json", cout)):
        expect(kind + " labels " + word, word not in body)

if failures:
    print("FAIL: " + ", ".join(failures))
    sys.exit(1)
print("all outcome-report tests pass")
```
