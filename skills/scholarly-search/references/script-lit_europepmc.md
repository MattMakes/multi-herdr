# lit_europepmc.py

Block 1 is the script, block 2 is its test.

```python
"""Europe PMC: metadata search, and bounded extracts of open articles."""
import re

import lit_common as lit

BASE = "/europepmc/webservices/rest"
TIME_BUDGET = 40
SECTIONS_SHOWN = 10
ITEMS_SHOWN = 8
EXTRACT_NOTE = "Article text here is a shortened extract. The link has the rest."

COMMANDS = {"fulltext": "fulltext", "section": "fulltext", "sections": "fulltext"}

def flag(value):
	return {"Y": True, "N": False}.get(value)

def describe(hit):
	"""Turn a light or a complete Europe PMC entry into a record."""
	collection, identifier = hit.get("source"), hit.get("id")
	doi = hit.get("doi")
	link = None
	if collection and identifier:
		link = f"https://europepmc.org/article/{lit.segment(collection)}/{lit.segment(identifier)}"
	return {
		"id": identifier,
		"collection": collection,
		"pmid": hit.get("pmid"),
		"pmcid": hit.get("pmcid"),
		"doi": doi,
		"title": lit.cut(lit.clean_title(hit.get("title")), 500),
		"authors": hit.get("authorString"),
		"journal": hit.get("journalTitle") or lit.dig(hit, "journalInfo", "journal", "title"),
		"year": lit.number(hit.get("pubYear")),
		"type": hit.get("pubType") or lit.dig(hit, "pubTypeList", "pubType"),
		"cited_by_count": hit.get("citedByCount"),
		"open_access": flag(hit.get("isOpenAccess")),
		"in_europe_pmc": flag(hit.get("inEPMC")),
		"in_pmc": flag(hit.get("inPMC")),
		"has_references": flag(hit.get("hasReferences")),
		"has_text_mined_terms": flag(hit.get("hasTextMinedTerms")),
		"link": link,
		"doi_link": lit.doi_link(doi),
	}

def ask(call, service, query, form, size):
	data = call.get_json(service, BASE + "/search", [
		("query", query),
		("resultType", form),
		("pageSize", size),
		("cursorMark", "*"),
		("format", "json"),
	])
	if data is None or "errCode" in data:
		raise call.unreadable("Europe PMC", "the service reports a problem with the query")
	return data

def search(call, text, limit):
	size = lit.bounded(limit)
	data = ask(call, "epmc", text, "lite", size)
	hits = [h for h in lit.rows(data, "resultList", "result") if h.get("id") and h.get("source")]
	return call.result(
		"europepmc", "search", [describe(hit) for hit in hits[:size]],
		total=lit.number(data.get("hitCount")),
		has_more=bool(data.get("nextCursorMark")),
	)

NCBI = r"ncbi\.nlm\.nih\.gov"
ADDRESS = re.compile(
	r"(?:https?://)?(?:www\.)?(?:"
	r"pubmed\.ncbi\.nlm\.nih\.gov/(?P<a>\d+)"
	r"|ncbi\.nlm\.nih\.gov/pubmed/(?P<b>\d+)"
	r"|ncbi\.nlm\.nih\.gov/pmc/articles/(?P<c>PMC\d+)"
	rf"|pmc\.{NCBI}/articles/(?P<d>PMC\d+)"
	r"|europepmc\.org/(?:article|abstract)/MED/(?P<e>\d+)"
	r"|europepmc\.org/(?:article/PMC|articles)/(?P<f>(?:PMC)?\d+)"
	r")(?:[/?#].*)?",
	re.I,
)

def read_id(token, bare="pmid"):
	"""Return (kind, value) for 1 spelling of a PMID or PMCID, else None."""
	address = ADDRESS.fullmatch(token)
	if address:
		value = next(v for v in address.groups() if v)
		kind = "pmid" if any(address[g] for g in "abe") else "pmcid"
	else:
		plain = re.fullmatch(r"(?:(pmid|pmcid)[=:])?((?:PMC)?\d{1,10})", token, re.I)
		if not plain:
			return None
		value = plain[2]
		kind = (plain[1] or ("pmcid" if value[:1] in "pP" else bare)).lower()
		if kind == "pmid" and not value.isdigit():
			return None
	digits = value.upper().removeprefix("PMC").lstrip("0")
	if not digits:
		return None
	return (kind, digits) if kind == "pmid" else (kind, "PMC" + digits)

def read_ids(text, bare="pmid"):
	"""List (spelling, kind, value) once per article. Unknown spellings get None."""
	joined = re.sub(r"\b(pmid|pmcid)\s*[:=]\s*", r"\1=", text, flags=re.I)
	found, seen = [], set()
	for token in re.split(r"[\s,;]+", joined):
		token = lit.trim_end(token)
		if not token:
			continue
		kind, value = read_id(token, bare) or (None, None)
		key = (kind, value or token.lower())
		if key not in seen:
			seen.add(key)
			found.append((token, kind, value))
	return found

def wants_full_text(text):
	"""Return the identifiers part of a full-text request, or None."""
	command, rest = lit.split_command(text, COMMANDS)
	if command:
		return rest
	ids = read_ids(text)
	named = all(kind and not spelling.isdigit() for spelling, kind, _ in ids)
	return text if ids and named else None

BLOCKS = {
	"def", "def-item", "def-list", "list-item", "list", "sec", "subtitle", "title", "p",
	"term", "disp-quote", "break", "tr", "td", "th", "label", "caption", "disp-formula",
	"attrib", "verse-group", "verse-line", "speech", "boxed-text", "preformat", "abstract",
}
FLOATS = {"fig", "fig-group", "table-wrap", "table-wrap-group", "table", "ref-list"}
NESTED_ARTICLES = {"sub-article", "response"}

def plain(node, skip=frozenset()):
	"""Text of a JATS node. Blocks are set apart by 1 space, inline marks by none."""
	parts = []

	def visit(parent):
		parts.append(parent.text or "")
		for child in parent:
			apart = child.tag in BLOCKS or child.tag in skip
			if apart:
				parts.append(" ")
			if child.tag not in skip and child.tag != "tex-math":
				visit(child)
			if apart:
				parts.append(" ")
			parts.append(child.tail or "")

	if node is not None:
		visit(node)
	return lit.squeeze("".join(parts))

def walk(node, tag):
	"""Find a tag at any level, but not inside an attached second article."""
	for child in node:
		if child.tag in NESTED_ARTICLES:
			continue
		if child.tag == tag:
			yield child
		yield from walk(child, tag)

NUMBERING = re.compile(r"\s*(?:section\s+)?(?:\d+(?:\.\d+)*[.):]?\s+|\d+(?:\.\d+)*[.):]\s*|[ivxlc]+[.):]\s*|[a-z][.)]\s+)", re.I)
CATEGORIES = [
	("results-discussion", r"(?:results?|findings)\W*(?:(?:and|with)\W+)?discussions?"),
	("results-discussion", r"discussions?\W*(?:and\W+)?(?:results?|findings)"),
	("introduction", r"intro(?:duction)?|background"),
	("methods", r"materials?|methods?|methodolog(?:y|ies)|experimental"),
	("methods", r"(?:patients|subjects|participants)\W+(?:and\W+)?methods?"),
	("results", r"results?|findings"),
	("discussion", r"discussions?"),
	("conclusion", r"conclusions?|concluding|summary"),
]

def category(declared, title):
	for text in (declared or "", NUMBERING.sub("", title or "", count=1)):
		for name, pattern in CATEGORIES:
			if re.match(rf"\W*(?:{pattern})\b", text, re.I):
				return name
	return "other"

def top_sections(article):
	"""List (position, title, category, node). Loose opening text counts as a section."""
	body = article.find("body")
	if body is None:
		return []
	nodes = body.findall("sec")
	if plain(body, FLOATS | {"sec"}):
		nodes.insert(0, body)
	found = []
	for position, node in enumerate(nodes, 1):
		title = plain(node.find("title")) if node is not body else ""
		name = category(node.get("sec-type"), title)
		found.append((position, lit.cut(title or f"Section {position}", 240), name, node))
	return found

def section_text(node, nested):
	"""Section text without its own heading, floats and, on request, subsections."""
	skip = FLOATS if nested and node.tag != "body" else FLOATS | {"sec"}
	parts = [node.text or ""]
	for child in node:
		if child.tag not in skip and child.tag not in ("title", "label", "sec-meta"):
			parts.append(plain(child, skip))
		parts.append(child.tail or "")
	return lit.squeeze(" ".join(parts))

def article_ids(front):
	found = {}
	for node in front.findall("article-id") if front is not None else []:
		kind, value = node.get("pub-id-type"), lit.inner(node)
		kind = {"pmc": "pmcid", "pmcaid": None}.get(kind, kind)
		if kind in ("pmid", "pmcid", "doi") and value:
			if kind == "pmcid" and value.isdigit():
				value = "PMC" + value
			found[kind] = value
	return found

def article_facts(article):
	"""Read title, abstract, identifiers, licence and copyright from the front part."""
	front = article.find("front/article-meta")
	facts = {**dict.fromkeys(("pmid", "pmcid", "doi")), **article_ids(front)}
	empty = front is None
	abstracts = [] if empty else front.findall("abstract")
	main = next((a for a in abstracts if not a.get("abstract-type")), None)
	rights = None if empty else front.find("permissions")
	license_node = None if rights is None else rights.find("license")
	link = None
	if license_node is not None:
		nodes = [license_node, *license_node.iter()]
		link = next((n.get("href") for n in nodes if n.get("href")), None)
		reference = next(license_node.iter("license_ref"), None)
		link = link or lit.inner(reference) or None
	elif rights is not None:
		link = lit.inner(rights.find("license_ref")) or None

	def right(tag, size=600):
		return lit.cut(plain(rights.find(tag)), size) if rights is not None else None

	abstract = plain(main)
	abstract = re.sub(r"\Aabstract\b[:.]?\s+(?=\S)", "", abstract, flags=re.I)
	facts.update({
		"title": None if empty else lit.cut(plain(front.find("title-group/article-title")), 500),
		"abstract": lit.cut(abstract, 2000),
		"license_type": license_node.get("license-type") if license_node is not None else None,
		"license_link": link,
		"license_text": lit.cut(plain(license_node), 600),
		"copyright_statement": right("copyright-statement"),
		"copyright_year": right("copyright-year", 20),
		"copyright_holder": right("copyright-holder"),
	})
	return facts

def floats(article, tag):
	"""Count every figure or table, and describe the first few."""
	nodes = list(walk(article, tag))
	return len(nodes), [
		{
			"id": node.get("id"),
			"label": lit.cut(plain(node.find("label")), 80),
			"caption": lit.cut(plain(node.find("caption")), 600),
		}
		for node in nodes[:ITEMS_SHOWN]
	]

def find_article(call, kind, value):
	"""Ask whether an article exists and is open. Return the entry or None."""
	query = f"PMCID:{value}" if kind == "pmcid" else f"EXT_ID:{value} AND SRC:MED"
	data = ask(call, "epmc-text", query, "core", 5)
	for hit in lit.rows(data, "resultList", "result"):
		known = {str(hit.get(k) or "").upper() for k in ("id", "pmid", "pmcid")}
		if value in known:
			return hit
	return None

def open_article(call, hit, in_time):
	"""Load the file of an open article. Return (status, reason, article, size)."""
	pmcid = str(hit.get("pmcid") or "").upper()
	if flag(hit.get("isOpenAccess")) is not True:
		return "closed-access", "Europe PMC does not list it as open access.", None, None
	if not re.fullmatch(r"PMC\d+", pmcid):
		return "no-pmcid", "It has no PMCID, so there is no article file.", None, None
	if not in_time():
		return "skipped-time", "The time for this call was used up.", None, None
	try:
		root, size = call.get_xml("epmc-text", f"{BASE}/{pmcid}/fullTextXML")
		article = root if root.tag == "article" else next(root.iter("article"), None)
		if article is None:
			raise call.unreadable("Europe PMC", "it holds no article")
	except lit.ServiceError as error:
		return "file-unavailable", f"The article file did not load: {error.reason}.", None, None
	return "ok", None, article, size

def timer(call):
	began = call.client.clock()
	return lambda: call.client.clock() - began < TIME_BUDGET

def details(hit):
	record = describe(hit)
	record["license"] = hit.get("license")
	record["abstract"] = lit.cut(lit.clean_title(hit.get("abstractText")), 2000)
	return record

def text_parts(article):
	overview, shown = [], []
	for position, title, name, node in top_sections(article):
		text = section_text(node, nested=True)
		overview.append(
			{"position": position, "title": title, "category": name, "length": len(text)}
		)
		if len(shown) < SECTIONS_SHOWN:
			shown.append({"position": position, "title": title, "category": name,
				"text": lit.cut(text, 1200)})
	figure_count, figures = floats(article, "fig")
	table_count, tables = floats(article, "table-wrap")
	return {
		"overview": overview,
		"sections": shown,
		"figure_count": figure_count,
		"figures": figures,
		"table_count": table_count,
		"tables": tables,
		"reference_count": sum(1 for _ in walk(article, "ref")),
	}

def read_articles(call, ids, late, fill):
	"""Give every article a record with a status. `fill` adds the text of an open one."""
	in_time, records = timer(call), []
	for spelling, kind, value in ids:
		if spelling in late:
			continue
		record = {"requested": spelling}
		if kind is None:
			status, reason = "unrecognised", "This is neither a PMID nor a PMCID."
		elif not in_time():
			status, reason = "skipped-time", "The time for this call was used up."
		else:
			hit = find_article(call, kind, value)
			if hit is None:
				status, reason = "not-found", "Europe PMC has no article with this identifier."
			else:
				record.update(details(hit))
				status, reason, article, size = open_article(call, hit, in_time)
				if article is not None:
					facts = article_facts(article)
					for name in ("pmid", "pmcid", "doi", "title", "abstract"):
						record[name] = facts[name] or record[name]
					record.update(fill(article, facts), file_bytes=size)
		records.append({**record, "status": status, "reason": reason})
	return records

def full_text(call, text, limit):
	ids = read_ids(text)
	if not ids:
		raise lit.InputError("A PMID or PMCID is needed. Example: fulltext: PMC7000001")
	late = [entry[0] for entry in ids if entry[1]][lit.bounded(limit, 2, 5):]
	records = read_articles(call, ids, late, lambda article, facts: text_parts(article))
	return call.result("europepmc", "full-text", records, notes=[EXTRACT_NOTE],
		delivered=sum(r["status"] == "ok" for r in records), not_processed=late)

def run(call, text, limit):
	wanted = wants_full_text(text)
	return search(call, text, limit) if wanted is None else full_text(call, wanted, limit)
```

