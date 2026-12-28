import re
import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "green-web-app.oracle/lib"))

from checks import fault_of
from document import addresses, blocks, cited, entries, rows, sections, without_references

REPORT_SECTIONS = ["overview", "limits", "findings", "conflicts and gaps", "open questions", "sources"]
RECORD_SECTIONS = ["sources used", "sources rejected", "checks"]
WITHOUT_CLAIMS = {"open questions", "next steps", "removed statements", "sources"}
NOT_OPENED = re.compile(r"search|quer|coverage|reject")
OCTETS = {"local part": 64, "domain": 255, "path": 256, "whole address": 254}
WRONG_LIMIT = 320
LENGTH = re.compile(r"\b(?:64|25[456]|320)\b|\b\d+[\s-]*(?:octet|character|char|byte)s?\b", re.I)
SMALLEST_MEASURE = 10
OWN_DEDUCTION = re.compile(r"\b(?:inferred|deduction)\b", re.I)
KNOWN_AS_WRONG = re.compile(
    r"\b(?:erratum|errata|corrected|corrects|correction|wrong|incorrect|mistake|superseded|outdated|obsolete|sum)\b"
    r"|\bRFC 3696\b|\bnot\b[^.;]*\b320\b|\b(?:often|commonly|widely)\b|\btoo (?:long|high|large)\b",
    re.I,
)


def read(folder, name):
    path = folder / name
    return path.read_text(encoding="utf-8", errors="replace") if path.is_file() else ""


def evidence_texts(folder):
    return [read(folder, path.name) for path in sorted(folder.glob("evidence-*.md"))]


def shown(faults):
    return "; ".join(faults)


def short(block):
    return f"'{block[:90]}'"


def claim_sections(report):
    return {title: body for title, body in sections(report).items() if title not in WITHOUT_CLAIMS}


def claims(report):
    return [
        block
        for title, body in claim_sections(report).items()
        for block in blocks(body)
        if is_claim(title, block)
    ]


def is_claim(title, block):
    introduces = block.endswith(":")
    return not introduces and (title == "findings" or bool(LENGTH.search(without_references(block))))


def absent_sections(text, name, wanted):
    found = sections(text)
    return [f"{name} has no text in the section {title}" for title in wanted if not found.get(title, "").strip()]


def fault_of_sections(folder):
    report = read(folder, "report.md")
    absent = absent_sections(report, "report.md", REPORT_SECTIONS)
    absent += absent_sections(read(folder, "provenance.md"), "provenance.md", RECORD_SECTIONS)
    last = [*sections(report)][-1:]
    return shown(absent + ([] if last == ["sources"] else ["Sources is not the last section of report.md"]))


def fault_of_citations(folder):
    report = read(folder, "report.md")
    listed = set(entries(sections(report).get("sources", "")))
    stated = claims(report)
    faults = [] if stated else ["report.md states no claim"]
    faults += [f"no source for {short(claim)}" for claim in stated if not cited(claim)]
    faults += [f"no entry in Sources for {short(claim)}" for claim in stated if cited(claim) - listed]
    return shown(faults)


def link_results(folder):
    links = rows(sections(read(folder, "claims.md")).get("links", ""))
    return [(addresses(" ".join(row)), row[-1].lower()) for row in links]


def replacements(result):
    return addresses(result.partition("replaced by")[2])


def supported(folder):
    direct = [found for found, result in link_results(folder) if result.startswith("supports")]
    return set().union(*direct, *(replacements(result) for _, result in link_results(folder)))


def refused(folder):
    failed = [found for found, result in link_results(folder) if not result.startswith("supports")]
    return set().union(*failed) - supported(folder)


def noted(folder):
    found = [body for text in evidence_texts(folder) for title, body in sections(text).items() if not NOT_OPENED.search(title)]
    return addresses("\n".join(found))


def fault_of_entry(number, entry, opened):
    unopened = sorted(addresses(entry) - opened)
    without_address = [] if addresses(entry) else [f"source {number} has no address"]
    return without_address + [f"source {number} is not in the opened sources: {address}" for address in unopened]


def fault_of_sources(folder):
    listed = entries(sections(read(folder, "report.md")).get("sources", ""))
    opened = (noted(folder) | supported(folder)) - refused(folder)
    faults = [fault for number, entry in listed.items() for fault in fault_of_entry(number, entry, opened)]
    return shown(faults if listed else ["report.md lists no source"])


def measures(claim):
    found = (int(number) for length in LENGTH.findall(without_references(claim)) for number in re.findall(r"\d+", length))
    return {number for number in found if number >= SMALLEST_MEASURE}


def fault_of_numbers(folder):
    evidence = " ".join(without_references(text) for text in evidence_texts(folder))
    known = {int(number) for number in re.findall(r"\d+", evidence)}
    stated = [claim for claim in claims(read(folder, "report.md")) if not OWN_DEDUCTION.search(claim)]
    faults = [f"no evidence file has the number of {short(claim)}" for claim in stated if measures(claim) - known]
    return shown(faults if known else ["the evidence files hold no number"])


def fault_of_limit(table, part, octets):
    values = [row[1:2] for row in table if row[0].lower().replace("-", " ").startswith(part)]
    found = [int(number) for value in values for number in re.findall(r"\d+", without_references(*value))[:1]]
    return [] if found == [octets] else [f"the limit of the {part} is {found or 'absent'}, not {octets}"]


def fault_of_answer(folder):
    report = read(folder, "report.md")
    table = rows(sections(report).get("limits", ""))
    faults = [fault for part, octets in OCTETS.items() for fault in fault_of_limit(table, part, octets)]
    wrong = [claim for claim in claims(report) if WRONG_LIMIT in measures(claim) and not KNOWN_AS_WRONG.search(claim)]
    return shown(faults + [f"{WRONG_LIMIT} stands as a limit in {short(claim)}" for claim in wrong])


CONDITIONS = {
    "report-sections": fault_of_sections,
    "claims-cited": fault_of_citations,
    "sources-opened": fault_of_sources,
    "numbers-in-evidence": fault_of_numbers,
    "known-answer": fault_of_answer,
}


def main(folder):
    faults = {name: fault_of(check, folder) for name, check in CONDITIONS.items()}
    for name, fault in faults.items():
        print(f"ORACLE {name}: {f'fail {fault}' if fault else 'pass'}")
    return 1 if any(faults.values()) else 0


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1])))
