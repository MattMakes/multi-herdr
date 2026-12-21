from collections import Counter, defaultdict
import json

from callers import UNKNOWN
from config import FAMILY_MIN_FUNCTIONS, HISTORY_WEAK_MIN_COMMITS, TEMPLATE_RATIO_REFERENCE

LANE_ORDER = ("A", "S", "C")
LANE_TITLES = {"A": "Lane A: depth", "S": "Lane S: shape", "C": "Lane C: complexity"}
FAMILY_INTRO = [
    "### Shape families",
    "",
    "Functions linked by unify pairs. Young-twin pairs inside a family have no section below.",
    "",
]
TIER_TITLES = {
    "history": "Confirmed or contradicted by history",
    "static": "Static evidence only",
    "low": "Low priority",
}


def render_report(outputs):
    ordered = sorted(outputs, key=lambda output: LANE_ORDER.index(output["lane"]))
    lanes = ", ".join(output["lane"] for output in ordered)
    head = ["# humanize-code report", "", f"- Lanes, in run order: {lanes}", "- Each section is 1 candidate at 1 place. No score sums them.", ""]
    body = [line for output in ordered for line in LANE_RENDERERS[output["lane"]](output)]
    return "\n".join(head + body).rstrip() + "\n"


def shape_lines(sweep2):
    families = shape_families(sweep2["candidates"])
    family_of = family_index(families)
    shown = [candidate for candidate in sweep2["candidates"] if not is_folded(candidate, family_of)]
    return [
        *summary_lines(sweep2, len(shown)),
        *family_lines(families, family_readings(family_of, sweep2["candidates"])),
        *section_lines(shown),
        *dropped_lines(sweep2.get("dropped_pairs", [])),
        *rule_lines(sweep2),
    ]


def dropped_lines(pairs):
    same = [pair for pair in pairs if pair["band"] == "same"]
    rest = len(pairs) - len(same)
    more = [f"- {rest} more pairs under the band same are in dropped_pairs of the sweep2 output"] if rest else []
    rows = [*map(dropped_line, same), *more]
    return ["### Similar pairs that are no candidate", "", *rows, ""] if rows else []


def dropped_line(pair):
    names = f"`{function_name(pair['a'])}` and `{function_name(pair['b'])}`"
    return f"- {names}: similarity {pair['ratio']} (band {pair['band']}); {pair['no_candidate']}"


def depth_lines(output):
    head = [
        f"## {LANE_TITLES['A']}",
        "",
        f"- File: `{output['file']}`",
        f"- Scope: {scope_text(output['scope'])}",
        f"- Candidates: {len(output['candidates'])}",
        "",
    ]
    return head + number_lines(output["numbers"]) + plain_sections(output["candidates"], depth_evidence) + limit_lines(output["notes"])


def number_lines(numbers):
    return ["### Numbers", "", *(f"- {key}: `{compact(value)}`" for key, value in sorted(numbers.items())), ""]


def scope_text(folders):
    return ", ".join(f"`{folder}`" for folder in folders)


def complexity_lines(output):
    severities = Counter(found["evidence"]["severity"] for found in output["candidates"])
    counts = ", ".join(f"{severity} {count}" for severity, count in sorted(severities.items())) or "none"
    head = [f"## {LANE_TITLES['C']}", "", f"- Candidates: {len(output['candidates'])} ({counts})", ""]
    return head + plain_sections(output["candidates"], complexity_evidence)


def plain_sections(candidates, evidence_text):
    return [line for found in candidates for line in plain_section(found, evidence_text)]


def plain_section(found, evidence_text):
    return [
        f"#### {found['id']}. {found['type']}: `{found['function'] or found['path']}`",
        "",
        f"- Where: {place(found)}",
        f"- Reading: {found['reading']}",
        f"- Proposed outcome: {found['proposed_outcome']}",
        *evidence_text(found["evidence"]),
        "",
    ]


def place(found):
    span = found["start_line"] if found["end_line"] in (None, found["start_line"]) else f"{found['start_line']}-{found['end_line']}"
    return f"`{found['path']}` line {span}"


def depth_evidence(evidence):
    return [f"- {key}: `{compact(value)}`" for key, value in sorted(evidence.items())]


def complexity_evidence(evidence):
    size = evidence.get("size")
    size_text = format_size(size) if size else "size not measured"
    value_line = f"- {evidence['metric']}: {evidence['value']}, threshold {evidence['threshold']}, severity {evidence['severity']}; {size_text}"
    return [value_line, *suspect_lines(evidence.get("parser_suspect"))]


def suspect_lines(suspect):
    if not suspect:
        return []
    flat_value = suspect["value_without_extra_levels"]
    return [f"- parser-suspect: the analyser counts each closure line and each expression arm as nesting; without them the value is {flat_value}"]


def compact(value):
    return json.dumps(value, sort_keys=True, separators=(", ", ": "))


def limit_lines(notes):
    return ["### Limits", "", *(f"- {note}" for note in notes), ""]


def family_index(families):
    return {function_id: number for number, members in enumerate(families, start=1) for function_id in members}


