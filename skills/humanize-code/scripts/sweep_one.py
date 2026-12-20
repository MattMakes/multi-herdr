from collections import Counter
from pathlib import Path

import config
import shape
from workspace import load_population, relative, require_file, scope_files

CANDIDATE_TYPES = ("unify", "split", "flag", "entangled", "pass_through")
SCAN_UNIFY_NOTE = "scan counts unify pairs inside each file only; sweep1 compares the target file with the whole scope."


class Population:
    def __init__(self, paths, root):
        self.paths = paths
        self.by_path = load_population(paths, root)
        self.records = [record for path in paths for record in self.by_path[path]]
        self.by_id = {record.id: record for record in self.records}
        self.fan_in = shape.fan_in(self.records)


def sweep_one(target, scope_dirs, root):
    target_path = relative(require_file(target), root)
    population = Population(sorted(set(scope_files(scope_dirs, root)) | {target_path}), root)
    targets = population.by_path[target_path]
    pairs = shape.similar_pairs(targets, population.records, config.BANDS[-1][1])
    candidates = unify_candidates(pairs, population, target_path)
    for record in targets:
        candidates += function_candidates(record, population)
    return {
        "command": "sweep1",
        "target": target_path,
        "scope": scope_names(scope_dirs, root),
        "config": config.thresholds(),
        "notes": config.NOTES,
        "population": {"files": len(population.paths), "functions": len(population.records)},
        "functions": [function_row(record, population) for record in targets],
        "similar_pairs": [{"a": a, "b": b, "ratio": ratio, "band": shape.band(ratio)} for a, b, ratio in pairs],
        "candidates": sorted(candidates, key=candidate_order),
    }


def scope_names(scope_dirs, root):
    return sorted({relative(folder, root) for folder in scope_dirs})


def candidate_order(candidate):
    return (candidate["path"], candidate["line"], candidate["type"], candidate["id"])


def function_row(record, population):
    row = {
        "id": record.id,
        "name": record.qualified_name,
        "start_line": record.start_line,
        "end_line": record.end_line,
        "visibility": record.visibility,
        "is_test": record.is_test,
        "m3": shape.signature_bucket(record),
        "m6": shape.effects(record),
        "m7": population.fan_in[record.id],
        "m8": shape.size(record),
    }
    if not record.is_test:
        row["m4"] = shape.components(record)
        row["m5"] = shape.flag_parameters(record, population.records)
    return row


def unify_candidates(pairs, population, target_path):
    candidates = []
    for a_id, b_id, ratio in pairs:
        if shape.band(ratio) in config.UNIFY_BANDS:
            a, b = population.by_id[a_id], population.by_id[b_id]
            candidate = unify_candidate(a, b, ratio, a if a.path == target_path else b)
            if has_unify_template(candidate["evidence"]["m2"]):
                candidates.append(candidate)
    return candidates


def has_unify_template(unification):
    return unification["template_ratio"] >= config.UNIFY_MIN_TEMPLATE_RATIO


def unify_candidate(a, b, ratio, anchor):
    return {
        "id": f"unify:{a.id}|{b.id}",
        "type": "unify",
        "functions": [a.id, b.id],
        "path": anchor.path,
        "line": anchor.start_line,
        "evidence": {
            "m1": {"ratio": ratio, "band": shape.band(ratio)},
            "m2": shape.unification(a, b),
            "m3": {"same_bucket": shape.signature_bucket(a) == shape.signature_bucket(b)},
            "m6": {"a": shape.effects(a), "b": shape.effects(b)},
            "callees": {"a": shape.callee_names(a), "b": shape.callee_names(b)},
        },
    }


def function_candidates(record, population):
    if record.is_test:
        return []
    fan_row = population.fan_in[record.id]
    found = []
    rows = shape.components(record)
    if shape.is_split_candidate(rows):
        found.append(single_candidate("split", record, {"m4": {"components": rows}}))
    for flag in shape.flag_parameters(record, population.records):
        found.append(single_candidate("flag", record, {"m5": flag}, suffix=":" + flag["param"]))
    if shape.is_entangled(record, fan_row):
        found.append(single_candidate("entangled", record, {"m7": {"private_helpers": fan_row["private_helpers"]}}))
    if fan_row["pass_through"]:
        evidence = {"callers": fan_row["callers"], "forwards_to": shape.callee_names(record)}
        found.append(single_candidate("pass_through", record, {"m7": evidence}))
    for candidate in found:
        candidate["evidence"]["m6"] = shape.effects(record)
    return found


def single_candidate(kind, record, evidence, suffix=""):
    return {
        "id": f"{kind}:{record.id}{suffix}",
        "type": kind,
        "functions": [record.id],
        "path": record.path,
        "line": record.start_line,
        "evidence": evidence,
    }


def scan(scope_dirs, root, top):
    population = Population(scope_files(scope_dirs, root), root)
    counts = {path: Counter({kind: 0 for kind in CANDIDATE_TYPES}) for path in population.paths}
    floor = min(dict(config.BANDS)[name] for name in config.UNIFY_BANDS)
    for path, records in population.by_path.items():
        pairs = shape.similar_pairs(records, records, floor)
        counts[path]["unify"] = sum(
            has_unify_template(shape.unification(population.by_id[a], population.by_id[b])) for a, b, _ in pairs
        )
    for record in population.records:
        for candidate in function_candidates(record, population):
            counts[record.path][candidate["type"]] += 1
    rows = [scan_row(path, counts[path], root) for path in population.paths]
    rows.sort(key=lambda row: (-row["total"], row["path"]))
    return {
        "command": "scan",
        "notes": [SCAN_UNIFY_NOTE],
        "scope": scope_names(scope_dirs, root),
        "population": {"files": len(population.paths), "functions": len(population.records)},
        "files": rows[:top],
    }


def scan_row(path, counts, root):
    return {
        "path": path,
        "lines": len(Path(root, path).read_text(errors="replace").splitlines()),
        "counts": dict(sorted(counts.items())),
        "total": sum(counts.values()),
    }


def scan_table(result):
    header = f"scope: {', '.join(result['scope'])}  files: {result['population']['files']}  functions: {result['population']['functions']}"
    columns = ["rank", "total", *CANDIDATE_TYPES, "lines", "path"]
    lines = [header, *(f"note: {note}" for note in result["notes"]), "  ".join(columns)]
    for rank, row in enumerate(result["files"], start=1):
        cells = [rank, row["total"], *(row["counts"][kind] for kind in CANDIDATE_TYPES), row["lines"], row["path"]]
        lines.append("  ".join(str(cell) for cell in cells))
    return "\n".join(lines) + "\n"
