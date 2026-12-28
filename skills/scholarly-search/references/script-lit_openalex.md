# lit_openalex.py

The script is the code block of this page.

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
USAGE = "openalex_usage"
LONGEST_SEARCH = 1500
SETTINGS = ("year_from", "year_to", "open_access_only", "max_records", "works_sample")
WORK_FIELDS = ",".join([
	"id", "doi", "display_name", "publication_year", "publication_date", "type", "authorships",
	"primary_location", "cited_by_count", "open_access", "is_retracted",
	"abstract_inverted_index",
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
		if command == USAGE:
			if argument:
				raise lit.InputError(f"{USAGE} takes nothing after its colon.")
			return command, "", settings
		if command not in NEEDS:
			raise lit.InputError(
				"Unknown OpenAlex command. Available: " + ", ".join([*NEEDS, USAGE]) + ".")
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
		"retracted": work.get("is_retracted"),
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
	found = [record(item) for item in call.records_in("openalex", data, "results")[:cap]]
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
	if data is None or data.get("id"):
		return data
	found = call.records_in("openalex", data, "results")
	return found[0] if found and found[0].get("id") else None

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
		loaded = {short(item.get("id")): work_record(item) 
			for item in call.records_in("openalex", data, "results")}
	records = [loaded[i] for i in wanted if i in loaded]
	return call.result("openalex", "references", records, total=len(ids),
		citing_work=short(work["id"]), referenced_ids=ids,
		no_record=[i for i in wanted if i not in loaded],
		remote=["referenced_ids"], truncated=len(ids) > len(wanted))

def find_profile(call, path):
	"""Load 1 author or venue. Return None when there is none."""
	data = call.get_json("openalex", path, missing=(404,))
	if data is not None and not data.get("id"):
		raise call.unreadable("openalex", "it holds no profile")
	return data

def get_author(call, argument, settings):
	ident = read_ident(argument) or ""
	if not ident.startswith("A"):
		raise lit.InputError(f"openalex_get_author needs {NEEDS['openalex_get_author']}.")
	sample = lit.whole(settings.get("works_sample", "10"), "works_sample", 1, 50)
	data = find_profile(call, "/authors/" + ident)
	if data is None:
		return absent(call, "author", "author")
	works = call.get_json("openalex", "/works", [
		("filter", f"author.id:{ident}"), ("sort", "cited_by_count:desc"),
		("select", WORK_FIELDS), ("per_page", sample)])
	top = [work_record(item) for item in call.records_in("openalex", works, "results")[:sample]]
	return call.result("openalex", "author", [author_record(data)], remote=["top_works"],
		top_works=top)

def venue(call, argument, cap):
	ident = read_ident(argument) or ""
	issn = re.fullmatch(r"(?:issn\W*)?(\d{4}-\d{3}[\dx])", argument, re.I)
	if not issn and not ident.startswith("S"):
		return listing(call, "/sources", [("search", argument)], "venue-search", venue_record, cap)
	data = find_profile(call, "/sources/" + ("issn:" + issn[1].upper() if issn else ident))
	if data is None:
		return absent(call, "venue", "venue")
	profile = venue_record(data)
	return call.result("openalex", "venue", [profile], remote=list(profile), **profile)

def usage(call):
	"""Show what is left of the daily budget of the caller's key."""
	host = lit.SERVICES["openalex"].host
	if not call.client.keys[host]:
		return call.result("openalex", "usage", [], notes=[
			f"The setting {lit.KEYS[host].variable} is empty. OpenAlex reports an allowance "
			"only for a key, so no request was sent."])
	limits = lit.dig(call.get_json("openalex", "/rate-limit"), "rate_limit")
	if not isinstance(limits, dict):
		raise call.unreadable("openalex", "it holds no allowance")
	names = ("daily_budget_usd", "daily_used_usd", "daily_remaining_usd", "prepaid_balance_usd",
		"resets_at", "resets_in_seconds")
	return call.result("openalex", "usage", [{
		**{name: limits.get(name) for name in names},
		"requests_per_second": lit.dig(limits, "per_second_limits", "all_requests"),
		"semantic_searches_per_second": lit.dig(limits, "per_second_limits", "semantic_search"),
	}])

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
	if command == USAGE:
		return usage(call)
	if command in (None, "openalex_search_works") and len(argument) > LONGEST_SEARCH:
		raise lit.InputError(f"OpenAlex takes at most {LONGEST_SEARCH} characters of search text.")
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
