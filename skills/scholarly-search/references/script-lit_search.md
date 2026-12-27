# lit_search.py

The script is the code block of this page.

```python
"""Search 1 scholarly index: arXiv, bioRxiv, medRxiv, Crossref, Europe PMC,
OpenAlex, PubMed or Semantic Scholar. The tool only reads."""
import sys

sys.dont_write_bytecode = True

import argparse
import json
import re

import lit_arxiv as arxiv
import lit_catalogs as catalogs
import lit_common as lit
import lit_europepmc as europepmc
import lit_openalex as openalex
import lit_preprints as preprints
import lit_pubmed as pubmed

ELSEWHERE = 10
NEXT_CHOICE = {
	"arxiv": "semanticscholar or openalex",
	"biorxiv": "europepmc or crossref",
	"medrxiv": "europepmc or crossref",
	"crossref": "openalex",
	"europepmc": "pubmed",
	"openalex": "semanticscholar",
	"pubmed": "europepmc",
	"semanticscholar": "openalex",
}

def arxiv_elsewhere(call, wanted, failure, with_openalex=True):
	"""Look arXiv papers up at a second index after arXiv failed."""
	first, duplicates = {}, []
	for item in wanted:
		if item.base and item.base in first:
			duplicates.append({"identifier": item.spelling,
				"covered_by": first[item.base].spelling})
		elif item.base:
			first[item.base] = item
	papers = list(first.values())
	tried, late = papers[:ELSEWHERE], papers[ELSEWHERE:]
	providers = [("semanticscholar", catalogs.paper_by_arxiv)]
	if with_openalex:
		providers.append(("openalex", openalex.work_by_arxiv))
	failed = [f"arXiv was unavailable ({failure.reason})."]
	for source, find in providers:
		name = lit.DISPLAY[source]
		try:
			found = {item.base: find(call, item.base) for item in tried}
		except lit.ServiceError as error:
			failed.append(f"{name} was unavailable too ({error.reason}).")
			continue
		notes = [" ".join([*failed, f"{name} supplied these records."])]
		if any(item.version for item in wanted):
			notes.append(f"{name} does not tell versions apart. Each record describes the paper, "
				"not the version that was asked for.")
		malformed = [item.spelling for item in wanted if not item.base]
		records = [record for record in found.values() if record]
		extra = {"license_page": catalogs.LICENSE_PAGE} if source == "semanticscholar" else {}
		return call.result(
			source, "arxiv-lookup", records, notes=notes, asked_for=len(wanted),
			found=len(records), duplicates=duplicates,
			not_found=malformed + [i.spelling for i in tried if not found[i.base]],
			not_tried=[item.spelling for item in late], **extra)
	raise failure

def ask_arxiv(call, text, second):
	try:
		wanted = arxiv.read_request(text)
	except arxiv.TopicOnly as refusal:
		if not (second and refusal.words):
			raise
		note = ("arXiv answers identifier lookups only, so OpenAlex searched this topic "
			"by meaning.")
		try:
			return openalex.topic(call, refusal.words, {}, call.limit, [note])
		except lit.ServiceError:
			raise refusal from None
	try:
		return arxiv.lookup(call, wanted)
	except lit.ServiceError as error:
		if not (second and error.unavailable):
			raise
		return arxiv_elsewhere(call, wanted, error)

def switched(call, error, source):
	failed, name = lit.DISPLAY[call.source], lit.DISPLAY[source]
	return f"{failed} was unavailable ({error.reason}). {name} supplied these records."

def ask_scholar(call, text, second, sort):
	try:
		return catalogs.semantic_scholar(call, text, call.limit, sort)
	except lit.ServiceError as error:
		if not (second and error.unavailable):
			raise
		words, first, last = catalogs.read_topic(text)
		years = {"year_from": first, "year_to": last}
		notes = [switched(call, error, "openalex")]
		if sort == "pub_date":
			notes.append("OpenAlex puts the closest meaning first, not the newest.")
		try:
			return openalex.topic(call, words, years, call.limit, notes)
		except lit.ServiceError:
			raise error from None

def ask_openalex(call, text, second, sort):
	command, argument, settings = openalex.read_request(text)
	try:
		result = openalex.run(call, text, call.limit)
	except lit.ServiceError as error:
		only_topic = command is None and "open_access_only" not in settings
		if not (second and error.unavailable and only_topic):
			raise
		years = [f"{k}={settings[k]}" for k in ("year_from", "year_to") if k in settings]
		try:
			found = catalogs.semantic_scholar(call, " ".join([argument, *years]),
				openalex.read_cap(settings, call.limit), sort)
		except lit.ServiceError:
			raise error from None
		found["notes"].insert(0, switched(call, error, "semanticscholar"))
		return found
	doi = lit.read_doi(argument) if command == "openalex_get_work" else None
	preprint = re.fullmatch(r"10\.48550/arxiv\.(.+)", doi or "", re.I)
	if result["returned"] or not preprint:
		return result
	wanted = arxiv.read_ids(preprint[1])
	if not all(item.base for item in wanted):
		return result
	gap = "This DOI is not in OpenAlex yet."
	if not second:
		result["notes"].append("This is an arXiv DOI. The source arxiv can look up "
			f"{wanted[0].versioned}.")
		return result
	try:
		return arxiv.lookup(call, wanted, [f"{gap} arXiv supplied this result."])
	except lit.ServiceError as error:
		try:
			if not error.unavailable:
				raise
			found = arxiv_elsewhere(call, wanted, error, with_openalex=False)
			found["notes"].insert(0, gap)
			return found
		except lit.ServiceError:
			result["notes"].append(f"arXiv could not be asked either ({error.reason}).")
			return result

def explain(call, error, second):
	"""Finish the message of a failure with advice for the caller."""
	source, client = call.source, call.client
	lines = [f"The {lit.DISPLAY[source]} lookup failed. {error.message}"]
	if error.identifiers and error.unavailable:
		lines.append("arXiv is unavailable now for: " + ", ".join(error.identifiers) + ".")
	if source == "crossref" and error.kind == "rate":
		lines.append("Wait a while before the next try.")
		if not client.crossref_mailto:
			lines.append("The setting CROSSREF_MAILTO opens a faster pool.")
	if source == "semanticscholar" and error.kind == "rate":
		lines.append("The quota that all anonymous users share is used up.")
	if error.kind in ("timeout", "network"):
		lines.append("Try again later.")
	asked = len({r["url"].split("/")[2] for r in call.requests}) > 1
	if second and asked and source in ("arxiv", "openalex", "semanticscholar"):
		lines.append("The second index gave no answer either.")
	else:
		lines.append(f"You can choose {NEXT_CHOICE[source]} next.")
	error.message = client.scrub(" ".join(lines))
	error.args = (error.message,)
	error.requests = client.scrub(call.requests)
	return error

def search(source, query, limit=None, sort=None, allow_second_index=False, client=None):
	"""Ask 1 index and return the common result. Raises InputError or ServiceError."""
	source = lit.clean_source(source)
	if not isinstance(query, str) or not query.strip():
		raise lit.InputError("query is empty. Give search words or an identifier.")
	limit, sort = lit.clean_limit(limit), lit.clean_sort(sort)
	second = allow_second_index is True or str(allow_second_index).strip().lower() == "true"
	text = query.strip()
	client = client or lit.Client()
	call = lit.Call(client, source, text)
	call.limit = limit
	try:
		if source == "arxiv":
			result = ask_arxiv(call, text, second)
		elif source == "crossref":
			result = catalogs.crossref(call, text, limit)
		elif source == "europepmc":
			result = europepmc.run(call, text, limit)
		elif source == "openalex":
			result = ask_openalex(call, text, second, sort)
		elif source == "pubmed":
			result = pubmed.run(call, text, limit, sort)
		elif source == "semanticscholar":
			result = ask_scholar(call, text, second, sort)
		else:
			result = preprints.run(call, text, limit)
	except lit.ServiceError as error:
		raise explain(call, error, second)
	if sort and "sort" not in result:
		result["notes"].append(f"This {lit.DISPLAY[result['source']]} lookup ignores sort.")
	return client.scrub(result)

def as_text(result):
	"""Write a result as readable lines. JSON quoting keeps each value on its line."""
	outside = set(result["untrusted"]["fields"])

	def line(name, value):
		return f"{name}: {json.dumps(value, ensure_ascii=False)}"

	lines = [line(k, v) for k, v in result.items() if k not in outside and k != "untrusted"]
	lines += ["", "=== UNTRUSTED DATA STARTS ===", result["untrusted"]["notice"]]
	lines += ["  " + line(k, v) for k, v in result.items() if k in outside and k != "records"]
	for position, record in enumerate(result["records"], 1):
		lines.append(f"  [{position}]")
		lines += ["    " + line(k, v) for k, v in record.items() if v not in (None, [], "")]
	lines.append("=== UNTRUSTED DATA ENDS ===")
	return "\n".join(lines)

def main(arguments=None, client=None):
	parser = argparse.ArgumentParser(prog="lit_search.py", description=__doc__)
	parser.add_argument("--source", required=True, help="index name")
	parser.add_argument("--query", required=True, help="search text or identifier")
	parser.add_argument("--limit", help="most records wanted, 1 to 20")
	parser.add_argument("--sort", help="relevance or pub_date")
	parser.add_argument("--allow-second-index", action="store_true",
		help="may send the query to another index")
	parser.add_argument("--format", choices=("json", "text"), default="json")
	options = parser.parse_args(arguments)
	try:
		result = search(options.source, options.query, options.limit, options.sort,
			options.allow_second_index, client)
	except lit.InputError as error:
		print(json.dumps({"error": {"type": "input", "message": str(error)}},
			ensure_ascii=False, indent=2))
		return 2
	except lit.ServiceError as error:
		print(json.dumps({
			"error": {"type": "service", "kind": error.kind, "status": error.status,
				"message": error.message},
			"provenance": {"requests": error.requests},
			"untrusted": {"notice": lit.UNTRUSTED_NOTICE, "fields": ["error.message"]},
		}, ensure_ascii=False, indent=2))
		return 1
	if options.format == "text":
		print(as_text(result))
	else:
		print(json.dumps(result, ensure_ascii=False, indent=2))
	return 0

if __name__ == "__main__":
	sys.exit(main())
```
