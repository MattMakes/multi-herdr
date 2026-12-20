#!/usr/bin/env python3
import argparse
from collections import Counter
from dataclasses import asdict, dataclass, replace
import hashlib
import json
from pathlib import Path
import re
import sys

START = "<!-- humanize-code:lessons:start -->"
END = "<!-- humanize-code:lessons:end -->"
HEADING = "## Lessons"
KEYS_INDEX = re.compile(r"^## Child KEYS Index[ \t]*$", re.M)
DEFAULT_MAX = 12
MIN_SEEN = 2
MAX_WORDS = 20
MAX_EXAMPLE_LINES = 12
KINDS = ("do", "do-not")
LANES = ("A", "S", "C")
KEBAB = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")
CANDIDATE = re.compile(r"[A-Z]-[0-9]+")
LANGUAGE = re.compile(r"[a-z0-9+#-]+")
IDENTIFIER = re.compile(r"`|::|/|\w\(|\b\w+_\w+|\b\w+\.\w+|[a-z][A-Z]")
NOT_VERBS = frozenset(
    "a an the this that these those each every all any some no it its we you they i our your "
    "if when while because always never functions code".split()
)
EM_DASH = "\u2014"
BLOCK = re.compile(
    r"<!-- lesson (?P<id>\S+) runs (?P<runs>\S+) -->\n"
    r"### (?P<rule>.+)\n\n"
    r"(?P<why>.+) \(seen (?P<seen>[0-9]+) times?\)\n\n"
    r"Check: (?P<check>.+)\n\n"
    r"Bad:\n\n```(?P<language>\S+)\n(?P<bad>[\s\S]*?)\n```\n\n"
    r"Good:\n\n```(?P=language)\n(?P<good>[\s\S]*?)\n```\n"
)


BLOCK_TEMPLATE = """<!-- lesson {id} runs {runs} -->
### {rule}

{why} (seen {seen} {times})

Check: {check}

Bad:

```{language}
{bad}
```

Good:

```{language}
{good}
```"""
UNREADABLE = (OSError, UnicodeDecodeError, json.JSONDecodeError)


class LessonError(Exception):
    def __init__(self, problems):
        super().__init__("\n".join(problems))


@dataclass(frozen=True)
class Entry:
    id: str
    rule: str
    why: str
    bad: str
    good: str
    language: str
    seen: int
    check: str
    runs: tuple


def main(argv=None):
    args = parse_args(argv)
    with ExitCode() as exit_code:
        exit_code.value = args.command(args)
    return exit_code.value


class ExitCode:
    value = 1

    def __enter__(self):
        return self

    def __exit__(self, kind, error, trace):
        return isinstance(error, (LessonError, *UNREADABLE)) and report(error)


def report(error):
    print(error if isinstance(error, LessonError) else f"file-format: {error}")
    return True


def parse_args(argv):
    parser = argparse.ArgumentParser(prog="lessons.py", description="Check lessons.json and merge it into an AGENTS.md.")
    commands = parser.add_subparsers(dest="name", required=True)
    add_command(commands, "check", check_command, "print 1 line per problem and exit 1 when there is one")
    merge = add_command(commands, "merge", merge_command, "write the lessons section into an AGENTS.md")
    merge.add_argument("--agents", required=True)
    merge.add_argument("--max", type=positive_count, default=DEFAULT_MAX)
    merge.add_argument("--include-seen-once", action="store_true", help="also take lessons seen fewer than 2 times")
    add_command(commands, "render", render_command, "print the lessons section")
    return parser.parse_args(argv)


def add_command(commands, name, handler, summary):
    command = commands.add_parser(name, help=summary)
    command.add_argument("--lessons", required=True)
    command.set_defaults(command=handler)
    return command


