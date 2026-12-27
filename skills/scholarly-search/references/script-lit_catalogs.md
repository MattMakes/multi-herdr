# lit_catalogs.py

Block 1 is the script, block 2 is its test.

```python
"""Crossref and Semantic Scholar."""
import re

import lit_common as lit

CROSSREF_FIELDS = ",".join([
	"DOI", "title", "author", "type", "URL", "container-title", "issued", "published-online",
	"published-print", "update-to", "updated-by", "is-referenced-by-count",
])

def read_parts(value):
	"""Write Crossref date parts as 2020, 2020-03 or 2020-03-04."""
	parts = []
	for item, width in zip(lit.dig(value, "date-parts", 0) or [], (4, 2, 2)):
		part = lit.number(item)
		if not part:
			break
		parts.append(f"{part:0{width}d}")
	return "-".join(parts) or None

def first_text(values):
	values = values if isinstance(values, list) else [values]
	return next((t for t in map(lit.clean_title, values) if t), None)

def person(author):
	return lit.squeeze(f"{author.get('given') or ''} {author.get('family') or ''}") or (
		lit.squeeze(author.get("name")) or None
	)

def read_notices(entries):
	"""Merge notices with the same kind and DOI. Letter case makes no difference."""
	merged = {}
	for entry in entries:
		kind, doi = str(entry.get("type") or ""), str(entry.get("DOI") or "")
		notice = merged.setdefault((kind.lower(), doi.lower()), {
			"type": kind or None, "doi": doi or None, "link": lit.doi_link(doi),
			"date": None, "reported_by": [],
		})
		notice["date"] = notice["date"] or read_parts(entry.get("updated"))
		reporter = entry.get("source")
		if reporter and reporter not in notice["reported_by"]:
			notice["reported_by"].append(reporter)
	return list(merged.values())

def crossref_record(work):
	dates = (read_parts(work.get(k)) for k in ("published-print", "published-online", "issued"))
	doi = work.get("DOI")
	record = {
		"doi": doi,
		"title": first_text(work.get("title")),
		"container_title": first_text(work.get("container-title")),
		"type": work.get("type"),
		"date": next(filter(None, dates), None),
		"authors": [n for n in map(person, lit.rows(work, "author")) if n][:8],
		"cited_by_count": work.get("is-referenced-by-count"),
		"landing_page": work.get("URL"),
		"doi_link": lit.doi_link(doi),
	}
	about, issued = (read_notices(lit.rows(work, k)) for k in ("updated-by", "update-to"))
	if about:
		record["notices_about_this_work"] = about
	if issued:
		record["notices_issued_by_this_work"] = issued
	if any((n["type"] or "").lower() == "retraction" for n in about):
		record["retracted"] = True
	return record

def crossref(call, text, limit):
	doi = lit.read_doi(text)
	private = [("mailto", call.client.crossref_mailto)]
	if doi:
		data = call.get_json("crossref", "/works/" + lit.segment(doi), (), private, (404,))
		work = lit.dig(data, "message")
		records = [crossref_record(work)] if isinstance(work, dict) else []
		notes = [] if records else [
			"Crossref does not hold this DOI. Another agency may have registered it, as "
			"DataCite does for arXiv papers. Try the source arxiv or openalex."
		]
		return call.result("crossref", "doi-lookup", records, notes=notes)
	size = lit.bounded(limit)
	data = call.get_json("crossref", "/works",
		[("query", text), ("rows", size), ("select", CROSSREF_FIELDS)], private)
	records = [crossref_record(work) for work in lit.rows(data, "message", "items")[:size]]
	return call.result("crossref", "search", records,
		total=lit.number(lit.dig(data, "message", "total-results")))

GRAPH = "/graph/v1/"
PAPER_FIELDS = ",".join([
	"abstract", "authors", "citationCount", "externalIds", "openAccessPdf", "paperId",
	"title", "url", "venue", "year",
])
LICENSE_PAGE = "https://%s/product/api/license" % "www.semanticscholar.org"

def paper_record(paper):
	ids = paper.get("externalIds") or {}
	names = [a["name"] for a in lit.rows(paper, "authors") if a.get("name")]
	ident = paper["paperId"]
	return {
		"paper_id": ident,
		"title": lit.squeeze(paper.get("title")) or None,
		"year": paper.get("year"),
		"authors": names[:8],
		"venue": paper.get("venue") or None,
		"cited_by_count": paper.get("citationCount"),
		"doi": ids.get("DOI"),
		"arxiv_id": ids.get("ArXiv"),
		"pmid": ids.get("PubMed"),
		"open_access_pdf": lit.dig(paper, "openAccessPdf", "url") or None,
		"abstract": lit.cut(paper.get("abstract"), 600),
		"link": paper.get("url") or f"https://www.semanticscholar.org/paper/{lit.segment(ident)}",
		"doi_link": lit.doi_link(ids.get("DOI")),
	}

def read_topic(text):
	"""Return (words, first year, last year) of a Semantic Scholar request."""
	text = re.sub(r"\A\s*semantic\s*:", " ", text, flags=re.I)
	settings, words = lit.take_settings(text, ("year_from", "year_to"))
	if not words:
		raise lit.InputError("The query must hold search words. It is empty without its settings.")
	return (words, *lit.year_range(settings))

def semantic_scholar(call, text, limit, sort):
	words, first, last = read_topic(text)
	size, notes = lit.bounded(limit), []
	params = [("query", words), ("fields", PAPER_FIELDS), ("year", lit.span(first, last))]

	def bulk(field):
		order = field + ":desc"
		return order, call.get_json("s2", GRAPH + "paper/search/bulk", [*params, ("sort", order)])

	if sort == "relevance":
		order = "relevance"
		try:
			data = call.get_json("s2", GRAPH + "paper/search", [*params, ("limit", size)])
		except lit.ServiceError as error:
			if error.kind != "rate":
				raise
			order, data = bulk("citationCount")
			notes.append("Semantic Scholar refused its relevance search twice with HTTP 429. "
				"These records come from its bulk search, most cited first.")
	else:
		order, data = bulk("publicationDate" if sort == "pub_date" else "citationCount")
	papers = [p for p in lit.rows(data, "data") if p.get("paperId")]
	return call.result("semanticscholar", "search", [paper_record(p) for p in papers[:size]],
		total=lit.number(lit.dig(data, "total")), notes=notes, sort=order,
		years=lit.span(first, last), license_page=LICENSE_PAGE)

def paper_by_arxiv(call, base):
	"""Return the record of 1 arXiv paper, or None."""
	data = call.get_json("s2", GRAPH + "paper/ARXIV:" + lit.segment(base),
		[("fields", PAPER_FIELDS)], missing=(404,))
	if not lit.dig(data, "paperId"):
		return None
	return {**paper_record(data), "arxiv_id": base}
```

