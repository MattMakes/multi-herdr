# lit_catalogs.py

The script is the code block of this page.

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
		if data is not None and not lit.dig(work, "DOI"):
			raise call.unreadable("crossref", "it holds no DOI record")
		records = [crossref_record(work)] if work else []
		notes = [] if records else [
			"Crossref does not hold this DOI. Another agency may have registered it, as "
			"DataCite does for arXiv papers. Try the source arxiv or openalex."
		]
		return call.result("crossref", "doi-lookup", records, notes=notes)
	size = lit.bounded(limit)
	data = call.get_json("crossref", "/works",
		[("query", text), ("rows", size), ("select", CROSSREF_FIELDS)], private)
	found = call.records_in("crossref", data, "message", "items")
	records = [crossref_record(work) for work in found[:size]]
	return call.result("crossref", "search", records,
		total=lit.number(lit.dig(data, "message", "total-results")))

GRAPH = "/graph/v1/"
PAPER_FIELDS = ",".join([
	"abstract", "authors", "citationCount", "externalIds", "openAccessPdf", "paperId",
	"title", "url", "venue", "year",
])
LICENSE_PAGE = "https://www.semanticscholar.org/product/api/license"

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
		spaced = [("query", re.sub(r"(?<=\w)-(?=\w)", " ", words)), *params[1:]]
		try:
			data = call.get_json("s2", GRAPH + "paper/search", [*spaced, ("limit", size)])
		except lit.ServiceError as error:
			if error.kind != "rate":
				raise
			order, data = bulk("citationCount")
			notes.append("Semantic Scholar kept refusing its relevance search with HTTP 429. "
				"These records come from its bulk search, most cited first.")
	else:
		order, data = bulk("publicationDate" if sort == "pub_date" else "citationCount")
	found = call.records_in("s2", data, "data", count=("total",))
	papers = [p for p in found if p.get("paperId")]
	return call.result("semanticscholar", "search", [paper_record(p) for p in papers[:size]],
		total=lit.number(lit.dig(data, "total")), notes=notes, sort=order,
		years=lit.span(first, last), license_page=LICENSE_PAGE)

def paper_by_arxiv(call, base):
	"""Return the record of 1 arXiv paper, or None."""
	data = call.get_json("s2", GRAPH + "paper/ARXIV:" + lit.segment(base),
		[("fields", PAPER_FIELDS)], missing=(404,))
	if data is None:
		return None
	if not data.get("paperId"):
		raise call.unreadable("s2", "it holds no paper")
	return {**paper_record(data), "arxiv_id": base}
```