def positive_count(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError("must be 1 or more")
    return value


def check_command(args):
    load_checked(args.lessons)
    return 0


def render_command(args):
    entries = combine([], entries_from(load_checked(args.lessons)), None)
    print(render_section(entries))
    return 0


def merge_command(args):
    incoming = entries_from(load_checked(args.lessons))
    path = Path(args.agents)
    text = read_text(path)
    taken = seen_enough(incoming, existing_entries(text), args.include_seen_once)
    print_left_out([entry for entry in incoming if entry not in taken])
    merged = merge_text(text, taken, args.max) if taken else text
    if merged != text:
        path.write_bytes(merged.encode("utf-8"))
    return 0


def print_left_out(entries):
    sys.stdout.write("".join(f"{entry.id}: seen-below-{MIN_SEEN}: seen {entry.seen}; --include-seen-once takes it\n" for entry in entries))


def existing_entries(text):
    span = section_span(text)
    return [] if span is None else parse_section(text[span[0] : span[1]])


def seen_enough(incoming, existing, include_seen_once):
    known = {entry.id: entry.seen for entry in existing}
    return [entry for entry in incoming if include_seen_once or entry.seen + known.get(entry.id, 0) >= MIN_SEEN]


def read_text(path):
    return path.read_bytes().decode("utf-8")


def load_checked(path):
    items = load_items(path)
    problems = check_lessons(items)
    if problems:
        raise LessonError(problems)
    return items


def load_items(path):
    data = json.loads(read_text(Path(path)))
    if not isinstance(data, dict) or not isinstance(data.get("lessons"), list):
        raise LessonError([f'{path}: file-format: the top level must be {{"lessons": [...]}}'])
    return data["lessons"]


def check_lessons(items):
    problems = []
    for index, item in enumerate(items):
        problems += [f"{label(item, index)}: {problem}" for problem in check_lesson(item)]
    ids = Counter(item["id"] for item in items if has_text_id(item))
    problems += [f"{lesson_id}: id-unique: the id appears {count} times" for lesson_id, count in sorted(ids.items()) if count > 1]
    return problems


def has_text_id(item):
    return isinstance(item, dict) and isinstance(item.get("id"), str)


def label(item, index):
    return item["id"] if has_text_id(item) else f"#{index + 1}"


def check_lesson(item):
    return field_type_problems(item) or content_problems(item)


def content_problems(item):
    checks = (id_problems, rule_problems, why_problems, example_problems, kind_problems, candidate_problems, check_problems, em_dash_problems)
    return [problem for check in checks for problem in check(item)]


def field_type_problems(item):
    return misfit_fields(item) if isinstance(item, dict) else ["field-type: a lesson must be an object"]


def misfit_fields(item):
    return [f"field-type: {name} must be {expected}" for name, (fits, expected) in FIELDS.items() if not fits(item.get(name))]


def is_text(value):
    return isinstance(value, str)


def is_text_list(value):
    return isinstance(value, list) and all(isinstance(element, str) for element in value)


def is_lane_list(value):
    return isinstance(value, list) and all(element in LANES for element in value)


def is_language(value):
    return isinstance(value, str) and LANGUAGE.fullmatch(value) is not None


def is_positive_count(value):
    return type(value) is int and value >= 1


FIELDS = {
    "id": (is_text, "a string"),
    "rule": (is_text, "a string"),
    "kind": (is_text, "a string"),
    "why": (is_text, "a string"),
    "bad": (is_text, "a string"),
    "good": (is_text, "a string"),
    "language": (is_language, "1 lowercase word"),
    "lanes": (is_lane_list, "a list of A, S or C"),
    "candidates": (is_text_list, "a list of strings"),
    "seen": (is_positive_count, "an integer of 1 or more"),
    "check": (is_text, "a string"),
}


def id_problems(item):
    return [] if KEBAB.fullmatch(item["id"]) else ["id-kebab-case: id must be kebab-case"]


def rule_problems(item):
    rule = item["rule"]
    failures = [
        (not starts_with_verb(rule), 'rule-starts-with-verb: rule must start with a verb or with "Do not"'),
        (IDENTIFIER.search(rule) is not None, "rule-names-no-identifier: rule must name no file, function or type"),
        (contradicts_kind(rule, item["kind"]), 'rule-matches-kind: a do-not rule starts with "Do not", a do rule does not'),
    ]
    return sentence_problems("rule", rule) + [message for failed, message in failures if failed]


def contradicts_kind(rule, kind):
    return kind in KINDS and rule.startswith("Do not ") != (kind == "do-not")


def starts_with_verb(rule):
    first = rule.split(" ", 1)[0]
    return rule.startswith("Do not ") or (first[:1].isupper() and first.lower() not in NOT_VERBS)


def why_problems(item):
    return sentence_problems("why", item["why"])


def sentence_problems(name, text):
    problems = []
    if not is_one_sentence(text):
        problems.append(f"{name}-one-sentence: {name} must be 1 line with 1 sentence that ends with . ! or ?")
    words = len(text.split())
    if words > MAX_WORDS:
        problems.append(f"{name}-max-words: {name} has {words} words, the limit is {MAX_WORDS}")
    return problems


def is_one_sentence(text):
    return text.strip() == text and text[-1:] in (".", "!", "?") and re.search(r"[.!?]\s", text) is None


def example_problems(item):
    problems = example_text_problems("bad", item["bad"]) + example_text_problems("good", item["good"])
    if item["bad"].strip() == item["good"].strip():
        problems.append("examples-differ: bad and good must differ")
    return problems


def example_text_problems(name, text):
    problems = []
    lines = text.strip("\n").split("\n")
    if not text.strip() or len(lines) > MAX_EXAMPLE_LINES:
        problems.append(f"example-lines: {name} must have 1 to {MAX_EXAMPLE_LINES} lines")
    if any(line.lstrip().startswith("```") for line in lines):
        problems.append(f"example-no-fence: {name} must hold no code fence")
    return problems


def kind_problems(item):
    return [] if item["kind"] in KINDS else ["kind-value: kind must be do or do-not"]


def candidate_problems(item):
    candidates = item["candidates"]
    if candidates and all(CANDIDATE.fullmatch(candidate) for candidate in candidates):
        return []
    return ["candidates-present: candidates must name 1 or more candidate ids such as S-004"]


def check_problems(item):
    check = item["check"]
    if check.strip() and check.strip() == check and "\n" not in check:
        return []
    return ["check-present: check must be 1 line that names the lint, guard row or horch rules check that enforces the lesson, or none"]


def em_dash_problems(item):
    fields = sorted(name for name, value in item.items() if EM_DASH in json.dumps(value, ensure_ascii=False))
    return [f"no-em-dash: {name} holds an em dash" for name in fields]


def entries_from(items):
    return [entry_from(item) for item in items]


def entry_from(item):
    return Entry(
        id=item["id"],
        rule=item["rule"],
        why=item["why"],
        bad=item["bad"].strip("\n"),
        good=item["good"].strip("\n"),
        language=item["language"],
        seen=item["seen"],
        check=item["check"],
        runs=(fingerprint(item),),
    )


def fingerprint(item):
    canonical = json.dumps(item, sort_keys=True, ensure_ascii=False)
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()[:12]


def merge_text(text, incoming, maximum):
    span = section_span(text)
    if span is None:
        return insert_section(text, render_section(combine([], incoming, maximum)))
    start, end = span
    existing = parse_section(text[start:end])
    return text[:start] + render_section(combine(existing, incoming, maximum)) + text[end:]


def section_span(text):
    starts, ends = text.count(START), text.count(END)
    if starts == ends == 0:
        return None
    start, end = text.find(START), text.find(END)
    if starts != 1 or ends != 1 or end < start:
        raise LessonError(["markers: the file must hold 1 start marker and then 1 end marker"])
    return start, end + len(END)


def insert_section(text, section):
    heading = KEYS_INDEX.search(text)
    if heading:
        return text[: heading.start()] + section + "\n\n" + text[heading.start() :]
    return text + separator_before_end(text) + section + "\n"


def separator_before_end(text):
    trailing_newlines = len(text) - len(text.rstrip("\n"))
    return "\n" * max(0, 2 - trailing_newlines) if text else ""


def parse_section(section):
    entries = [entry_from_match(match) for match in BLOCK.finditer(section)]
    if render_section(entries) != section:
        raise LessonError(["section-format: the lessons section differs from what lessons.py writes; restore it or remove it"])
    return entries


def entry_from_match(match):
    return Entry(
        id=match["id"],
        rule=match["rule"],
        why=match["why"],
        bad=match["bad"],
        good=match["good"],
        language=match["language"],
        seen=int(match["seen"]),
        check=match["check"],
        runs=tuple(match["runs"].split(",")),
    )


def combine(existing, incoming, maximum):
    by_id = {entry.id: entry for entry in existing}
    for entry in incoming:
        by_id[entry.id] = absorb(by_id[entry.id], entry) if entry.id in by_id else entry
    return sorted(by_id.values(), key=rank)[:maximum]


def rank(entry):
    return (-entry.seen, entry.id)


def absorb(known, entry):
    already_merged = entry.runs[0] in known.runs
    return known if already_merged else replace(known, seen=known.seen + entry.seen, runs=tuple(sorted(known.runs + entry.runs)))


def render_section(entries):
    blocks = [render_entry(entry) + "\n" for entry in entries]
    return "\n".join([START, HEADING, "", *blocks, END])


def render_entry(entry):
    times = "time" if entry.seen == 1 else "times"
    return BLOCK_TEMPLATE.format(**{**asdict(entry), "runs": ",".join(entry.runs), "times": times})


if __name__ == "__main__":
    sys.exit(main())