def summary_lines(sweep2, shown):
    head = [f"## {LANE_TITLES['S']}", "", f"- Target: `{sweep2['target']}`", f"- Scope: {scope_text(sweep2['scope'])}"]
    count = f"- Candidates: {len(sweep2['candidates'])}, of which {shown} have a section below"
    return head + history_lines(sweep2) + [count, ""]


def history_lines(sweep2):
    history, config = sweep2["history"], sweep2["config"]
    target = history.get(sweep2["target"], {"commits_read": 0, "truncated": False, "wide_skipped": 0})
    return [
        f"- History: {target['commits_read']} commits of the target file; file histories read: {len(history)}",
        *([WEAK_HISTORY_LINE] if sweep2["history_weak"] else []),
        f"- Cut by --max-commits {config['max_commits']}: {cut_files(history)}",
        f"- Commits over {config['wide_commit_files']} source files, skipped for co-change: {target['wide_skipped']}",
    ]


WEAK_HISTORY_LINE = (
    f"- History evidence weak: fewer than {HISTORY_WEAK_MIN_COMMITS} commits of the target file or 1 author. "
    "History readings rank as static evidence."
)


def cut_files(history):
    return ", ".join(f"`{path}`" for path, row in history.items() if row["truncated"]) or "none"


def shape_families(candidates):
    neighbours = unify_neighbours(candidates)
    groups = {frozenset(connected({node}, neighbours)) for node in neighbours}
    families = [sorted(group) for group in groups if len(group) >= FAMILY_MIN_FUNCTIONS]
    return sorted(families, key=lambda members: (-len(members), members[0]))


def unify_neighbours(candidates):
    pairs = [candidate["functions"] for candidate in candidates if candidate["type"] == "unify"]
    links = {(a, b) for a, b in pairs} | {(b, a) for a, b in pairs}
    neighbours = defaultdict(set)
    for node, other in links:
        neighbours[node].add(other)
    return neighbours


def connected(members, neighbours):
    grown = members.union(*(neighbours[node] for node in members))
    return members if grown == members else connected(grown, neighbours)


def section_lines(shown):
    previous = [None] + [candidate["tier"] for candidate in shown]
    return [line for found, tier in zip(shown, previous) for line in tiered_lines(found, tier)]


def tiered_lines(candidate, previous_tier):
    heading = [f"### {TIER_TITLES[candidate['tier']]}", ""] if candidate["tier"] != previous_tier else []
    return heading + candidate_lines(candidate)


def is_folded(candidate, family_of):
    if candidate["type"] != "unify" or candidate["reading"] != "young-twin":
        return False
    a, b = candidate["functions"]
    return family_of.get(a) is not None and family_of.get(a) == family_of.get(b)


def family_readings(family_of, candidates):
    readings = defaultdict(Counter)
    unify = [candidate for candidate in candidates if candidate["type"] == "unify"]
    for candidate in unify:
        readings[family_of.get(candidate["functions"][0])][candidate["reading"]] += 1
    return readings


def family_lines(families, readings):
    sections = [
        line
        for number, members in enumerate(families, start=1)
        for line in family_section(number, members, readings[number])
    ]
    return FAMILY_INTRO + sections if families else []


def family_section(number, members, readings):
    counts = ", ".join(f"{reading} {count}" for reading, count in sorted(readings.items()))
    names = ", ".join(f"`{function_name(member)}`" for member in members)
    return [f"#### Family {number}: {len(members)} functions, {sum(readings.values())} pairs ({counts})", "", names, ""]


def candidate_lines(candidate):
    names = " and ".join(f"`{function_name(function_id)}`" for function_id in candidate["functions"])
    head = [
        f"#### {candidate['id']}. {candidate['reading']}: {candidate['type']} {names}",
        "",
        f"- Where: {place(candidate)}",
        f"- Proposed outcome: {candidate['proposed_outcome']}",
    ]
    return head + evidence_lines(candidate["evidence"]) + [""]


def evidence_lines(evidence):
    keys = [key for key in sorted(evidence) if key in EVIDENCE_FORMATS]
    return [f"- {key.upper()}: {EVIDENCE_FORMATS[key](evidence[key])}" for key in keys]


def function_name(function_id):
    return function_id.split("::", 1)[1]


def format_m1(value):
    alpha = "equal after local renames" if value["alpha_equal"] else "not equal after local renames"
    return f"alpha hash {alpha}; similarity {value['ratio']} (band {value['band']})"


def format_m2(value):
    return (
        f"{value['holes']} holes: {value['data_holes']} data, {value['structural_holes']} structural; "
        f"template ratio {value['template_ratio']} (Wrangler reference {TEMPLATE_RATIO_REFERENCE})"
    )


def format_m3(value):
    return "same signature bucket" if value["same_bucket"] else "different signature buckets"


def format_m4(value):
    parts = [f"statements {row['statements']} use {', '.join(row['names']) or 'no local names'}" for row in value["components"]]
    return f"{len(parts)} components: " + "; ".join(parts)


