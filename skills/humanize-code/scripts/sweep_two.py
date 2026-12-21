from collections import defaultdict
from difflib import SequenceMatcher
from functools import cached_property, partial
from operator import itemgetter
from pathlib import Path
import subprocess

from callers import UNKNOWN, CallGraph, caller_count
import config
import shape
from history import Git, Lineage, changed_functions, file_history
from outside import OutsideFiles
from sweep_one import candidate as shape_candidate
from unchanged_tests import is_test_path
from workspace import adapter_for, fail, load_population, scope_files

SHORT_SHA = 10
READING_BY_NAME = {rule["reading"]: rule for rule in config.READINGS}
SWEEP1_FIELDS = ("target", "scope")
SAMENESS_RUNGS = ("none", "signature bucket", "alpha hash", "effects equal", "testable as pure")


class Evidence:
    def __init__(self, sweep1, repo, max_commits):
        self.root = repository_root(repo)
        self.git = Git(self.root)
        self.max_commits = max_commits
        self.target, self.scope = sweep1["target"], sweep1["scope"]
        self.histories, self.wide = {}, set()
        self.forwarder_ids = [found["functions"][0] for found in sweep1["candidates"] if found["type"] == "pass_through"]
        self.index(scope_records(self.root, self.scope, self.target))

    def index(self, records):
        self.records = records
        self.by_id = {record.id: record for record in records}
        self.callees = {record.id: frozenset(shape.callee_names(record)) for record in records}
        self.graph = CallGraph(records)
        self.helpers = {record.id: self.graph.called(record) for record in records if not record.is_test}

    @cached_property
    def workspace_callers(self):
        names = {self.record(function_id).name for function_id in self.forwarder_ids}
        outside = OutsideFiles(self.root, {record.path for record in self.records}).functions_naming(names)
        graph = CallGraph(self.records + outside)
        tests = [record for record in self.records + outside if is_test_code(record)]
        code = [record for record in graph.records if not is_test_code(record)]
        return graph.links_from(code), graph.links_from(tests)

    def reimplements(self, other, original):
        distinct = other.id != original.id and not other.is_test
        return distinct and original.name not in self.callees[other.id] and self.calls_most_helpers(other, original)

    def calls_most_helpers(self, other, original):
        known = self.helpers[original.id]
        shared = len(known & self.helpers[other.id])
        return len(known) >= config.REIMPLEMENT_MIN_CALLEES and shared >= config.REIMPLEMENT_MIN_SHARE * len(known)

    def record(self, function_id):
        found = self.by_id.get(function_id)
        return found if found else fail(f"sweep1 output is stale: {function_id} is not in the working tree")

    def history(self, path):
        found = self.histories.get(path) or self.read_history(path)
        self.histories[path] = found
        return found

    def read_history(self, path):
        names = [record.qualified_name for record in self.records if record.path == path]
        found = file_history(self.git, path, names, self.max_commits)
        self.wide |= wide_commits(self.git.files_touched([commit.sha for commit in found.commits]))
        return found

    def lineage(self, function_id):
        record = self.record(function_id)
        return self.history(record.path).lineages.get(record.qualified_name) or Lineage(record.qualified_name, None)

    def co_change_commits(self, function_id):
        return [sha for sha in self.lineage(function_id).commits if sha not in self.wide]

    def in_scope(self, path):
        inside = any(folder == "." or path == folder or path.startswith(folder.rstrip("/") + "/") for folder in self.scope)
        return inside and adapter_for(path) is not None

    def age(self, *function_ids):
        paths = {self.record(function_id).path for function_id in function_ids}
        timeline = sorted({(c.time, c.sha) for path in paths for c in self.history(path).commits})
        order = [sha for _, sha in timeline]
        first_seen = [self.lineage(function_id).first_seen for function_id in function_ids]
        return len(order) - max(order.index(sha) if sha in order else 0 for sha in first_seen)


def is_test_code(record):
    return record.is_test or is_test_path(record.path)


def wide_commits(touched):
    source_counts = {sha: sum(adapter_for(path) is not None for path in files) for sha, files in touched.items()}
    return {sha for sha, count in source_counts.items() if count > config.WIDE_COMMIT_FILES}


