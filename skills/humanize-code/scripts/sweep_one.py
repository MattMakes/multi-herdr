from collections import Counter, defaultdict
from pathlib import Path

import config
import shape
from workspace import load_population, relative, require_file, scope_files

CANDIDATE_TYPES = ("unify", "split", "flag", "entangled", "pass_through", "per-type-copy")
SCAN_UNIFY_NOTE = "scan counts unify pairs inside each file only; sweep1 compares the target file with the whole scope."


class Population:
    def __init__(self, paths, root):
        self.paths = paths
        self.by_path = load_population(paths, root)
        self.records = [record for path in paths for record in self.by_path[path]]
        self.by_id = {record.id: record for record in self.records}
        self.fan_in = shape.fan_in(self.records)

    def summary(self):
        return {"files": len(self.paths), "functions": len(self.records)}


def sweep_one(target, scope_dirs, root):
    target_path = relative(require_file(target), root)
    population = Population(sorted(set(scope_files(scope_dirs, root)) | {target_path}), root)
    pairs = shape.similar_pairs(population.by_path[target_path], population.records, config.BANDS[-1][1])
    header = output_header("sweep1", scope_dirs, root, population)
    return {**header, **target_findings(target_path, pairs, population)}


def target_findings(target_path, pairs, population):
    return {
        "target": target_path,
        "config": config.THRESHOLDS,
        "notes": config.NOTES,
        "functions": [function_row(record, population) for record in population.by_path[target_path]],
        "similar_pairs": [pair_row(population, *pair) for pair in pairs],
        "candidates": sweep_candidates(pairs, population, target_path),
        "signature_buckets": signature_buckets(population.records),
    }


def signature_buckets(records):
    buckets = defaultdict(list)
    for record in [record for record in records if not record.is_test]:
        buckets[shape.signature_bucket(record)].append(record.id)
    return {bucket: sorted(ids) for bucket, ids in sorted(buckets.items())}


def pair_row(population, a, b, ratio):
    row = {"a": a, "b": b, "ratio": ratio, "band": shape.band(ratio)}
    reason = no_unify_reason(population, row) if row["band"] in config.UNIFY_BANDS else None
    return {**row, "no_candidate": reason} if reason else row


def no_unify_reason(population, row):
    template = shape.unification(population.by_id[row["a"]], population.by_id[row["b"]])
    if has_unify_template(template):
        return None
    return f"M2 template ratio {template['template_ratio']} is under {config.UNIFY_MIN_TEMPLATE_RATIO}"


def output_header(command, scope_dirs, root, population):
    scope = sorted({relative(folder, root) for folder in scope_dirs})
    return {"command": command, "scope": scope, "population": population.summary()}


def sweep_candidates(pairs, population, target_path):
    found = [item for record in population.by_path[target_path] for item in function_candidates(record, population)]
    return sorted(unify_candidates(pairs, population, target_path) + found, key=candidate_order)


def candidate_order(candidate):
    return (candidate["path"], candidate["start_line"], candidate["type"], candidate["key"])


def function_row(record, population):
    row = {
        "id": record.id,
        "name": record.qualified_name,
        "start_line": record.start_line,
        "end_line": record.end_line,
        "visibility": record.visibility,
        "is_test": record.is_test,
    }
    return {**row, **function_measures(record, population)}


def function_measures(record, population):
    measures = {
        "m3": shape.signature_bucket(record),
        "m6": shape.effects(record),
        "m7": population.fan_in[record.id],
        "m8": shape.size(record),
    }
    return measures if record.is_test else {**measures, **shape_measures(record, population)}


def shape_measures(record, population):
    return {"m4": shape.components(record), "m5": shape.flag_parameters(record, population.records)}


def unify_candidates(pairs, population, target_path):
    close = [pair for pair in pairs if shape.band(pair[2]) in config.UNIFY_BANDS]
    built = [unify_candidate(population, pair, target_path) for pair in close]
    return [found for found in built if has_unify_template(found["evidence"]["m2"])]


def has_unify_template(unification):
    return unification["template_ratio"] >= config.UNIFY_MIN_TEMPLATE_RATIO


def unify_candidate(population, pair, target_path):
    a, b = population.by_id[pair[0]], population.by_id[pair[1]]
    anchor = a if a.path == target_path else b
    return candidate("unify", f"{a.id}|{b.id}", [a, b], anchor, unify_evidence(a, b, pair[2]))


def unify_evidence(a, b, ratio):
    return {
        "m1": {"alpha_equal": shape.alpha_hash(a) == shape.alpha_hash(b), "ratio": ratio, "band": shape.band(ratio)},
        "m2": shape.unification(a, b),
        "m3": {"same_bucket": shape.signature_bucket(a) == shape.signature_bucket(b)},
        "m6": {"a": shape.effects(a), "b": shape.effects(b)},
        "callees": {"a": shape.callee_names(a), "b": shape.callee_names(b)},
    }


