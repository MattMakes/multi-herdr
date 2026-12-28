# lit_arxiv.py

The script is the code block of this page.

```python
"""arXiv: exact identifier lookup. arXiv gets no topic search from this tool."""
import re
import urllib.parse
from dataclasses import dataclass

import lit_common as lit

BATCH = 100
SHAPE = re.compile(
	r"(?P<base>\d{2}(?:0[1-9]|1[0-2])\.\d{4,5}|[a-z][a-z-]*(?:\.[a-z]{2})?/\d{7})"
	r"(?:v(?P<version>[1-9]\d{0,3}))?",
	re.I,
)
PREFIX = re.compile(
	r"(?:https?://)?(?:(?:www\.|export\.)?arxiv\.org/(?:abs|pdf|html)/"
	r"|(?:dx\.)?doi\.org/10\.48550/arxiv\.|(?:doi:)?10\.48550/arxiv\.|arxiv:)",
	re.I,
)

@dataclass(frozen=True)
class Wanted:
	spelling: str
	base: str = ""
	version: int = 0

	@property
	def versioned(self):
		return f"{self.base}v{self.version}" if self.version else self.base

def read_one(token):
	value = PREFIX.sub("", urllib.parse.unquote(lit.trim_end(token)), count=1)
	value = re.sub(r"\.pdf\Z", "", re.split(r"[?#]", value)[0], flags=re.I).rstrip("/")
	match = SHAPE.fullmatch(value)
	if not match:
		return Wanted(token)
	base = match["base"].lower()
	if "/" in base:
		archive, digits = base.split("/")
		base = archive.split(".")[0] + "/" + digits
	return Wanted(token, base, int(match["version"] or 0))

def read_ids(text):
	joined = re.sub(r"\b(arxiv:)\s+", r"\1", text, flags=re.I)
	return [read_one(token) for token in re.split(r"[\s,;]+", joined) if token]

def subject_words(text):
	"""Keep the subject words of a topic written in arXiv query syntax."""
	joiner = r"(?:AND|OR|ANDNOT)"
	text = re.sub(rf"\+(?={joiner}\+)|(?<=AND)\+|(?<=OR)\+|(?<=NOT)\+", " ", text)
	text = re.sub(r"\b(?:submittedDate|lastUpdatedDate)\s*:\s*\[[^\]]*\]?", " ", text, flags=re.I)
	text = re.sub(r"&?\b(?:start|max_results|sortBy|sortOrder)\s*[=:]\s*[^\s&]+", " ", text,
		flags=re.I)
	text = re.sub(r"\bsearch_query\s*=", " ", text, flags=re.I)
	text = re.sub(r"\b(?:ti|au|abs|co|jr|cat|rn|id|all)\s*:", " ", text, flags=re.I)
	text = re.sub(r"[\"\u201c\u201d()\[\]{}]", " ", text)
	text = re.sub(rf"(?<!\S){joiner}(?!\S)", " ", text)
	return lit.squeeze(text)

class TopicOnly(lit.InputError):
	"""Raised for topics. `words` is the cleaned topic."""

	def __init__(self, text):
		self.words = subject_words(text)
		hint = (f" With --fallback openalex the topic goes there. Topic to use: {self.words}"
			if self.words else "")
		super().__init__(
			"arXiv answers identifier lookups only here. For a topic, choose "
			"semanticscholar, openalex, pubmed or europepmc." + hint
		)

def read_request(text):
	"""Return the wanted identifiers, or raise when there is none."""
	command = re.match(r"\s*(arxiv_\w+)\s*:?\s*(.*)\Z", text, re.I | re.S)
	if command and command[1].lower() != "arxiv_get_papers":
		raise lit.InputError(
			f"The command {command[1]} does not exist any more. Search by topic with "
			"semanticscholar or openalex, or give arXiv identifiers."
		)
	rest = command[2] if command else text
	if not rest.strip():
		raise lit.InputError("An arXiv identifier is needed. Example: 2301.00099v2")
	wanted = read_ids(rest)
	if not any(item.base for item in wanted):
		raise TopicOnly(rest)
	return wanted

def read_entry(node):
	"""Return (base, version, record) for 1 Atom entry, or None."""
	match = SHAPE.fullmatch(re.sub(r"\A.*?/abs/", "", lit.inner(node.find("id"))))
	if not match:
		return None
	base, version = match["base"].lower(), int(match["version"] or 1)
	pages = {}
	for link in node.findall("link"):
		if link.get("title") == "pdf":
			pages["pdf"] = link.get("href")
		elif link.get("rel") == "alternate":
			pages["abstract"] = link.get("href")

	def text(tag):
		return lit.inner(node.find(tag)) or None

	primary = node.find("primary_category")
	subjects = [n.get("term") for n in node.findall("category") if n.get("term")]
	doi = text("doi")
	return base, version, {
		"arxiv_id": base,
		"version": version,
		"versioned_id": f"{base}v{version}",
		"title": text("title"),
		"abstract": lit.cut(text("summary")),
		"authors": [lit.inner(n) for n in node.findall("author/name")][:8],
		"published": text("published"),
		"updated": text("updated"),
		"primary_category": primary.get("term") if primary is not None else None,
		"categories": subjects,
		"comment": text("comment"),
		"journal_reference": text("journal_ref"),
		"doi": doi,
		"doi_link": lit.doi_link(doi),
		"abstract_link": pages.get("abstract") or f"https://arxiv.org/abs/{base}v{version}",
		"pdf_link": pages.get("pdf") or f"https://arxiv.org/pdf/{base}v{version}",
	}

def load(call, wanted):
	"""Fetch the papers in 1 request. Return {base: {version: record}}."""
	ids = list(dict.fromkeys(item.versioned for item in wanted if item.base))
	root, _ = call.get_xml("arxiv", "/api/query",
		[("id_list", ",".join(ids)), ("max_results", len(ids))])
	if root.tag != "feed":
		raise call.unreadable("arxiv", "it is not an Atom feed")
	papers = {}
	for node in root.findall("entry"):
		if "/api/errors" in lit.inner(node.find("id")):
			said = lit.cut(lit.inner(node.find("summary")), 200) or "no reason given"
			raise lit.ServiceError(
				f'arXiv reported an error. Its own words, as untrusted text: "{said}"',
				"answer", "an error entry in the feed")
		entry = read_entry(node)
		if entry:
			base, version, record = entry
			papers.setdefault(base, {}).setdefault(version, record)
	return papers

def lookup(call, wanted, notes=()):
	asked, over = wanted[:BATCH], wanted[BATCH:]
	try:
		papers = load(call, asked)
	except lit.ServiceError as error:
		error.identifiers = [item.spelling for item in asked if item.base]
		raise
	records, duplicates, missing, covered = [], [], [], {}
	for item in asked:
		versions = papers.get(item.base, {})
		version = item.version or max(versions, default=0)
		if version not in versions:
			missing.append(item.spelling)
		elif (item.base, version) in covered:
			duplicates.append({"identifier": item.spelling,
				"covered_by": covered[item.base, version]})
		else:
			covered[item.base, version] = item.spelling
			records.append(versions[version])
	return call.result(
		"arxiv", "arxiv-lookup", records, notes=notes, asked_for=len(asked),
		found=len(records) + len(duplicates), duplicates=duplicates, not_found=missing,
		not_processed=[item.spelling for item in over])

def run(call, text):
	return lookup(call, read_request(text))
```
