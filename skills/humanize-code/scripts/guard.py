from difflib import SequenceMatcher
from pathlib import Path

import shape
from callers import UNKNOWN
from syntax import flatten
from workspace import functions_in_text, load_population, relative, require_file, scope_files

SHARED_MIN_CALLERS = 2
FUNCTION_METRICS = ("params", "bool_params", "lines", "max_depth", "statements", "callers", "stub_body")
STUB_MACROS = (["todo", "!"], ["unimplemented", "!"])
DEFAULT_CALL = ["Default", "::", "default", "(", ")"]
GUARDED_FUNCTION_METRICS = ("params", "bool_params")


class Version:
    def __init__(self, path, root, others):
        self.path = relative(require_file(path), root)
        text = Path(path).read_text(errors="replace")
        self.lines = text.splitlines()
        records = functions_in_text(text, self.path)
        self.records = {record.qualified_name: record for record in records if not record.is_test}
        fan_in = shape.fan_in(records + others)
        self.rows = {name: function_metrics(record, fan_in[record.id]) for name, record in self.records.items()}

    def file_metrics(self):
        rows = self.rows.values()
        return {
            "functions": len(self.records),
            "single_caller_private": sum(row["single_caller_private"] for row in rows),
            "pass_through": sum(row["pass_through"] for row in rows),
            "pub_functions": sum(record.visibility == "pub" for record in self.records.values()),
            "max_depth": max((row["max_depth"] for row in rows), default=0),
        }


def function_metrics(record, fan_row):
    return {
        **shape.size(record),
        "callers": fan_row["callers"],
        "single_caller_private": fan_row["single_caller_private"],
        "pass_through": fan_row["pass_through"],
        "stub_body": int(is_stub(record)),
        "is_shared": record.visibility == "pub" or fan_row["name_matches"] >= SHARED_MIN_CALLERS,
    }


def guard(before_path, after_path, scope_dirs, root):
    others = scope_records(scope_dirs, root, before_path, after_path)
    before, after = Version(before_path, root, others), Version(after_path, root, others)
    rows = file_rows(before, after) + function_rows(before, after) + diff_rows(before.lines, after.lines)
    return {
        "command": "guard",
        "before": before.path,
        "after": after.path,
        "rows": rows,
        "worse": sum(row["direction"] == "worse" for row in rows),
    }


def scope_records(scope_dirs, root, *versions):
    excluded = {relative(path, root) for path in versions}
    paths = [path for path in scope_files(scope_dirs, root) if path not in excluded]
    return [record for records in load_population(paths, root).values() for record in records]


def file_rows(before, after):
    old, new = before.file_metrics(), after.file_metrics()
    removed = len(set(before.records) - set(after.records))
    worse_when = {
        "single_caller_private": new["single_caller_private"] - old["single_caller_private"] > removed,
        "pass_through": new["pass_through"] > old["pass_through"],
        "pub_functions": new["pub_functions"] > old["pub_functions"],
        "max_depth": new["max_depth"] > old["max_depth"],
    }
    return [row(metric, "file", old[metric], new[metric], worse_when.get(metric, False)) for metric in old]


def function_rows(before, after):
    names = sorted(set(before.rows) & set(after.rows))
    return [found for name in names for found in function_changes(name, before.rows[name], after.rows[name])]


def function_changes(name, old, new):
    changed = [metric for metric in FUNCTION_METRICS if old[metric] != new[metric] and UNKNOWN not in (old[metric], new[metric])]
    return [row(metric, name, old[metric], new[metric], is_worse_function(metric, old, new)) for metric in changed]


def is_worse_function(metric, old, new):
    guarded = metric == "stub_body" or (metric in GUARDED_FUNCTION_METRICS and old["is_shared"])
    return guarded and new[metric] > old[metric]


def diff_rows(before, after):
    hunks = list(SequenceMatcher(None, before, after, autojunk=False).get_grouped_opcodes(0))
    gaps = [later[0][1] - earlier[-1][2] for earlier, later in zip(hunks, hunks[1:])]
    measured = {"hunks": len(hunks), "mean_gap_lines": round(sum(gaps) / len(gaps), 1) if gaps else 0.0}
    return [{"metric": metric, "scope": "diff", "before": None, "after": value, "direction": "reported", "worse": False}
            for metric, value in measured.items()]


def is_stub(record):
    texts = [token.text for token in flatten(record.tree.children) if token.text != ";"]
    return not texts or texts[:2] in STUB_MACROS or texts == DEFAULT_CALL


def row(metric, scope, before, after, worse):
    direction = "worse" if worse else "same" if before == after else "changed"
    return {"metric": metric, "scope": scope, "before": before, "after": after, "direction": direction, "worse": worse}


def worse_lines(result):
    return "".join(
        f"worse: {row['metric']} {row['scope']} {row['before']} -> {row['after']}\n"
        for row in result["rows"]
        if row["direction"] == "worse"
    )
