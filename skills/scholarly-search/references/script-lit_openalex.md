# lit_openalex.py

The script is the code block of this page.

```python
"""OpenAlex: topic search and exact catalog commands."""
import re
from functools import partial

import lit_common as lit

KEYWORDS = "openalex_search_works"
CITATIONS = "openalex_citations"
NEEDS = {
	KEYWORDS: "search words or a filter",
	"openalex_get_work": "a work identifier (W...) or a DOI",
	CITATIONS: "a work identifier (W...) or a DOI",
	"openalex_references": "a work identifier (W...) or a DOI",
	"openalex_search_authors": "a person's name",
	"openalex_get_author": "an author identifier (A...) or an ORCID",
	"openalex_venue_info": "a source identifier (S...), an ISSN or a venue name",
}
NAME_SEARCH = {
	"work": f"{KEYWORDS}: TITLE",
	"author": "openalex_search_authors: NAME",
	"venue": "openalex_venue_info: NAME",
}
USAGE = "openalex_usage"
LONGEST_SEARCH = 1500
DEEPEST = 10000
KEYWORD_SETTINGS = ("sort", "search_in", "page")
SEARCH_SETTINGS = ("work_type", "venue", *KEYWORD_SETTINGS)
SETTINGS = ("year_from", "year_to", "open_access_only", "max_records", "works_sample",
	*SEARCH_SETTINGS)
WORK_TYPES = ("article", "book", "book-chapter", "book-review", "conference-abstract",
	"conference-paper", "data-paper", "dataset", "dissertation", "editorial", "erratum", "letter",
	"other", "paratext", "peer-review", "preprint", "reference-entry", "report", "retraction",
	"review", "software", "software-paper", "standard", "study-registration",
	"supplementary-materials")
ORDERS = {
	"relevance": None,
	"citations": "cited_by_count:desc",
	"date": "publication_date:desc",
}
LISTED_AUTHORS, ALL_AUTHORS = 8, 100
LISTED_TOPICS = 8
SAME_DOI = 20
WORK_FIELDS = ",".join([
	"id", "ids", "doi", "display_name", "publication_year", "publication_date", "type",
	"authorships", "is_authors_truncated", "primary_location", "best_oa_location",
	"cited_by_count", "open_access", "is_retracted", "abstract_inverted_index",
	"language", "biblio", "fwci", "referenced_works_count", "primary_topic", "keywords",
])

def short(ident):
	return str(ident).rsplit("/", 1)[-1] if ident else None

def read_ident(text):
	"""Return W1, A1 or S1 for a bare identifier or an openalex.org address."""
	match = re.fullmatch(
		r"(?:https?://)?(?:(?:api\.)?openalex\.org/(?:works/|authors/|sources/)?)?([WAS]\d{2,12})",
		text.strip(), re.I)
	return match[1].upper() if match else None

def author_step(text):
	"""Return the address step of an author identifier or an ORCID, else None."""
	orcid = re.fullmatch(r"(?:orcid:\s*)?(?:(?:https?://)?orcid\.org/)?((?:\d{4}-){3}\d{3}[\dx])",
		text.strip(), re.I)
	if orcid:
		return "orcid:" + orcid[1].upper()
	ident = read_ident(text) or ""
	return ident if ident.startswith("A") else None

def venue_step(text):
	"""Return the address step of a source identifier or an ISSN, else None."""
	issn = re.fullmatch(r"(?:issn\W*)?(\d{4}-\d{3}[\dx])", text.strip(), re.I)
	if issn:
		return "issn:" + issn[1].upper()
	ident = read_ident(text) or ""
	return ident if ident.startswith("S") else None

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
		if not argument and command != KEYWORDS:
			raise lit.InputError(f"{command} needs {NEEDS[command]}.")
		return command, argument, settings
	ident = read_ident(rest)
	if ident:
		kinds = {"W": "openalex_get_work", "A": "openalex_get_author", "S": "openalex_venue_info"}
		return kinds[ident[0]], ident, settings
	if author_step(rest):
		return "openalex_get_author", rest, settings
	if lit.read_doi(rest):
		return "openalex_get_work", rest, settings
	if not rest:
		raise lit.InputError(
			f"The OpenAlex search has no words. With filters only, use {KEYWORDS}.")
	return None, rest, settings

def refuse_stray_settings(command, settings):
	stray = [name for name in SEARCH_SETTINGS if name in settings]
	if command == CITATIONS and set(stray) <= {"sort", "page"}:
		return
	if stray and command not in (None, KEYWORDS):
		raise lit.InputError(f"{command} does not take {', '.join(stray)}. Only a search for "
			f"works does, and {CITATIONS} takes sort and page.")

def read_cap(settings, limit):
	if "max_records" in settings:
		return lit.whole(settings["max_records"], "max_records", 1, 50)
	return lit.bounded(limit)

def read_page(settings, cap):
	"""Return the page number. OpenAlex refuses a page past its first 10000 works."""
	page = settings.get("page", "1")
	if not re.fullmatch(r"[1-9][0-9]{0,8}", page):
		raise lit.InputError("page must be a whole number, and the first page is 1.")
	last = DEEPEST // cap
	if int(page) > last:
		raise lit.InputError(f"OpenAlex gives only the first {DEEPEST} works of a search. With "
			f"{cap} records on a page, the last page is {last}. Split the search by year.")
	return int(page)

def read_abstract(index):
	"""Put the words of an inverted index back in order."""
	if not isinstance(index, dict):
		return None
	placed = [
		(place, word) for word, places in index.items() if isinstance(places, list)
		for place in places if isinstance(place, int)
	]
	return lit.cut(lit.squeeze(" ".join(word for _, word in sorted(placed))))

def author_detail(authorship):
	author = authorship.get("author")
	return {
		"name": lit.dig(author, "display_name"),
		"author_id": short(lit.dig(author, "id")),
		"orcid": lit.dig(author, "orcid"),
		"position": authorship.get("author_position"),
		"corresponding": authorship.get("is_corresponding"),
		"institutions": [p.get("display_name") for p in lit.rows(authorship, "institutions")],
	}

def read_pmcid(work):
	"""OpenAlex gives the address with or without the letters PMC."""
	digits = re.search(r"(\d+)/?\Z", str(lit.dig(work, "ids", "pmcid") or ""))
	return "PMC" + digits[1] if digits else None

def read_pages(work):
	ends = [lit.dig(work, "biblio", name) for name in ("first_page", "last_page")]
	return "-".join(dict.fromkeys(filter(None, ends))) or None

def yearly_counts(profile):
	"""OpenAlex sorts the years of an author and of a venue differently."""
	names = ("year", "works_count", "cited_by_count")
	years = [{name: row.get(name) for name in names} for row in lit.rows(profile, "counts_by_year")]
	return sorted(years, key=lambda row: row["year"] or 0, reverse=True)

def work_record(work, most_authors=LISTED_AUTHORS):
	doi = lit.read_doi(work.get("doi") or "")
	authorships = lit.rows(work, "authorships")
	details = [author_detail(a) for a in authorships[:most_authors]]
	return {
		"openalex_id": short(work.get("id")),
		"doi": doi,
		"pmid": short(lit.dig(work, "ids", "pmid")),
		"pmcid": read_pmcid(work),
		"title": lit.clean_title(work.get("display_name") or work.get("title")),
		"year": work.get("publication_year"),
		"date": work.get("publication_date"),
		"type": work.get("type"),
		"language": work.get("language"),
		"main_topic": lit.dig(work, "primary_topic", "display_name"),
		"keywords": [k.get("display_name") for k in lit.rows(work, "keywords")],
		"authors": [a["name"] for a in details if a["name"]],
		"author_details": details,
		"author_count": None if work.get("is_authors_truncated") else len(authorships),
		"venue": lit.dig(work, "primary_location", "source", "display_name"),
		"venue_id": short(lit.dig(work, "primary_location", "source", "id")),
		"venue_issn": lit.dig(work, "primary_location", "source", "issn"),
		"volume": lit.dig(work, "biblio", "volume"),
		"issue": lit.dig(work, "biblio", "issue"),
		"pages": read_pages(work),
		"cited_by_count": work.get("cited_by_count"),
		"fwci": work.get("fwci"),
		"reference_count": work.get("referenced_works_count"),
		"open_access": lit.dig(work, "open_access", "is_oa"),
		"open_access_status": lit.dig(work, "open_access", "oa_status"),
		"retracted": work.get("is_retracted"),
		"open_access_link": lit.dig(work, "open_access", "oa_url"),
		"pdf_link": lit.dig(work, "best_oa_location", "pdf_url"),
		"license": lit.dig(work, "best_oa_location", "license"),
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
		"i10_index": lit.dig(author, "summary_stats", "i10_index"),
		"counts_by_year": yearly_counts(author),
		"institutions": [p.get("display_name") for p in places],
		"topics": [t.get("display_name") for t in lit.rows(author, "topics")[:LISTED_TOPICS]],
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
		"i10_index": lit.dig(venue, "summary_stats", "i10_index"),
		"counts_by_year": yearly_counts(venue),
		"open_access": venue.get("is_oa"),
		"homepage": venue.get("homepage_url"),
		"link": venue.get("id"),
	}

def listing(call, path, params, mode, record, cap, notes=(), **extra):
	data = call.get_json("openalex", path, [*params, ("per_page", cap)])
	found = [record(item) for item in call.records_in("openalex", data, "results")[:cap]]
	total = lit.number(lit.dig(data, "meta", "count"))
	total = len(found) if total is None else total
	return call.result("openalex", mode, found, total=total, notes=notes,
		truncated=total > len(found), **extra)

def work_pages(call, params, mode, cap, page, **extra):
	"""List 1 page of works, and name the next page when there is one."""
	result = listing(call, "/works", [*params, ("select", WORK_FIELDS),
		("page", page if page > 1 else None)], mode, work_record, cap, **extra)
	result["truncated"] = result["total"] > page * cap
	reachable = page < DEEPEST // cap
	result["next_page"] = page + 1 if result["truncated"] and reachable else None
	if result["truncated"] and not reachable:
		result["notes"].append(f"OpenAlex gives only the first {DEEPEST} works of a search. "
			"Split the search by year to get the others.")
	if page > 1 and not result["returned"]:
		result["notes"].append(f"Page {page} is past the last page of this search.")
	return result

def venue_ident(call, text):
	"""Return the S identifier of a venue filter. OpenAlex filters by it in both searches."""
	step = venue_step(text)
	if step is None:
		raise lit.InputError("venue must be a source identifier (S...) or an ISSN. "
			f"{NAME_SEARCH['venue']} finds it.")
	if step.startswith("S"):
		return step
	profile = find_entity(call, "/sources/" + step)
	if profile is None:
		raise lit.InputError(unknown("venue", text))
	return short(profile["id"])

def work_filters(call, settings):
	years = lit.span(*lit.year_range(settings))
	open_only = settings.get("open_access_only", "false").lower()
	if open_only not in ("true", "false"):
		raise lit.InputError("open_access_only must be true or false.")
	kind = settings.get("work_type", "").lower()
	if "work_type" in settings and kind not in WORK_TYPES:
		raise lit.InputError("work_type must be one of: " + ", ".join(WORK_TYPES) + ".")
	parts = [f"publication_year:{years}"] if years else []
	parts += ["open_access.is_oa:true"] if open_only == "true" else []
	parts += [f"type:{kind}"] if kind else []
	if "venue" in settings:
		parts.append("primary_location.source.id:" + venue_ident(call, settings["venue"]))
	return ",".join(parts) or None

def read_order(words, settings, flag):
	"""Return a name in ORDERS. The --sort flag wins over the setting."""
	order = {"pub_date": "date"}.get(flag, flag) or settings.get("sort", "").lower()
	order = order or ("relevance" if words else "citations")
	if order not in ORDERS:
		raise lit.InputError("sort must be one of: " + ", ".join(ORDERS) + ".")
	if order == "relevance" and not words:
		raise lit.InputError("The order relevance needs search words.")
	return order

def word_filter(words, settings):
	"""Return the filter for a search in title and abstract, or None for the full text."""
	if "search_in" not in settings:
		return None
	if settings["search_in"].lower() != "title_abstract":
		raise lit.InputError("search_in can only be title_abstract.")
	if not words:
		raise lit.InputError("search_in needs search words.")
	return "title_and_abstract.search:" + lit.squeeze(re.sub(r"[,|!]", " ", words))

def keyword_search(call, words, settings, cap, flag):
	order, page = read_order(words, settings, flag), read_page(settings, cap)
	narrow = word_filter(words, settings)
	filters = ",".join(filter(None, [work_filters(call, settings), narrow])) or None
	if not words and not filters:
		raise lit.InputError(f"{KEYWORDS} needs {NEEDS[KEYWORDS]}.")
	return work_pages(call, [("search", None if narrow else words or None), ("filter", filters),
		("sort", ORDERS[order])], "work-search", cap, page, sort=order)

def find_entity(call, path, params=()):
	"""Load 1 work, author or venue. Return None when there is none."""
	data = call.get_json("openalex", path, params, missing=(404,))
	if data is not None and not data.get("id"):
		raise call.unreadable("openalex", "it holds no record")
	return data

def find_work(call, argument):
	"""Return (work, other works with the same DOI). The work is None when there is none.

	A list leaves retracted and less curated works out unless the request asks for them.
	"""
	fields = ("select", WORK_FIELDS + ",referenced_works")
	ident = read_ident(argument) or ""
	if ident.startswith("W"):
		return find_entity(call, "/works/" + ident, [fields]), []
	doi = None if ident else lit.read_doi(argument)
	if not doi:
		raise lit.InputError(f"This lookup needs {NEEDS['openalex_get_work']}.")
	data = call.get_json("openalex", "/works", [
		("filter", f'doi:"{doi}"'), ("sort", ORDERS["citations"]), ("corpus", "all"),
		("include_pulled", "true"), fields, ("per_page", SAME_DOI)])
	found = [w for w in call.records_in("openalex", data, "results") if w.get("id")]
	return (found[0], found[1:]) if found else (None, [])

def name_others(result, work, others):
	"""Say which work a DOI stands for in this result, and list the other ones."""
	if not others:
		return result
	result["notes"].append(f"{len(others) + 1} works in OpenAlex have this DOI. This result uses "
		f"{short(work['id'])}, which has the most citations: {work.get('cited_by_count')} "
		"citations. other_works_with_this_doi lists the rest.")
	result["other_works_with_this_doi"] = [{
		"openalex_id": short(other["id"]),
		"title": lit.clean_title(other.get("display_name")),
		"year": other.get("publication_year"),
		"cited_by_count": other.get("cited_by_count"),
		"retracted": other.get("is_retracted"),
	} for other in others]
	result["untrusted"]["fields"].append("other_works_with_this_doi")
	return result

def cited_ids(work):
	ids = [short(i) for i in work.get("referenced_works") or []]
	return [i for i in ids if re.fullmatch(r"W\d+", i or "")]

def unknown(what, argument):
	return (f"OpenAlex has no {what} with the identifier {argument}. "
		f"Search by name with {NAME_SEARCH[what]}.")

def absent(call, mode, what, argument):
	return call.result("openalex", mode, [], notes=[unknown(what, argument)])

def about_work(call, command, argument, cap, order, page):
	"""Run a command that needs 1 work."""
	mode, describe = {
		"openalex_get_work": ("work", get_work),
		CITATIONS: ("citations", partial(citations, order=order, page=page)),
		"openalex_references": ("references", references),
	}[command]
	ident = read_ident(argument) or ""
	if command == CITATIONS and ident.startswith("W"):
		return describe(call, {"id": ident}, cap)
	work, others = find_work(call, argument)
	if work is None:
		return absent(call, mode, "work", argument)
	return name_others(describe(call, work, cap), work, others)

def get_work(call, work, cap):
	return call.result("openalex", "work",
		[{**work_record(work, ALL_AUTHORS), "referenced_works": cited_ids(work)}])

def citations(call, work, cap, order, page):
	ident = short(work["id"])
	return work_pages(call, [("filter", f"cites:{ident}"), ("sort", ORDERS[order])], "citations",
		cap, page, cited_work=ident, sort=order)

def references(call, work, cap):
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

def get_author(call, argument, settings):
	step = author_step(argument)
	if step is None:
		raise lit.InputError(f"openalex_get_author needs {NEEDS['openalex_get_author']}.")
	sample = lit.whole(settings.get("works_sample", "10"), "works_sample", 1, 50)
	data = find_entity(call, "/authors/" + step)
	if data is None:
		return absent(call, "author", "author", argument)
	works = call.get_json("openalex", "/works", [
		("filter", f"author.id:{short(data['id'])}"), ("sort", ORDERS["citations"]),
		("select", WORK_FIELDS), ("per_page", sample)])
	top = [work_record(item) for item in call.records_in("openalex", works, "results")[:sample]]
	return call.result("openalex", "author", [author_record(data)], remote=["top_works"],
		top_works=top)

def venue(call, argument, cap):
	step = venue_step(argument)
	if step is None:
		return listing(call, "/sources", [("search", argument)], "venue-search", venue_record, cap)
	data = find_entity(call, "/sources/" + step)
	if data is None:
		return absent(call, "venue", "venue", argument)
	profile = venue_record(data)
	return call.result("openalex", "venue", [profile], remote=list(profile), **profile)

def usage(call):
	"""Show what is left of the daily budget of the caller's key."""
	host = lit.SERVICES["openalex"].host
	if not call.client.keys[host]:
		return call.result("openalex", "usage", [], notes=[
			f"The setting {lit.KEYS[host].variable} is empty. This command needs a key, so no "
			"request was sent. Without a key, each OpenAlex search shows budget_left_usd in "
			"provenance.requests."])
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
	"""Search by meaning. The filters of the keyword search can narrow it."""
	stray = [name for name in KEYWORD_SETTINGS if name in settings]
	if stray:
		raise lit.InputError(f"A search by meaning has 1 fixed order and 1 page. For "
			f"{', '.join(stray)}, use {KEYWORDS}.")
	params = [("search.semantic", words), ("filter", work_filters(call, settings)),
		("select", WORK_FIELDS)]
	return listing(call, "/works", params, "semantic-search", work_record,
		read_cap(settings, limit), notes)

def work_by_arxiv(call, base):
	"""Return the record of 1 arXiv paper through its arXiv DOI, or None."""
	work, _ = find_work(call, f"10.48550/arXiv.{base}")
	return {**work_record(work), "arxiv_id": base} if work else None

def run(call, text, limit, sort=None):
	command, argument, settings = read_request(text)
	refuse_stray_settings(command, settings)
	cap = read_cap(settings, limit)
	if command == USAGE:
		return usage(call)
	if command in (None, KEYWORDS) and len(argument) > LONGEST_SEARCH:
		raise lit.InputError(f"OpenAlex takes at most {LONGEST_SEARCH} characters of search text.")
	if command is None:
		return topic(call, argument, settings, limit)
	if command == KEYWORDS:
		return keyword_search(call, argument, settings, cap, sort)
	if command == "openalex_search_authors":
		return listing(call, "/authors", [("search", argument)], "author-search", author_record, cap)
	if command == "openalex_get_author":
		return get_author(call, argument, settings)
	if command == "openalex_venue_info":
		return venue(call, argument, cap)
	cites = command == CITATIONS
	order = read_order("", settings, sort) if cites else None
	page = read_page(settings, cap) if cites else None
	return about_work(call, command, argument, cap, order, page)
```
