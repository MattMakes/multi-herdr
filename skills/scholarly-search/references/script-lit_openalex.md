# lit_openalex.py

Block 1 is the script, block 2 is its test.

```python
"""OpenAlex: topic search and exact catalog commands."""
import re

import lit_common as lit

NEEDS = {
	"openalex_search_works": "search words",
	"openalex_get_work": "a work identifier (W...) or a DOI",
	"openalex_citations": "a work identifier (W...) or a DOI",
	"openalex_references": "a work identifier (W...) or a DOI",
	"openalex_search_authors": "a person's name",
	"openalex_get_author": "an author identifier (A...)",
	"openalex_venue_info": "a source identifier (S...), an ISSN or a venue name",
}
SETTINGS = ("year_from", "year_to", "open_access_only", "max_records", "works_sample")
WORK_FIELDS = ",".join([
	"id", "doi", "display_name", "publication_year", "publication_date", "type", "authorships",
	"primary_location", "cited_by_count", "open_access", "abstract_inverted_index",
])

def short(ident):
	return str(ident).rsplit("/", 1)[-1] if ident else None

def read_ident(text):
	"""Return W1, A1 or S1 for a bare identifier or an openalex.org address."""
	match = re.fullmatch(
		r"(?:https?://)?(?:(?:api\.)?openalex\.org/(?:works/|authors/|sources/)?)?([WAS]\d{2,12})",
		text.strip(), re.I)
	return match[1].upper() if match else None

def read_request(text):
	"""Return (command, argument, settings). The command is None for a topic."""
	settings, rest = lit.take_settings(text, SETTINGS)
	match = re.match(r"(openalex_\w+)\s*:?\s*(.*)\Z", rest, re.I | re.S)
	if match:
		command, argument = match[1].lower(), match[2].strip()
		if command not in NEEDS:
			raise lit.InputError("Unknown OpenAlex command. Available: " + ", ".join(NEEDS) + ".")
		if not argument:
			raise lit.InputError(f"{command} needs {NEEDS[command]}.")
		return command, argument, settings
	ident = read_ident(rest)
	if ident:
		kinds = {"W": "openalex_get_work", "A": "openalex_get_author", "S": "openalex_venue_info"}
		return kinds[ident[0]], ident, settings
	if lit.read_doi(rest):
		return "openalex_get_work", rest, settings
	if not rest:
		raise lit.InputError("The OpenAlex search has no words.")
	return None, rest, settings

def read_cap(settings, limit):
	if "max_records" in settings:
		return lit.whole(settings["max_records"], "max_records", 1, 50)
	return lit.bounded(limit)

def read_abstract(index):
	"""Put the words of an inverted index back in order."""
	if not isinstance(index, dict):
		return None
	placed = [
		(place, word) for word, places in index.items() if isinstance(places, list)
		for place in places if isinstance(place, int)
	]
	return lit.cut(lit.squeeze(" ".join(word for _, word in sorted(placed))))

def work_record(work):
	doi = lit.read_doi(work.get("doi") or "")
	names = [lit.dig(a, "author", "display_name") for a in lit.rows(work, "authorships")]
	return {
		"openalex_id": short(work.get("id")),
		"doi": doi,
		"title": lit.clean_title(work.get("display_name") or work.get("title")),
		"year": work.get("publication_year"),
		"date": work.get("publication_date"),
		"type": work.get("type"),
		"authors": [n for n in names if n][:8],
		"venue": lit.dig(work, "primary_location", "source", "display_name"),
		"cited_by_count": work.get("cited_by_count"),
		"open_access": lit.dig(work, "open_access", "is_oa"),
		"open_access_link": lit.dig(work, "open_access", "oa_url"),
		"abstract": read_abstract(work.get("abstract_inverted_index")),
		"link": work.get("id"),
		"doi_link": lit.doi_link(doi),
	}

def author_record(author):
	places = lit.rows(author, "last_known_institutions")
	return {
		"author_id": short(author.get("id")),
		"name": author.get("display_name"),
		"orcid": author.get("orcid"),
		"works_count": author.get("works_count"),
		"cited_by_count": author.get("cited_by_count"),
		"h_index": lit.dig(author, "summary_stats", "h_index"),
		"institutions": [p.get("display_name") for p in places],
		"topics": [t.get("display_name") for t in lit.rows(author, "topics")[:5]],
		"link": author.get("id"),
	}

def venue_record(venue):
	return {
		"venue_id": short(venue.get("id")),
		"name": venue.get("display_name"),
		"issn_l": venue.get("issn_l"),
		"issn": venue.get("issn"),
		"publisher": venue.get("host_organization_name"),
		"type": venue.get("type"),
		"works_count": venue.get("works_count"),
		"cited_by_count": venue.get("cited_by_count"),
		"h_index": lit.dig(venue, "summary_stats", "h_index"),
		"open_access": venue.get("is_oa"),
		"link": venue.get("id"),
	}

def listing(call, path, params, mode, record, cap, notes=(), **extra):
	data = call.get_json("openalex", path, [*params, ("per_page", cap)])
	found = [record(item) for item in lit.rows(data, "results")[:cap]]
	total = lit.number(lit.dig(data, "meta", "count"))
	total = len(found) if total is None else total
	return call.result("openalex", mode, found, total=total, notes=notes,
		truncated=total > len(found), **extra)

def work_filters(settings):
	years = lit.span(*lit.year_range(settings))
	open_only = settings.get("open_access_only", "false").lower()
	if open_only not in ("true", "false"):
		raise lit.InputError("open_access_only must be true or false.")
	parts = [f"publication_year:{years}"] if years else []
	parts += ["open_access.is_oa:true"] if open_only == "true" else []
	return ",".join(parts) or None

def find_work(call, argument):
	"""Load 1 work by identifier or DOI. Return None when there is none."""
	ident = read_ident(argument)
	doi = None if ident else lit.read_doi(argument)
	if not doi and not (ident or "").startswith("W"):
		raise lit.InputError(f"This lookup needs {NEEDS['openalex_get_work']}.")
	step = "doi:" + lit.segment(doi) if doi else ident
	data = call.get_json("openalex", "/works/" + step,
		[("select", WORK_FIELDS + ",referenced_works")], missing=(404,))
	work = data if lit.dig(data, "id") else lit.dig(data, "results", 0)
	return work if lit.dig(work, "id") else None

def cited_ids(work):
	ids = [short(i) for i in work.get("referenced_works") or []]
	return [i for i in ids if re.fullmatch(r"W\d+", i or "")]

def absent(call, mode, what):
	return call.result("openalex", mode, [], notes=[f"OpenAlex has no {what} with this identifier."])

def get_work(call, argument):
	work = find_work(call, argument)
	if work is None:
		return absent(call, "work", "work")
	return call.result("openalex", "work",
		[{**work_record(work), "referenced_works": cited_ids(work)}])

def citations(call, argument, cap):
	ident = read_ident(argument)
	if not ident:
		work = find_work(call, argument)
		if work is None:
			return absent(call, "citations", "work")
		ident = short(work["id"])
	if not re.fullmatch(r"W\d+", ident):
		raise lit.InputError(f"openalex_citations needs {NEEDS['openalex_citations']}.")
	return listing(call, "/works", [("filter", f"cites:{ident}"), ("select", WORK_FIELDS)],
		"citations", work_record, cap, cited_work=ident)

def references(call, argument, cap):
	work = find_work(call, argument)
	if work is None:
		return absent(call, "references", "work")
	ids = cited_ids(work)
	wanted, loaded = ids[:cap], {}
	if wanted:
		data = call.get_json("openalex", "/works", [
			("filter", "ids.openalex:" + "|".join(wanted)), ("select", WORK_FIELDS),
			("per_page", len(wanted))])
		loaded = {short(item.get("id")): work_record(item) for item in lit.rows(data, "results")}
	records = [loaded[i] for i in wanted if i in loaded]
	return call.result("openalex", "references", records, total=len(ids),
		citing_work=short(work["id"]), referenced_ids=ids,
		no_record=[i for i in wanted if i not in loaded],
		remote=["referenced_ids"], truncated=len(ids) > len(wanted))

def get_author(call, argument, settings):
	ident = read_ident(argument) or ""
	if not ident.startswith("A"):
		raise lit.InputError(f"openalex_get_author needs {NEEDS['openalex_get_author']}.")
	sample = lit.whole(settings.get("works_sample", "10"), "works_sample", 1, 50)
	data = call.get_json("openalex", "/authors/" + ident, missing=(404,))
	if not lit.dig(data, "id"):
		return absent(call, "author", "author")
	works = call.get_json("openalex", "/works", [
		("filter", f"author.id:{ident}"), ("sort", "cited_by_count:desc"),
		("select", WORK_FIELDS), ("per_page", sample)])
	top = [work_record(item) for item in lit.rows(works, "results")[:sample]]
	return call.result("openalex", "author", [author_record(data)], remote=["top_works"],
		top_works=top)

def venue(call, argument, cap):
	ident = read_ident(argument) or ""
	issn = re.fullmatch(r"(?:issn\W*)?(\d{4}-\d{3}[\dx])", argument, re.I)
	if not issn and not ident.startswith("S"):
		return listing(call, "/sources", [("search", argument)], "venue-search", venue_record, cap)
	data = call.get_json("openalex", "/sources/" + ("issn:" + issn[1].upper() if issn else ident),
		missing=(404,))
	if not lit.dig(data, "id"):
		return absent(call, "venue", "venue")
	profile = venue_record(data)
	return call.result("openalex", "venue", [profile], remote=list(profile), **profile)

def topic(call, words, settings, limit, notes=()):
	"""Search by meaning. Years and open access can narrow it."""
	params = [("search.semantic", words), ("filter", work_filters(settings)),
		("select", WORK_FIELDS)]
	return listing(call, "/works", params, "semantic-search", work_record,
		read_cap(settings, limit), notes)

def work_by_arxiv(call, base):
	"""Return the record of 1 arXiv paper through its arXiv DOI, or None."""
	work = find_work(call, f"10.48550/arXiv.{base}")
	return {**work_record(work), "arxiv_id": base} if work else None

def run(call, text, limit):
	command, argument, settings = read_request(text)
	cap = read_cap(settings, limit)
	if command is None:
		return topic(call, argument, settings, limit)
	if command == "openalex_search_works":
		return listing(call, "/works", [
			("search", argument), ("filter", work_filters(settings)), ("select", WORK_FIELDS),
		], "work-search", work_record, cap)
	if command == "openalex_get_work":
		return get_work(call, argument)
	if command == "openalex_search_authors":
		return listing(call, "/authors", [("search", argument)], "author-search", author_record, cap)
	if command == "openalex_get_author":
		return get_author(call, argument, settings)
	capped = {"openalex_citations": citations, "openalex_references": references}
	return capped.get(command, venue)(call, argument, cap)
```

