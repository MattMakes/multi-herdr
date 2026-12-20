from collections import Counter

from config import FAMILY_MIN_FUNCTIONS

TIER_TITLES = {
    "history": "Confirmed or contradicted by history",
    "static": "Static evidence only",
    "low": "Low priority",
}


def render_report(sweep2):
    families = shape_families(sweep2["candidates"])
    family_of = {function_id: number for number, members in enumerate(families, start=1) for function_id in members}
    shown = [c for c in sweep2["candidates"] if not is_folded(c, family_of)]
    lines = [f"# humanize-code report: `{sweep2['target']}`", ""]
    lines += summary_lines(sweep2, len(shown))
    lines += family_lines(families, family_of, sweep2["candidates"])
    current_tier = None
    for number, candidate in enumerate(shown, start=1):
        if candidate["tier"] != current_tier:
            current_tier = candidate["tier"]
            lines += [f"## {TIER_TITLES[current_tier]}", ""]
        lines += candidate_lines(number, candidate)
    lines += rule_lines(sweep2["rules"]) + note_lines(sweep2)
    return "\n".join(lines).rstrip() + "\n"


def summary_lines(sweep2, shown):
    history = sweep2["history"]
    target = history.get(sweep2["target"], {"commits_read": 0, "truncated": False})
    cut = [f"`{path}`" for path, row in history.items() if row["truncated"]]
    return [
        f"- Scope: {', '.join(f'`{folder}`' for folder in sweep2['scope'])}",
        f"- History: {target['commits_read']} commits of the target file; file histories read: {len(history)}",
        f"- Cut by --max-commits {sweep2['config']['max_commits']}: {', '.join(cut) or 'none'}",
        f"- Candidates: {len(sweep2['candidates'])}, of which {shown} have a section below",
        "",
    ]


def shape_families(candidates):
    neighbours = {}
    for candidate in candidates:
        if candidate["type"] == "unify":
            a, b = candidate["functions"]
            neighbours.setdefault(a, set()).add(b)
            neighbours.setdefault(b, set()).add(a)
    families, seen = [], set()
    for start in sorted(neighbours):
        if start in seen:
            continue
        members, frontier = {start}, [start]
        while frontier:
            for other in neighbours[frontier.pop()] - members:
                members.add(other)
                frontier.append(other)
        seen |= members
        if len(members) >= FAMILY_MIN_FUNCTIONS:
            families.append(sorted(members))
    return sorted(families, key=lambda members: (-len(members), members[0]))


def is_folded(candidate, family_of):
    if candidate["type"] != "unify" or candidate["reading"] != "young-twin":
        return False
    a, b = candidate["functions"]
    return family_of.get(a) is not None and family_of.get(a) == family_of.get(b)


def family_lines(families, family_of, candidates):
    if not families:
        return []
    lines = ["## Shape families", "", "Functions linked by unify pairs. Young-twin pairs inside a family have no section below.", ""]
    for number, members in enumerate(families, start=1):
        readings = Counter(
            c["reading"] for c in candidates if c["type"] == "unify" and family_of.get(c["functions"][0]) == number
        )
        counts = ", ".join(f"{reading} {count}" for reading, count in sorted(readings.items()))
        names = ", ".join(f"`{function_name(member)}`" for member in members)
        lines += [f"### Family {number}: {len(members)} functions, {sum(readings.values())} pairs ({counts})", "", names, ""]
    return lines


def candidate_lines(number, candidate):
    names = " and ".join(f"`{function_name(function_id)}`" for function_id in candidate["functions"])
    lines = [
        f"### {number}. {candidate['reading']}: {candidate['type']} {names}",
        "",
        f"- Where: `{candidate['path']}` line {candidate['line']}",
        f"- Proposed outcome: {candidate['outcome']}",
    ]
    for key in sorted(candidate["evidence"]):
        formatter = EVIDENCE_FORMATS.get(key)
        if formatter:
            lines.append(f"- {key.upper()}: {formatter(candidate['evidence'][key])}")
    return lines + [""]


def function_name(function_id):
    return function_id.split("::", 1)[1]


def format_m1(value):
    return f"similarity {value['ratio']} (band {value['band']})"


def format_m2(value):
    return (
        f"{value['holes']} holes: {value['data_holes']} data, {value['structural_holes']} structural; "
        f"template ratio {value['template_ratio']}"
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
    if isinstance(value, dict):
        return f"effects a {effect_text(value['a'])}, b {effect_text(value['b'])}"
    return f"effects {effect_text(value)}"


def effect_text(effects):
    return "{" + ", ".join(effects) + "}"


def format_m7(value):
    if "private_helpers" in value:
        return "private single-caller helpers: " + ", ".join(f"`{function_name(h)}`" for h in value["private_helpers"])
    return f"{value['callers']} callers; forwards to {', '.join(value['forwards_to'])}"


def format_h1(value):
    return "; ".join(
        f"`{function_name(function_id)}` changed in {row['changes']} commits, first seen {row['first_seen'] or 'before the history read'}"
        for function_id, row in sorted(value.items())
    )


def format_h2(value):
    return (
        f"shared {value['shared']}, only a {value['only_a']}, only b {value['only_b']}; "
        f"confidence a {value['confidence_a']}, b {value['confidence_b']}; age {value['age_commits']} commits"
    )


def format_h3(value):
    parts = []
    for row in value["components"]:
        others = f" (also touched {', '.join(f'`{name}`' for name in row['other_files'])})" if row["other_files"] else ""
        parts.append(f"statements {row['statements']}: {row['exclusive_commits']} exclusive commits{others}")
    verdict = "confirmed" if value["confirmed"] else "not confirmed"
    return f"{verdict}; " + "; ".join(parts)


def format_h4(value):
    return f"effect relation {value['relation']}: a {effect_text(value['a'])}, b {effect_text(value['b'])}"


def format_h5(value):
    return f"callee overlap {value['callee_overlap']}"


def format_h6(value):
    return f"changed together in {value['shared']} commits with similarity {value['similarity']}"


def format_h7(value):
    return "pure: a differential test can compare them" if value["pure"] else "has effects: no differential test"


def rule_lines(rules):
    lines = ["## Reading rules", "", "| reading | candidate | rule | proposed outcome |", "|---|---|---|---|"]
    lines += [f"| {r['reading']} | {r['type']} | {r['rule']} | {r['outcome']} |" for r in rules]
    return lines + [""]


def note_lines(sweep2):
    return ["## Limits", ""] + [f"- {note}" for note in sweep2["notes"]] + [""]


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
}