```python
import unittest
import urllib.parse

import lit_common as lit
import lit_europepmc as epmc
from test_lit_common import Web

def entry(**changes):
	return {"id": "31000001", "source": "MED", "pmid": "31000001", "pmcid": "PMC7000001",
		"title": "Toy", "isOpenAccess": "Y", "inEPMC": "Y", "inPMC": "N",
		"journalInfo": {"journal": {"title": "Toy Journal"}}, **changes}

def found(*entries, **extra):
	return {"hitCount": len(entries), "resultList": {"result": list(entries)}, **extra}

def article(body, front="", back=""):
	return (f"<article><front><article-meta>{front}</article-meta></front>"
		f"<body>{body}</body><back>{back}</back></article>")

def run(web, text, limit=None):
	return epmc.run(lit.Call(web.client(), "europepmc", text), text, limit)

class Metadata(unittest.TestCase):
	def test_accept_t4_search_with_next_page(self):
		web = Web(("/search", found({"id": "70000001", "source": "MED", "pmid": "70000001",
			"pmcid": "PMC7000001"}, nextCursorMark="abc")))
		result = run(web, "tick saliva", 1)
		sent = urllib.parse.parse_qs(urllib.parse.urlsplit(web.urls[0]).query)
		self.assertEqual((sent["resultType"], sent["pageSize"]), (["lite"], ["1"]))
		record = result["records"][0]
		self.assertEqual((record["pmid"], record["pmcid"]), ("70000001", "PMC7000001"))
		self.assertEqual(record["link"], "https://europepmc.org/article/MED/70000001")
		self.assertTrue(result["has_more"])

	def test_dispatch_t15_incomplete_entry_is_skipped(self):
		data = found({"id": "1", "source": "MED"}, {"id": "2"})
		result = run(Web(("/search", {**data, "hitCount": 57})), "x")
		self.assertEqual((result["returned"], result["total"]), (1, 57))
		self.assertFalse(result["has_more"])

class Requests(unittest.TestCase):
	def test_what_counts_as_full_text(self):
		for text in ("PMC7000001", "pmid: 31000001", "PMCID=7000001", "fulltext: 31000001",
				"full text PMC7000001", "sections: 31000001"):
			self.assertIsNotNone(epmc.wants_full_text(text), text)
		for text in ("31000001", "tick saliva", "full text mining", "pmid:1 AND tick"):
			self.assertIsNone(epmc.wants_full_text(text), text)

	def test_spellings_of_one_article(self):
		nih = "ncbi.nlm.nih.gov"
		same = ("PMC7000001, pmc7000001 pmcid=7000001 "
			f"https://pmc.{nih}/articles/PMC7000001/ "
			f"www.{nih}/pmc/articles/PMC7000001 "
			"https://europepmc.org/article/PMC/PMC7000001")
		self.assertEqual([e[1:] for e in epmc.read_ids(same)], [("pmcid", "PMC7000001")])
		same = (f"31000001 PMID:31000001 https://pubmed.{nih}/31000001/ "
			"https://europepmc.org/abstract/MED/31000001")
		self.assertEqual([e[1:] for e in epmc.read_ids(same)], [("pmid", "31000001")])

	def test_missing_identifier(self):
		web = Web()
		with self.assertRaisesRegex(lit.InputError, "Example"):
			run(web, "fulltext:")
		record = run(web, "fulltext: banana")["records"][0]
		self.assertEqual((record["status"], web.urls), ("unrecognised", []))

class FullText(unittest.TestCase):
	def read(self, body, front="", back="", text="PMC7000001"):
		web = Web(("/search", found(entry())), ("fullTextXML", article(body, front, back)))
		return run(web, text)["records"][0]

	def test_index_t10_closed_article(self):
		web = Web(("/search", found(entry(isOpenAccess="N"))))
		record = run(web, "fulltext: 31000001")["records"][0]
		self.assertEqual((record["status"], record["title"]), ("closed-access", "Toy"))
		self.assertEqual(record["journal"], "Toy Journal")
		self.assertEqual(len(web.urls), 1)

	def test_other_statuses(self):
		self.assertEqual(run(Web(("/search", found())), "PMC1")["records"][0]["status"],
			"not-found")
		web = Web(("/search", found(entry(pmcid=None))))
		self.assertEqual(run(web, "pmid:31000001")["records"][0]["status"], "no-pmcid")
		web = Web(("/search", found(entry())), ("fullTextXML", 503))
		record = run(web, "PMC7000001")["records"][0]
		self.assertEqual((record["status"], len(web.urls)), ("file-unavailable", 3))

	def test_index_t11_sections_and_captions(self):
		record = self.read(
			"<sec><title>2. Findings</title><p>Al<b>pha</b></p>"
			"<fig id='f1'><label>1</label><caption><p>Toy plot</p></caption></fig>"
			"<sec><title>More</title><p>Beta 007</p>"
			"<fig id='f2'><label>2</label><caption><p>Second plot</p></caption></fig>"
			"</sec></sec>", back="<ref-list><ref/><ref/></ref-list>")
		section = record["sections"][0]
		self.assertEqual((section["category"], section["text"]), ("results", "Alpha More Beta 007"))
		self.assertEqual(record["figure_count"], 2)
		self.assertEqual([f["caption"] for f in record["figures"]], ["Toy plot", "Second plot"])
		self.assertEqual(record["reference_count"], 2)

	def test_index_t12_long_article(self):
		record = self.read("<sec><p>" .join([""] + ["x" * 5000 + "</p></sec>"] * 14))
		self.assertEqual((len(record["overview"]), len(record["sections"])), (14, 10))
		self.assertEqual(record["overview"][13]["length"], 5000)
		self.assertEqual(record["overview"][13]["title"], "Section 14")
		self.assertTrue(all(s["text"] == "x" * 1200 + "\u2026" for s in record["sections"]))

	def test_index_t13_hostile_files(self):
		bomb = ('<!DOCTYPE a [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;">]>'
			"<article>&b;</article>")
		files = ((b" " * (lit.MAX_BODY + 1), "larger"), ("<a>" * 300, "nested"),
			(bomb, "entities"))
		for body, why in files:
			web = Web(("/search", found(entry())), ("fullTextXML", body))
			record = run(web, "PMC7000001")["records"][0]
			self.assertEqual(record["status"], "file-unavailable")
			self.assertIn(why, record["reason"])

	def test_cells_breaks_and_lists_are_set_apart(self):
		node = lit.parse_xml(b"<x>H<sub>2</sub>O<break/>a<list><list-item><p>b</p></list-item>"
			b"</list><table><tr><td>01</td><td>02</td></tr></table></x>")
		self.assertEqual(epmc.plain(node), "H2O a b 01 02")

	def test_loose_opening_text_is_a_section(self):
		record = self.read("<p>Opening</p><sec sec-type='methods'><title>How</title>"
			"<p>Done</p></sec>")
		self.assertEqual([(s["category"], s["text"]) for s in record["sections"]],
			[("other", "Opening"), ("methods", "Done")])

	def test_categories(self):
		for title, name in (("1. Background", "introduction"), ("II. Methodology", "methods"),
				("Experimental procedure", "methods"), ("3.1 Findings", "results"),
				("Results and Discussion", "results-discussion"),
				("Findings with discussion", "results-discussion"),
				("Summary", "conclusion"), ("Data", "other"),
				("4 Discussion", "discussion"), ("Introductory", "other")):
			self.assertEqual(epmc.category(None, title), name, title)
		self.assertEqual(epmc.category("materials|methods", "Results"), "methods")
		self.assertEqual(epmc.category("results|discussion", ""), "results-discussion")

	def test_number_of_articles(self):
		hits = [found(entry(pmcid=f"PMC{n}", isOpenAccess="N")) for n in range(1, 8)]
		text = "fulltext: " + " ".join(f"PMC{n}" for n in range(1, 8))
		for limit, count in ((None, 2), (20, 5)):
			result = run(Web(("/search", *hits)), text, limit)
			self.assertEqual((result["returned"], len(result["not_processed"])),
				(count, 7 - count))

	def test_time_budget(self):
		web = Web(("/search", found(entry(pmcid="PMC1")), found(entry(pmcid="PMC2"))),
			("fullTextXML", article("<sec><p>x</p></sec>")))
		client = web.client()

		def slow(url, timeout):
			web.now += 21
			return web(url, timeout)

		client.transport = slow
		result = epmc.run(lit.Call(client, "europepmc", "x"), "fulltext: PMC1 PMC2 PMC3", 3)
		self.assertEqual([r["status"] for r in result["records"]],
			["ok", "skipped-time", "skipped-time"])
		self.assertEqual(sum("fullText" in url for url in web.urls), 1)

if __name__ == "__main__":
	unittest.main()
```