```python
import json
import unittest

import lit_catalogs as catalogs
import lit_common as lit
from test_lit_common import Web, sent

def crossref(web, text, limit=None, **env):
	client = web.client(**env)
	return client.scrub(catalogs.crossref(lit.Call(client, "crossref", text), text, limit))

def scholar(web, text, limit=None, sort=None):
	call = lit.Call(web.client(), "semanticscholar", text)
	return catalogs.semantic_scholar(call, text, limit, sort)

def work(**more):
	return {"message": {"DOI": "10.5555/toy", "title": ["", "Toy"], **more}}

class Crossref(unittest.TestCase):
	def test_accept_t3_word_search(self):
		web = Web(("/works?", {"message": {"total-results": 9, "items": [
			{"DOI": "10.5555/soil.7", "title": ["Soil carbon survey"],
			"issued": {"date-parts": [[2020, 3]]}, "published-print": {"date-parts": [[None]]},
			"author": [{"given": "Mira", "family": "Solberg"}, {"name": "Toy Team"}]}]}}))
		result = crossref(web, "soil carbon survey", 1)
		record = result["records"][0]
		self.assertEqual(sent(web.urls[0])["rows"], "1")
		self.assertEqual((record["doi"], record["title"], record["date"]),
			("10.5555/soil.7", "Soil carbon survey", "2020-03"))
		self.assertEqual(record["authors"], ["Mira Solberg", "Toy Team"])
		self.assertEqual(result["total"], 9)

	def test_dispatch_t1_doi_link(self):
		web = Web(("/works/10.5555%2Fdemo.77", work()))
		result = crossref(web, "https://doi.org/10.5555%2Fdemo.77.")
		self.assertEqual((len(web.urls), result["total"], result["returned"]), (1, 1, 1))

	def test_dispatch_t2_index_t17_notices_merge(self):
		notices = [{"type": "retraction", "DOI": "10.5555/N1", "source": "Demo Press",
			"updated": {"date-parts": [[2021, 2, 3]]}},
			{"type": "Retraction", "DOI": "10.5555/n1", "source": "Demo Watch"}]
		record = crossref(Web(("/works/", work(**{"updated-by": notices}))),
			"10.5555/toy")["records"][0]
		self.assertTrue(record["retracted"])
		self.assertEqual(record["notices_about_this_work"], [{
			"type": "retraction", "doi": "10.5555/N1", "link": "https://doi.org/10.5555/N1",
			"date": "2021-02-03", "reported_by": ["Demo Press", "Demo Watch"]}])

	def test_dispatch_t3_other_notices_do_not_flag(self):
		for field, kind in (("updated-by", "correction"), ("update-to", "retraction")):
			web = Web(("/works/", work(**{field: [{"type": kind, "DOI": "10.5555/x"}]})))
			record = crossref(web, "10.5555/toy")["records"][0]
			self.assertNotIn("retracted", record)
			self.assertEqual(sum(key.startswith("notices") for key in record), 1)
		plain = crossref(Web(("/works/", work())), "10.5555/toy")["records"][0]
		self.assertFalse([key for key in plain if key.startswith("notices")])

	def test_dispatch_t4_index_t18_unknown_doi(self):
		result = crossref(Web(("/works/", 404)), "10.5555/none")
		self.assertEqual((result["total"], result["records"]), (0, []))
		self.assertIn("openalex", result["notes"][0])

	def test_dispatch_t5_t6_contact(self):
		web = Web(("/works", {"message": {"items": []}}))
		result = crossref(web, "soil moisture sensors", CROSSREF_MAILTO="reader@example.org")
		self.assertEqual(sent(web.urls[0])["mailto"], "reader@example.org")
		self.assertNotIn("example.org", json.dumps(result))
		crossref(web, "soil", NCBI_EMAIL="reader@example.org")
		self.assertNotIn("mailto", web.urls[1])

class SemanticScholar(unittest.TestCase):
	def test_dispatch_t7_years(self):
		web = Web(("search/bulk", {"total": 0, "data": []}))
		scholar(web, "semantic: year_from=2021 coral bleaching")
		first = sent(web.urls[0])
		self.assertEqual((first["query"], first["year"], first["sort"]),
			("coral bleaching", "2021-", "citationCount:desc"))
		scholar(web, "coral year_to=2022", sort="pub_date")
		second = sent(web.urls[1])
		self.assertEqual((second["year"], second["sort"]), ("-2022", "publicationDate:desc"))
		with self.assertRaises(lit.InputError):
			scholar(web, "semantic: year_from=2021")

	def test_dispatch_t8_local_cut(self):
		papers = [{"paperId": str(n), "abstract": "y" * 601} for n in range(40)]
		result = scholar(Web(("bulk", {"total": 900, "data": [{}, *papers]})), "x", 3)
		self.assertEqual((result["returned"], result["total"]), (3, 900))
		self.assertEqual(result["records"][0]["abstract"], "y" * 600 + "\u2026")
		self.assertTrue(result["license_page"].endswith("/product/api/license"))

	def test_dispatch_t9_relevance_degrades(self):
		web = Web(("search/bulk", {"total": 1, "data": [{"paperId": "a"}]}), ("paper/search", 429))
		result = scholar(web, "tides", sort="relevance")
		self.assertEqual((len(web.urls), result["returned"]), (3, 1))
		self.assertIn("429", result["notes"][0])
		self.assertEqual(result["sort"], "citationCount:desc")
		self.assertEqual(len(result["provenance"]["requests"]), 2)
		self.assertTrue(all("api.semanticscholar.org" in url for url in web.urls))

	def test_identifiers(self):
		web = Web(("ARXIV:hep-th%2F9901001", {"paperId": "a", "externalIds": {
			"DOI": "10.5555/a", "PubMed": "5"}, "openAccessPdf": {"url": ""}}), ("ARXIV", 404))
		call = lit.Call(web.client(), "arxiv", "x")
		record = catalogs.paper_by_arxiv(call, "hep-th/9901001")
		self.assertEqual((record["doi"], record["pmid"], record["open_access_pdf"]),
			("10.5555/a", "5", None))
		self.assertIsNone(catalogs.paper_by_arxiv(call, "2105.04321"))

if __name__ == "__main__":
	unittest.main()
```