def candidate(kind, key, records, anchor, evidence):
    return {
        "lane": "S",
        "key": f"{kind}:{key}",
        "type": kind,
        "functions": [record.id for record in records],
        "path": anchor.path,
        "start_line": anchor.start_line,
        "end_line": anchor.end_line,
        "function": anchor.qualified_name,
        "evidence": evidence,
    }


def function_candidates(record, population):
    finders = () if record.is_test else CANDIDATE_FINDERS
    return [found for finder in finders for found in finder(record, population)]


def single_candidate(kind, record, evidence, suffix=""):
    return candidate(kind, record.id + suffix, [record], record, {**evidence, "m6": shape.effects(record)})


def split_candidates(record, population):
    rows = shape.components(record)
    found = single_candidate("split", record, {"m4": {"components": rows}})
    return [found] if shape.is_split_candidate(rows) else []


def flag_candidates(record, population):
    flags = shape.flag_parameters(record, population.records)
    return [single_candidate("flag", record, {"m5": flag}, ":" + flag["param"]) for flag in flags]


def entangled_candidates(record, population):
    fan_row = population.fan_in[record.id]
    found = single_candidate("entangled", record, {"m7": {"private_helpers": fan_row["private_helpers"]}})
    return [found] if shape.is_entangled(record, fan_row) else []


def pass_through_candidates(record, population):
    fan_row = population.fan_in[record.id]
    evidence = {"callers": fan_row["callers"], "searched": "scope", "forwards_to": shape.callee_names(record)}
    return [single_candidate("pass_through", record, {"m7": evidence})] if fan_row["pass_through"] else []


def per_type_copy_candidates(record, population):
    copies = [other for other in population.records if is_per_type_copy(record, other)] if record.impl_trait else []
    evidence = {"per_type": {"trait": record.impl_trait, "copies": [other.id for other in copies]}}
    return [single_candidate("per-type-copy", record, evidence)] if copies else []


def is_per_type_copy(record, other):
    same_method = other.impl_trait == record.impl_trait and other.name == record.name and not other.is_test
    other_type = owner(other) != owner(record) or other.path != record.path
    return same_method and other_type and shape.has_type_holes_only(record, other)


def owner(record):
    return record.qualified_name.rsplit("::", 1)[0]


CANDIDATE_FINDERS = (split_candidates, flag_candidates, entangled_candidates, pass_through_candidates, per_type_copy_candidates)


def scan(scope_dirs, root, top):
    population = Population(scope_files(scope_dirs, root), root)
    header = output_header("scan", scope_dirs, root, population)
    return {**header, **listed_files(ranked_files(population, root), top)}


def ranked_files(population, root):
    rows = with_lines_rank([scan_row(path, file_counts(path, population), root) for path in population.paths])
    return sorted(rows, key=total_order)


def total_order(row):
    return (-row["total"], row["path"])


def listed_files(rows, top):
    listed = rows[:top]
    cut = [f"{len(listed)} of {len(rows)} files are listed. --top {len(rows)} lists all."] if len(listed) < len(rows) else []
    return {"notes": [SCAN_UNIFY_NOTE, *cut], "listed": {"files": len(listed), "of": len(rows)}, "files": listed}


def file_counts(path, population):
    records = population.by_path[path]
    counts = Counter({kind: 0 for kind in CANDIDATE_TYPES})
    counts.update(found["type"] for record in records for found in function_candidates(record, population))
    counts["unify"] = within_file_unify_count(records)
    return counts


def within_file_unify_count(records):
    by_id = {record.id: record for record in records}
    pairs = shape.similar_pairs(records, records, config.UNIFY_FLOOR)
    return sum(has_unify_template(shape.unification(by_id[a], by_id[b])) for a, b, _ in pairs)


def scan_row(path, counts, root):
    return {
        "path": path,
        "lines": len(Path(root, path).read_text(errors="replace").splitlines()),
        "counts": dict(sorted(counts.items())),
        "total": sum(counts.values()),
    }


def with_lines_rank(rows):
    by_lines = sorted(rows, key=lines_order)
    return [{**row, "lines_rank": rank} for rank, row in enumerate(by_lines, start=1)]


def lines_order(row):
    return (-row["lines"], row["path"])


def scan_table(result):
    header = f"scope: {', '.join(result['scope'])}  files: {result['population']['files']}  functions: {result['population']['functions']}"
    columns = ["rank", "total", *CANDIDATE_TYPES, "lines", "lines_rank", "path"]
    lines = [header, *(f"note: {note}" for note in result["notes"]), "  ".join(columns)]
    for rank, row in enumerate(result["files"], start=1):
        cells = [rank, row["total"], *(row["counts"][kind] for kind in CANDIDATE_TYPES), row["lines"], row["lines_rank"], row["path"]]
        lines.append("  ".join(str(cell) for cell in cells))
    return "\n".join(lines) + "\n"
