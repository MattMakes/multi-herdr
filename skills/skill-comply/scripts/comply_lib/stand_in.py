import re

from comply_lib.text import head_tail

UNKNOWN = re.compile(r"SIMULATED: the \w+ stand-in does not know: (?!\w+ %s)(.*)")


def unknown_calls(events):
    outputs = [event.output for event in events if event.tool == "Bash"]
    found = [head_tail(match[1].strip(), 80, 0) for output in outputs for match in UNKNOWN.finditer(output)]
    return list(dict.fromkeys(found))