def repository_root(repo):
    done = subprocess.run(["git", "-C", str(repo), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if done.returncode != 0:
        fail(f"not a git repository: {repo}")
    return Path(done.stdout.strip()).resolve()


def scope_records(root, scope, target):
    paths = sorted(set(scope_files([root / folder for folder in scope], root)) | {target})
    return [record for records in load_population(paths, root).values() for record in records]


def sweep_two(sweep1, repo, max_commits):
    context = Evidence(sweep1, repo, max_commits)
    found = [with_evidence(candidate, context) for candidate in sweep1["candidates"]]
    body = sweep_body(found + hidden_partner_candidates(sweep1, context), context)
    dropped = [pair for pair in sweep1["similar_pairs"] if "no_candidate" in pair]
    return {**sweep_header(sweep1, max_commits, body["history_weak"]), **body, "dropped_pairs": dropped}


def sweep_body(found, context):
    rows = history_rows(context)
    weak = is_weak(rows[context.target])
    return {"history": rows, "history_weak": weak, "candidates": numbered(in_report_order(found, context, weak))}


def sweep_header(sweep1, max_commits, weak):
    return {
        **{key: sweep1[key] for key in SWEEP1_FIELDS},
        "lane": "S",
        "command": "sweep2",
        "config": {**sweep1["config"], "max_commits": max_commits},
        "notes": sweep1["notes"] + config.HISTORY_NOTES + ([config.WEAK_HISTORY_NOTE] if weak else []),
        "rules": config.READINGS,
    }


def in_report_order(found, context, weak):
    read = [with_reading(with_size(item, context), weak) for item in found]
    return sorted(read, key=partial(report_order, context=context))


def history_rows(context):
    return {path: history_row(history, context.wide) for path, history in sorted(context.histories.items())}


def history_row(history, wide):
    return {
        "commits_read": len(history.commits),
        "truncated": history.truncated,
        "wide_skipped": sum(commit.sha in wide for commit in history.commits),
        "authors": len({commit.author for commit in history.commits}),
    }


def is_weak(row):
    return row["commits_read"] < config.HISTORY_WEAK_MIN_COMMITS or row["authors"] < 2


def with_evidence(candidate, context):
    builder = EVIDENCE_BUILDERS.get(candidate["type"], no_history)
    history = builder(candidate, context)
    evidence = {**candidate["evidence"], **history, "h7": purity(candidate["functions"], context)}
    ladder = {"sameness": sameness(evidence)} if candidate["type"] == "unify" else {}
    return {**candidate, "evidence": {**evidence, **ladder}}


def with_size(found, context):
    lines = [line_count(record) for record in context.records if record.path == found["path"] and not record.is_test]
    own = found["end_line"] - found["start_line"] + 1
    size = {"lines": own, "rank": 1 + sum(count > own for count in lines), "of": len(lines)}
    return {**found, "evidence": {**found["evidence"], "size": size}}


def line_count(record):
    return record.end_line - record.start_line + 1


def sameness(evidence):
    reached = [
        evidence["m3"]["same_bucket"],
        evidence["m1"]["alpha_equal"],
        evidence["h4"]["relation"] == "equal",
        evidence["h7"]["pure"],
    ]
    rung = next((index for index, holds in enumerate(reached) if not holds), len(reached))
    return {"rung": rung, "of": len(reached), "name": SAMENESS_RUNGS[rung]}


def no_history(candidate, context):
    return {}


def purity(function_ids, context):
    return {"pure": all(shape.is_pure(shape.effects(context.record(i))) for i in function_ids)}


def short(sha):
    return sha[:SHORT_SHA] if sha else None


def lineage_row(lineage):
    return {"changes": len(lineage.commits), "first_seen": short(lineage.first_seen), "commits": [short(s) for s in lineage.commits]}


def unify_evidence(candidate, context):
    a_id, b_id = candidate["functions"]
    return {
        "h1": {function_id: lineage_row(context.lineage(function_id)) for function_id in (a_id, b_id)},
        "h2": {**co_change(context, a_id, b_id), "diverged": diverged_rows(context, a_id, b_id)},
        **shape_relations(context.record(a_id), context.record(b_id), context),
    }


def diverged_rows(context, a_id, b_id):
    rows = drifts("a", a_id, b_id, context) + drifts("b", b_id, a_id, context)
    return sorted(rows, key=itemgetter("commit", "changed"))


def drifts(side, changed_id, other_id, context):
    alone = solo_versions(context.lineage(changed_id), context.lineage(other_id))
    rows = [drift_row(side, version, twin_at(context, version.sha, other_id)) for version in alone]
    return [row for row in rows if row and row["ratio_after"] < row["ratio_before"]]


def solo_versions(changed, other):
    return [version for version in changed.versions if version.old is not None and version.sha not in other.commits]


def twin_at(context, sha, function_id):
    record = context.record(function_id)
    return context.git.functions_at(sha, record.path).get(record.qualified_name)


def drift_row(side, version, twin):
    if twin is None:
        return None
    before, after = shape.similarity(version.old, twin), shape.similarity(version.new, twin)
    return {"commit": short(version.sha), "changed": side, "ratio_before": before, "ratio_after": after}


def shape_relations(a, b, context):
    reimplementation = context.reimplements(a, b) or context.reimplements(b, a)
    return {
        "h4": effect_row(set(shape.effects(a)), set(shape.effects(b))),
        "h5": {"callee_overlap": jaccard(context.callees[a.id], context.callees[b.id]), "reimplementation": reimplementation},
    }


def effect_row(a, b):
    relation = effect_relation(a, b)
    more = None if relation != "subset" else "a" if len(a) > len(b) else "b"
    return {"relation": relation, "a": sorted(a), "b": sorted(b), "more_effects": more, "differ": sorted(a ^ b)}


def co_change(context, a_id, b_id):
    return {
        **commit_overlap(set(context.co_change_commits(a_id)), set(context.co_change_commits(b_id))),
        "first_seen_a": short(context.lineage(a_id).first_seen),
        "first_seen_b": short(context.lineage(b_id).first_seen),
        "age_commits": context.age(a_id, b_id),
    }


def commit_overlap(commits_a, commits_b):
    shared = len(commits_a & commits_b)
    return {
        "shared": shared,
        "only_a": len(commits_a - commits_b),
        "only_b": len(commits_b - commits_a),
        "confidence_a": confidence(shared, commits_a),
        "confidence_b": confidence(shared, commits_b),
    }


def confidence(shared, commits):
    return round(shared / len(commits), 3) if commits else 0.0


def effect_relation(a, b):
    return (
        "equal" if a == b
        else "subset" if a <= b or b <= a
        else "overlap" if a & b
        else "disjoint"
    )


def jaccard(a, b):
    return round(len(a & b) / len(a | b), 3) if a | b else 1.0


def split_evidence(candidate, context):
    function_id = candidate["functions"][0]
    lineage = context.lineage(function_id)
    h3 = split_history(candidate["evidence"]["m4"]["components"], lineage.versions, context, function_id)
    return {"h1": {function_id: lineage_row(lineage)}, "h3": h3}


def split_history(components, versions, context, function_id):
    exclusive = exclusive_commits(versions, components)
    elsewhere = touched_elsewhere(context, exclusive, context.record(function_id).path)
    rows = [component_row(component, shas, elsewhere) for component, shas in zip(components, exclusive)]
    return {"components": rows, "confirmed": is_confirmed(exclusive)}


def exclusive_commits(versions, components):
    names = [set(component["names"]) for component in components]
    hits = {version.sha: touched_components(version, names) for version in versions}
    return [[sha for sha, hit in hits.items() if hit == [index]] for index in range(len(names))]


def touched_elsewhere(context, exclusive, path):
    touched = context.git.files_touched([sha for shas in exclusive for sha in shas])
    return {sha: files - {path} for sha, files in touched.items()}


def is_confirmed(exclusive):
    confirmed = sum(len(shas) >= config.SPLIT_CONFIRM_MIN_COMMITS for shas in exclusive)
    return confirmed >= config.SPLIT_MIN_COMPONENTS


def component_row(component, shas, elsewhere):
    return {
        "statements": component["statements"],
        "exclusive_commits": len(shas),
        "commits": [short(sha) for sha in shas],
        "other_files": sorted(set().union(*(elsewhere.get(sha, set()) for sha in shas))),
    }


def touched_components(version, component_names):
    names = changed_statement_names(version.old, version.new)
    return [index for index, component in enumerate(component_names) if names & component]


def changed_statement_names(old, new):
    changed = new.statements if old is None else changed_statements(old.statements, new.statements)
    return set().union(*(shape.local_names(statement.nodes, False) for statement in changed))


def changed_statements(before, after):
    matcher = SequenceMatcher(None, statement_keys(before), statement_keys(after), autojunk=False)
    blocks = matcher.get_matching_blocks()
    kept_before = [range(block.a, block.a + block.size) for block in blocks]
    kept_after = [range(block.b, block.b + block.size) for block in blocks]
    return unmatched(before, kept_before) + unmatched(after, kept_after)


def statement_keys(statements):
    return [tuple(token.text for token in statement.tokens) for statement in statements]


def unmatched(statements, kept_ranges):
    kept = {index for kept_range in kept_ranges for index in kept_range}
    return [statement for index, statement in enumerate(statements) if index not in kept]


def forwarder_evidence(candidate, context):
    function_id = candidate["functions"][0]
    code, tests = context.workspace_callers
    counts = {"callers": caller_count(code, function_id), "test_callers": len(shape.any_callers(tests, function_id))}
    return {"m7": {**candidate["evidence"]["m7"], **counts, "searched": "workspace"}}


def hidden_partner_candidates(sweep1, context):
    commits = {commit.sha: commit for commit in context.history(context.target).commits if commit.sha not in context.wide}
    co_changes = changed_in_scope(context, commits, context.git.files_touched(commits))
    records = [context.record(row["id"]) for row in sweep1["functions"] if not row["is_test"]]
    return once_per_pair([item for record in records for item in partners_of(record, context, co_changes)])


def once_per_pair(found):
    first = {frozenset(item["functions"]): item for item in reversed(found)}
    return [item for item in found if first[frozenset(item["functions"])] is item]


def changed_in_scope(context, commits, touched):
    pairs = [(sha, path) for sha in sorted(touched) for path in sorted(touched[sha]) if is_partner_file(context, path)]
    context.git.blobs([spec for sha, path in pairs for spec in (f"{sha}:{path}", f"{commits[sha].parent}:{path}")])
    changed = defaultdict(set)
    for sha, path in pairs:
        changed[sha] |= {f"{path}::{name}" for name in changed_functions(context.git, sha, commits[sha].parent, path)}
    return changed


def is_partner_file(context, path):
    return context.in_scope(path) and not is_test_path(path)


def partners_of(record, context, co_changes):
    built = [hidden_candidate(record, partner, shas, context) for partner, shas in partner_commits(record, context, co_changes)]
    found = [item for item in built if item["evidence"]["h6"]["similarity"] < config.HIDDEN_MAX_SIMILARITY]
    return sorted(found, key=hidden_order)[:config.HIDDEN_TOP]


def partner_commits(record, context, co_changes):
    shared = shared_commits(record, context.co_change_commits(record.id), co_changes)
    keys = co_partner_ids(record, shared, context) | reimplementer_ids(record, context)
    return [(context.by_id[key], shared.get(key, [])) for key in sorted(keys)]


def co_partner_ids(record, shared, context):
    return {key for key in shared if is_partner(record, context.by_id.get(key), shared[key], context)}


def reimplementer_ids(record, context):
    return {other.id for other in context.records if context.reimplements(other, record)}


def shared_commits(record, commits, co_changes):
    partners = set().union(*(co_changes.get(sha, set()) for sha in commits)) - {record.id}
    return {partner: [sha for sha in commits if partner in co_changes.get(sha, ())] for partner in sorted(partners)}


def is_partner(record, partner, shas, context):
    is_code = partner is not None and not partner.is_test
    return is_code and is_co_change({"support": len(shas), "confidence": rule_confidence(record, partner, len(shas), context)})


def is_co_change(h6):
    return h6["support"] >= config.HIDDEN_MIN_SHARED and max(h6["confidence"].values()) >= config.HIDDEN_MIN_CONFIDENCE


def rule_confidence(record, partner, support, context):
    return {
        "a_to_b": confidence(support, context.co_change_commits(record.id)),
        "b_to_a": confidence(support, context.co_change_commits(partner.id)),
    }


def hidden_order(candidate):
    return (-candidate["evidence"]["h6"]["support"], candidate["key"])


def hidden_candidate(record, partner, shas, context):
    h6 = {
        "support": len(shas),
        "confidence": rule_confidence(record, partner, len(shas), context),
        "similarity": shape.similarity(record, partner),
        "commits": [short(sha) for sha in shas],
        "reimplementation": context.reimplements(partner, record) or context.reimplements(record, partner),
    }
    evidence = {"h6": h6, "h7": purity([record.id, partner.id], context)}
    return shape_candidate("hidden_partner", f"{record.id}|{partner.id}", [record, partner], record, evidence)


def with_reading(found, weak):
    rule = READING_BY_NAME[reading_of(found)]
    has_history = not weak and (found["type"] != "hidden_partner" or is_co_change(found["evidence"]["h6"]))
    tier = "static" if rule["tier"] == "history" and not has_history else rule["tier"]
    return {**found, "reading": rule["reading"], "proposed_outcome": rule["outcome"], "tier": tier}


def numbered(found):
    return [{**item, "id": f"S-{number:03d}"} for number, item in enumerate(found, start=1)]


def reading_of(candidate):
    return READING_RULES[candidate["type"]](candidate["evidence"])


def score_of(candidate):
    return SCORES[candidate["type"]](candidate["evidence"])


def unify_reading(evidence):
    h2 = evidence["h2"]
    same_effects = evidence["h4"]["relation"] == "equal"
    same_callees = evidence["h5"]["callee_overlap"] >= config.SAME_DUCK_MIN_CALLEE_OVERLAP
    if same_effects and same_callees and h2["shared"] >= config.SAME_DUCK_MIN_SHARED:
        return "same-duck"
    if not (same_effects and same_callees) and h2["only_a"] + h2["only_b"] > h2["shared"]:
        return "battery-duck"
    return "diverged-twin" if h2["diverged"] else "young-twin"


def split_reading(evidence):
    return "two-jobs" if evidence["h3"]["confirmed"] else "two-shapes"


def flag_reading(evidence):
    return "flag-switch" if evidence["m5"]["literal_call_sites"] else "flag-variable"


def unify_score(evidence):
    return sum(evidence["h2"][key] for key in ("shared", "only_a", "only_b"))


def split_score(evidence):
    return sum(row["exclusive_commits"] for row in evidence["h3"]["components"])


def report_order(found, context):
    records = [context.record(function_id) for function_id in found["functions"]]
    across_files = len({record.path for record in records}) > 1
    lines = sum(map(line_count, records))
    rank = (config.TIER_ORDER.index(found["tier"]), -score_of(found), across_files, lines)
    return (*rank, found["path"], found["start_line"], found["key"])


EVIDENCE_BUILDERS = {"unify": unify_evidence, "split": split_evidence, "pass_through": forwarder_evidence}
READING_RULES = {
    "unify": unify_reading,
    "split": split_reading,
    "flag": flag_reading,
    "hidden_partner": lambda evidence: "hidden-duplicate",
    "entangled": lambda evidence: "entangled",
    "pass_through": lambda evidence: "forwarder",
    "per-type-copy": lambda evidence: "per-type-copy",
}
SCORES = {
    "unify": unify_score,
    "split": split_score,
    "hidden_partner": lambda evidence: evidence["h6"]["support"],
    "flag": lambda evidence: len(evidence["m5"]["literal_call_sites"]),
    "entangled": lambda evidence: len(evidence["m7"]["private_helpers"]),
    "pass_through": lambda evidence: 0 if evidence["m7"]["callers"] == UNKNOWN else evidence["m7"]["callers"],
    "per-type-copy": lambda evidence: len(evidence["per_type"]["copies"]),
}