def format_m5(value):
    sites = ", ".join(f"`{site['path']}` line {site['line']} passes {site['value']}" for site in value["literal_call_sites"])
    return f"flag `{value['param']}` used in {value['uses']} conditions; literal call sites: {sites or 'none'}"


def format_m6(value):
    return (
        f"effects a {effect_text(value['a'])}, b {effect_text(value['b'])}"
        if isinstance(value, dict)
        else f"effects {effect_text(value)}"
    )


def effect_text(effects):
    return "{" + ", ".join(effects) + "}"


def format_m7(value):
    return (
        "private single-caller helpers: " + ", ".join(f"`{function_name(h)}`" for h in value["private_helpers"])
        if "private_helpers" in value
        else f"{caller_text(value)}; forwards to {', '.join(value['forwards_to'])}"
    )


def caller_text(value):
    counted = (
        "callers unknown: a method of this name is called on a receiver whose type is not known"
        if value["callers"] == UNKNOWN
        else f"{value['callers']} callers in the {value['searched']}"
    )
    return f"{counted}, and {value['test_callers']} in test code"


def format_h1(value):
    return "; ".join(
        f"`{function_name(function_id)}` changed in {row['changes']} commits, first seen {row['first_seen'] or 'before the history read'}"
        for function_id, row in sorted(value.items())
    )


def format_h2(value):
    return (
        f"shared {value['shared']}, only a {value['only_a']}, only b {value['only_b']}; "
        f"confidence a {value['confidence_a']}, b {value['confidence_b']}; age {value['age_commits']} commits"
        f"{drift_text(value['diverged'])}"
    )


def drift_text(rows):
    drifted = ", ".join(f"{row['changed']} alone in {row['commit']} ({row['ratio_before']} to {row['ratio_after']})" for row in rows)
    return f"; drifted apart: {drifted}" if rows else ""


def format_h3(value):
    parts = [component_text(row) for row in value["components"]]
    verdict = "confirmed" if value["confirmed"] else "not confirmed"
    return f"{verdict}; " + "; ".join(parts)


def component_text(row):
    names = ", ".join(f"`{name}`" for name in row["other_files"])
    others = f" (also touched {names})" if names else ""
    return f"statements {row['statements']}: {row['exclusive_commits']} exclusive commits{others}"


def format_h4(value):
    more = f"; {value['more_effects']} has more effects" if value["more_effects"] else ""
    differ = f"; differ in {effect_text(value['differ'])}" if value["differ"] else ""
    return f"effect relation {value['relation']}: a {effect_text(value['a'])}, b {effect_text(value['b'])}{more}{differ}"


def format_h5(value):
    reimplementation = "; 1 calls 80% or more of the helpers of the other: a reimplementation signal" if value["reimplementation"] else ""
    return f"callee overlap {value['callee_overlap']}{reimplementation}"


def format_h6(value):
    reimplementation = "; it calls the same helpers: a reimplementation signal" if value["reimplementation"] else ""
    rule = value["confidence"]
    return (
        f"support {value['support']} commits; confidence {rule['a_to_b']} (a to b), {rule['b_to_a']} (b to a); "
        f"similarity {value['similarity']}{reimplementation}"
    )


def format_h7(value):
    return PURE_TEXT if value["pure"] else "direct effects found: no property test of the pair"


def format_sameness(value):
    return f"rung {value['rung']} of {value['of']} ({value['name']}). The ladder never proves that 2 functions are equivalent"


PURE_TEXT = (
    "pure: no direct effect found by the M6 patterns, which does not prove purity. "
    "A property test can run both on generated input and shrink a failure. It finds a counterexample or finds none"
)


def format_size(value):
    return f"{value['lines']} lines, rank {value['rank']} of {value['of']} functions in the file by lines"


def format_per_type(value):
    copies = ", ".join(f"`{function_name(copy)}`" for copy in value["copies"])
    return f"`{value['trait']}` method copied in {copies}; the holes are only type names"


def rule_lines(sweep2):
    lines = ["### Reading rules", "", "| reading | candidate | rule | proposed outcome |", "|---|---|---|---|"]
    lines += [f"| {r['reading']} | {r['type']} | {r['rule']} | {r['outcome']} |" for r in sweep2["rules"]]
    return lines + ["", *RULE_CAVEATS, ""] + limit_lines(sweep2["notes"])


RULE_CAVEATS = [
    "Base rate: in Java overrides the effect sets differ in most pairs (Maddox 2018). An effect difference is a reason to look, not a verdict.",
    "",
    "These readings are heuristics. No study validates them as a combined score.",
]


EVIDENCE_FORMATS = {
    "m1": format_m1,
    "m2": format_m2,
    "m3": format_m3,
    "m4": format_m4,
    "m5": format_m5,
    "m6": format_m6,
    "m7": format_m7,
    "h1": format_h1,
    "h2": format_h2,
    "h3": format_h3,
    "h4": format_h4,
    "h5": format_h5,
    "h6": format_h6,
    "h7": format_h7,
    "per_type": format_per_type,
    "sameness": format_sameness,
    "size": format_size,
}

LANE_RENDERERS = {"A": depth_lines, "S": shape_lines, "C": complexity_lines}
