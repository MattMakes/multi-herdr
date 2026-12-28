import re

FENCE = re.compile(r"(?ms)^[ \t]*```.*?^[ \t]*```[ \t]*$")
STARTS_A_BLOCK = re.compile(r"\s*(?:[-*+]\s|\d+[.)]\s|\[\d+\]\s|\|)")
TABLE_RULE = re.compile(r"\s*\|[\s:|-]*-[\s:|-]*$")
CITATION = re.compile(r"\[\d+(?:\s*[,–-]\s*\d+)*\]")
ENTRY = re.compile(r"(?:[-*+]\s+)?\[?(\d+)[\].)]")
ADDRESS = re.compile(r"https?://[^\s<>()\[\]|\"'`]+")


def sections(text):
    parts = re.split(r"(?m)^## +(.*)$", FENCE.sub("", text))
    return {title_of(heading): body for heading, body in zip(parts[1::2], parts[2::2])}


def title_of(heading):
    return re.sub(r"^\d+[.)]\s*", "", heading.strip(" #*")).lower()


def blocks(body):
    found, is_open = [], False
    for line in body.splitlines():
        text = line.strip()
        if TABLE_RULE.match(line):
            del found[-1:]
        elif is_open and text and not STARTS_A_BLOCK.match(line):
            found[-1] += f" {text}"
            continue
        elif text and not text.startswith("#"):
            found.append(text)
        is_open = bool(text) and not text.startswith(("|", "#"))
    return found


def rows(body):
    lines = [block for block in blocks(body) if block.startswith("|")]
    return [[cell.strip(" *`") for cell in line.strip("|").split("|")] for line in lines]


def cited(text):
    return {number for found in CITATION.findall(text) for number in numbers_of(found)}


def numbers_of(citation):
    parts = [re.findall(r"\d+", part) for part in citation.split(",")]
    return {number for ends in parts for number in range(int(ends[0]), int(ends[-1]) + 1)}


def without_references(text):
    return CITATION.sub("", ADDRESS.sub("", text))


def entries(body):
    numbered = [(ENTRY.match(block), block) for block in blocks(body)]
    return {int(number[1]): block for number, block in numbered if number}


def addresses(text):
    return {plain(address) for address in ADDRESS.findall(text)}


def plain(address):
    bare = re.sub(r"^https?://(?:www\.)?", "", address.partition("#")[0].rstrip(".,;:/"))
    host, slash, path = bare.partition("/")
    return host.lower() + slash + path
