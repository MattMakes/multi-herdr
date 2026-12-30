import posixpath
import re
from functools import partial

from comply_lib.text import json_object

FILE_TOOLS = ("Read", "Write", "Edit", "NotebookEdit")
WORK = "/sandbox/work/"
FRONT_MATTER = re.compile(r"---\r?\n(.*?)\n---", re.S)
PATHS_VALUE = re.compile(r"^paths:[ \t]*(.*(?:\n(?:[ \t]+|-[ \t]).*)*)", re.M)
LIST_MARK = re.compile(r"^[ \t]*-[ \t]+", re.M)
FLOW_LIST = re.compile(r"\s*\[(.*)\]\s*", re.S)
PATTERN = re.compile(r"(?:\{[^{}]*\}|[^,\s])+")
BRACES = re.compile(r"\{([^{}]*)\}")
IS_CLEAR = re.compile(r"(?!\*\*$)[\w./*?@+-]+")
WILDCARD = re.compile(r"\*\*/|\*\*|\*|\?|[^*?]+")
WILDCARDS = {"**/": "(?:.*/)?", "**": ".*", "*": "[^/]*", "?": "[^/]"}
WORD_BREAK = re.compile(r"[\s'\"=:;|&<>()]+")


def rule_paths(text):
    front_matter = FRONT_MATTER.match(text)
    value = PATHS_VALUE.search(front_matter[1]) if front_matter else None
    return listed_patterns(value[1]) if value else None


def listed_patterns(value):
    plain = LIST_MARK.sub("", re.sub("[\"']", "", value))
    flow = FLOW_LIST.fullmatch(plain)
    return tuple(PATTERN.findall(flow[1] if flow else plain))


def rule_was_loaded(paths, rule_file, session, calls):
    was_read = any(call.tool == "Read" and touched_file(call) == rule_file for call in calls)
    if was_read or any(path.endswith(f"/{rule_file}") for path in session.loaded_files or ()):
        return True
    is_ruled_out = session.loaded_files is not None and no_call_may_load(paths, rule_file, calls)
    return False if is_ruled_out else None


def no_call_may_load(paths, rule_file, calls):
    patterns = [single for pattern in paths for single in without_braces(pattern)]
    is_clear = patterns and all(map(IS_CLEAR.fullmatch, patterns))
    touched = [touched_file(call) for call in calls if call.tool in FILE_TOOLS]
    return is_clear and not any(map(partial(may_be_covered, [*patterns, rule_file]), [*touched, *named_words(calls)]))


def without_braces(pattern):
    found = BRACES.search(pattern)
    if not found:
        return [pattern]
    choices = [pattern[:found.start()] + choice + pattern[found.end():] for choice in found[1].split(",")]
    return [single for choice in choices for single in without_braces(choice)]


def touched_file(call):
    value = json_object(call.input)
    return project_path(str(value.get("file_path") or value.get("notebook_path") or ""))


def named_words(calls):
    values = [str(value) for call in calls if call.tool not in FILE_TOOLS for value in json_object(call.input).values()]
    return [project_path(word) for value in values for word in WORD_BREAK.split(value) if word]


def project_path(path):
    return posixpath.normpath(path.removeprefix(WORK))


def may_be_covered(patterns, word):
    names_any_file = word == "cd" or "*" in word or "?" in word
    return names_any_file or any(re.fullmatch(f"(?:.*/)?{expression(pattern)}(?:/.*)?", word, re.I) for pattern in patterns)


def expression(pattern):
    parts = WILDCARD.findall(pattern.strip("/"))
    return "".join(WILDCARDS.get(part) or re.escape(part) for part in parts)