```python
import unittest

import lit_common as lit
import lit_openalex as openalex
from test_lit_common import Web, sent

HOME = "https://openalex.org/"

def work(ident, **more):
	return {"id": HOME + ident, "display_name": "Toy " + ident, **more}

def listed(*items, count=None):
	return {"meta": {"count": len(items) if count is None else count}, "results": list(items)}

def run(web, text, limit=None):
	return openalex.run(lit.Call(web.client(), "openalex", text), text, limit)

class OpenAlex(unittest.TestCase):
	def test_id_t14_restricted_search(self):
		web = Web(("/works?", listed(*(work(f"W{n}") for n in range(10, 16)), count=80)))
		result = run(web, "openalex_search_works:open_access_only=true urban heat "
			"islands max_records=4 year_to=2021 year_from=2019")
		first = sent(web.urls[0])
		self.assertEqual((first["search"], first["filter"], first["per_page"]), (
			"urban heat islands", "publication_year:2019-2021,open_access.is_oa:true", "4"))
		self.assertEqual((result["returned"], result["total"], result["truncated"]), (4, 80, True))

	def test_id_t15_lookups_agree(self):
		base = work("W7000001", referenced_works=[HOME + "W7000002", HOME + "W7000009"],
			abstract_inverted_index={"study": [2], "City": [0], "heat": [1]})
		web = Web(("/works/", base), ("cites", listed(work("W7000003"))),
			("ids.openalex", listed(work("W7000002"))))
		record = run(web, "openalex_get_work:W7000001")["records"][0]
		self.assertEqual(record["abstract"], "City heat study")
		self.assertEqual(record["referenced_works"], ["W7000002", "W7000009"])
		for argument in ("W7000001", "10.5555/toy"):
			cited = run(web, "openalex_citations:" + argument)
			self.assertEqual(cited["records"][0]["openalex_id"], "W7000003")
			self.assertEqual(sent(web.urls[-1])["filter"], "cites:W7000001")
		result = run(web, "openalex_references:W7000001")
		self.assertEqual(result["records"][0]["openalex_id"], "W7000002")
		self.assertEqual((result["referenced_ids"], result["no_record"]),
			(["W7000002", "W7000009"], ["W7000009"]))

	def test_id_t16_profiles(self):
		author = {"id": HOME + "A7000010", "display_name": "Mira Solberg",
			"summary_stats": {"h_index": 7}}
		venue = {"id": HOME + "S7000020", "display_name": "Journal of Invented Climates"}
		web = Web(("/authors?", listed(author)), ("/authors/A7000010", author),
			("author.id", listed(work("W11"), work("W12"))), ("/sources", venue))
		found = run(web, "openalex_search_authors: Mira Solberg")["records"][0]
		self.assertEqual((found["author_id"], found["h_index"]), ("A7000010", 7))
		profile = run(web, "openalex_get_author: A7000010 works_sample=1")
		self.assertEqual(len(profile["top_works"]), 1)
		self.assertEqual(sent(web.urls[-1])["per_page"], "1")
		for argument, step in (("S7000020", "S7000020"), ("1234-567x", "issn:1234-567X")):
			result = run(web, "openalex_venue_info: " + argument)
			self.assertTrue(web.urls[-1].endswith("/sources/" + step))
			self.assertEqual((result["name"], result["returned"]),
				("Journal of Invented Climates", 1))
			self.assertEqual(result["records"][0]["venue_id"], "S7000020")

	def test_venue_name_runs_a_search(self):
		web = Web(("/sources?search=", listed()))
		self.assertEqual(run(web, "openalex_venue_info: Toy")["mode"], "venue-search")

	def test_topic_is_a_search_by_meaning(self):
		web = Web(("/works?", listed(work("W11"))))
		run(web, "coral reef acoustics year_from=2020")
		first = sent(web.urls[0])
		self.assertEqual((first["search.semantic"], first["filter"]),
			("coral reef acoustics", "publication_year:2020-"))

	def test_unknown_work(self):
		for reply in (404, listed()):
			result = run(Web(("/works/doi:10.5555%2Fx", reply)), "10.5555/x")
			self.assertEqual((result["returned"], len(result["notes"])), (0, 1))

	def test_refusals(self):
		for text, why in (("openalex_get_work:", "DOI"), ("openalex_venue_info", "ISSN"),
				("openalex_get_author: Mira", "author identifier"),
				("openalex_citations: A7000010", "work identifier"),
				("openalex_usage: now", "Unknown"),
				("heat open_access_only=yes", "true or false"),
				("heat year_from=2021,type:x", "4 digits")):
			web = Web()
			with self.assertRaisesRegex(lit.InputError, why):
				run(web, text)
			self.assertEqual(web.urls, [])

if __name__ == "__main__":
	unittest.main()
```
