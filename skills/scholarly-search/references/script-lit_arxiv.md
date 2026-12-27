# lit_arxiv.py

Block 1 is the script, block 2 is its test.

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
		hint = f" Topic to use there: {self.words}" if self.words else ""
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

```python
import pathlib
import tempfile
import unittest

import lit_arxiv as arxiv
import lit_common as lit
from test_lit_common import Web, sent

def paper(ident, title="Toy", extra=""):
	return (f"<entry><title>{title}</title><id>http://arxiv.org/abs/{ident}</id>"
		f"<summary>  A\n  toy  </summary>{extra}</entry>")

def feed(*entries):
	return ('<feed xmlns="urn:atom" xmlns:arxiv="urn:arxiv">'
		+ "".join(entries) + "</feed>")

def run(web, text):
	return arxiv.run(lit.Call(web.client(), "arxiv", text), text)

class Lookup(unittest.TestCase):
	def test_index_t1_spellings_meet(self):
		web = Web(("api/query", feed(paper("2301.00099v2"))))
		page = "https://arxiv.org/abs/2301.00099"
		result = run(web, f"2301.00099v2, {page}, banana")
		self.assertEqual([r["version"] for r in result["records"]], [2])
		self.assertEqual(result["duplicates"],
			[{"identifier": page, "covered_by": "2301.00099v2"}])
		self.assertEqual((result["not_found"], len(web.urls)), (["banana"], 1))
		self.assertEqual((result["asked_for"], result["found"]), (3, 2))

	def test_index_t2_topic_words(self):
		web = Web()
		with self.assertRaisesRegex(lit.InputError, "openalex.*: lake sediment"):
			run(web, "ti:lake AND sediment")
		self.assertEqual(web.urls, [])

	def test_index_t3_stays_limited(self):
		web = Web(("api/query", 429))
		with self.assertRaises(lit.ServiceError) as caught:
			run(web, "2301.00099")
		self.assertEqual((len(web.urls), caught.exception.identifiers), (3, ["2301.00099"]))

	def test_id_t1_link(self):
		web = Web(("api/query", feed(paper("2105.04321v3"))))
		result = run(web, "https://arxiv.org/abs/2105.04321")
		record = result["records"][0]
		self.assertEqual((record["arxiv_id"], record["version"], record["abstract"]),
			("2105.04321", 3, "A toy"))
		self.assertEqual(result["mode"], "arxiv-lookup")
		self.assertEqual(sent(web.urls[0]), {"id_list": "2105.04321", "max_results": "1"})

	def test_id_t2_feed_order(self):
		for order in ((3, 2), (2, 3), (3, 2, 3)):
			web = Web(("api/query", feed(*(paper(f"2105.04321v{v}") for v in order))))
			result = run(web, "2105.04321, 2105.04321v2 arXiv:2105.04321v3")
			self.assertEqual([r["version"] for r in result["records"]], [3, 2])
			self.assertEqual(result["duplicates"],
				[{"identifier": "arXiv:2105.04321v3", "covered_by": "2105.04321"}])
			self.assertEqual(result["not_found"], [])

	def test_id_t3_missing_version(self):
		result = run(Web(("api/query", feed(paper("2105.04321v4")))), "2105.04321v1,2105.04321")
		self.assertEqual([r["version"] for r in result["records"]], [4])
		self.assertEqual((result["not_found"], result["duplicates"]), (["2105.04321v1"], []))

	def test_id_t4_malformed_is_not_sent(self):
		web = Web(("api/query", feed(paper("2105.04321v1"))))
		result = run(web, "2105.04321,banana")
		self.assertEqual((result["returned"], result["not_found"]), (1, ["banana"]))
		self.assertNotIn("banana", web.urls[0])

	def test_id_t7_topic_words(self):
		for text in ("all:low-power radio telescopes max_results=15 AND "
				"submittedDate:[20210101 TO 20231231]",
				'search_query=all:"low-power radio telescopes"&max_results=15'):
			self.assertEqual(arxiv.subject_words(text), "low-power radio telescopes")

	def test_id_t8_third_attempt(self):
		web = Web(("api/query", 429, 429, feed(paper("2105.04321v1"))))
		result = run(web, "2105.04321")
		self.assertEqual((len(web.urls), result["returned"], result["notes"]), (3, 1, []))

	def test_id_t13_local_file_stays_closed(self):
		with tempfile.TemporaryDirectory() as folder:
			secret = pathlib.Path(folder, "note.txt")
			secret.write_text("MARKER-7731")
			hostile = (f'<!DOCTYPE feed [<!ENTITY x SYSTEM "{secret.as_uri()}">]>'
				+ feed(paper("2105.04321v1", "&x;")))
			with self.assertRaises(lit.ServiceError) as caught:
				run(Web(("api/query", hostile)), "2105.04321")
		self.assertNotIn("MARKER", str(caught.exception))

	def test_accept_t5_fixed_version(self):
		extra = ('<link title="pdf" href="https://arxiv.org/pdf/2502.04321v3"/>'
			'<arxiv:primary_category term="cs.DL"/><category term="cs.DL"/>')
		web = Web(("api/query", feed(paper("2502.04321v3", extra=extra))))
		record = run(web, "2502.04321v3")["records"][0]
		self.assertEqual(sent(web.urls[0])["id_list"], "2502.04321v3")
		self.assertEqual((record["version"], record["primary_category"], record["pdf_link"]),
			(3, "cs.DL", "https://arxiv.org/pdf/2502.04321v3"))

	def test_accept_t11_recovery(self):
		web = Web(("api/query", 429, feed()))
		result = run(web, "2502.04321")
		self.assertEqual((len(web.urls), result["not_found"]), (2, ["2502.04321"]))
		self.assertGreaterEqual(web.starts[1] - web.starts[0], 3)

	def test_spellings(self):
		for text, versioned in (
				("arXiv: 2301.00099v2", "2301.00099v2"), ("hep-th/9901001", "hep-th/9901001"),
				("math.GT/0309136v1", "math/0309136v1"),
				("arxiv.org/pdf/2301.00099v1.pdf", "2301.00099v1"),
				("10.48550/arXiv.2301.00099", "2301.00099"), ("2301.00099.", "2301.00099")):
			self.assertEqual([w.versioned for w in arxiv.read_ids(text)], [versioned])

	def test_error_entry_and_retired_command(self):
		entry = ("<entry><id>http://arxiv.org/api/errors#x</id><title>Error</title>"
			"<summary>bad id</summary></entry>")
		with self.assertRaisesRegex(lit.ServiceError, "untrusted.*bad id"):
			run(Web(("api/query", feed(entry))), "2301.00099")
		web = Web()
		with self.assertRaisesRegex(lit.InputError, "does not exist any more"):
			run(web, "arxiv_search_papers: lakes")
		self.assertEqual(web.urls, [])

	def test_batch_ceiling(self):
		web = Web(("api/query", feed()))
		result = run(web, " ".join(f"2301.{n:05d}" for n in range(1, 103)))
		self.assertEqual((len(result["not_found"]), len(result["not_processed"])), (100, 2))
		self.assertEqual(len(web.urls), 1)

if __name__ == "__main__":
	unittest.main()
```
