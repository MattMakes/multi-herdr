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

FALLBACKS = {
	"arxiv": ("semanticscholar", "openalex"),
	"openalex": ("arxiv", "semanticscholar"),
	"semanticscholar": ("openalex",),
}
PAPER_BY_ARXIV = {
	"semanticscholar": catalogs.paper_by_arxiv,
	"openalex": openalex.work_by_arxiv,
}
KEY_HINTS = {
	"api.semanticscholar.org": "The quota that all anonymous users share is used up.",
	"api.openalex.org": "Without a key, each network has a small daily budget.",
	"eutils.ncbi.nlm.nih.gov": "Without a key, all users of a network share 1 limit.",
}

def clean_fallback(source, value):
	"""Return the indexes that may get the query after `source` fails, in the caller's order."""
	if lit.is_unset(value):
		return ()
	names = list(dict.fromkeys(filter(None, re.split(r"[\s,]+", str(value).lower()))))
	permitted = FALLBACKS.get(source, ())
	if not permitted:
		raise lit.InputError(f"The source {source} has no fallback. If it fails, choose "
			f"{NEXT_CHOICE[source]} as the source of a new run.")
	if set(names) - set(permitted):
		raise lit.InputError(f"The fallback of {source} can only be: " + ", ".join(permitted) + ".")
	return tuple(names)

def note_failure(call, source, reason):
	call.failed.append({"source": source, "reason": reason})

def arxiv_elsewhere(call, wanted, failure, providers):
	"""Look arXiv papers up at the permitted indexes after arXiv failed."""
	first, duplicates = {}, []
	for item in wanted:
		if item.base and item.base in first:
			duplicates.append({"identifier": item.spelling,
				"covered_by": first[item.base].spelling})
		elif item.base:
			first[item.base] = item
	papers = list(first.values())
	tried, late = papers[:ELSEWHERE], papers[ELSEWHERE:]
	failed = [f"arXiv was unavailable ({failure.reason})."]
	for source in providers:
		name = lit.DISPLAY[source]
		try:
			found = {item.base: PAPER_BY_ARXIV[source](call, item.base) for item in tried}
		except lit.ServiceError as error:
			note_failure(call, source, error.reason)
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

def may_switch(call, error, able):
	"""Say if a permitted index can stand in, and remember the ones that lack permission."""
	if not error.unavailable:
		return []
	call.offers = [name for name in able if name not in call.fallback]
	chosen = [name for name in call.fallback if name in able]
	if chosen:
		note_failure(call, call.source, error.reason)
	return chosen

def ask_arxiv(call, text, sort):
	try:
		wanted = arxiv.read_request(text)
	except arxiv.TopicOnly as refusal:
		if not ("openalex" in call.fallback and refusal.words):
			raise
		note_failure(call, "arxiv", "it answers identifier lookups only")
		note = ("arXiv answers identifier lookups only, so OpenAlex searched this topic "
			"by meaning.")
		try:
			return openalex.topic(call, refusal.words, {}, call.limit, [note])
		except lit.ServiceError:
			raise refusal from None
	try:
		return arxiv.lookup(call, wanted)
	except lit.ServiceError as error:
		providers = may_switch(call, error, FALLBACKS["arxiv"])
		if not providers:
			raise
		return arxiv_elsewhere(call, wanted, error, providers)

def switched(call, error, source):
	failed, name = lit.DISPLAY[call.source], lit.DISPLAY[source]
	return f"{failed} was unavailable ({error.reason}). {name} supplied these records."

def ask_scholar(call, text, sort):
	try:
		return catalogs.semantic_scholar(call, text, call.limit, sort)
	except lit.ServiceError as error:
		if not may_switch(call, error, FALLBACKS["semanticscholar"]):
			raise
		words, first, last = catalogs.read_topic(text)
		years = {"year_from": first, "year_to": last}
		notes = [switched(call, error, "openalex")]
		if sort == "pub_date":
			notes.append("OpenAlex puts the closest meaning first, not the newest.")
		try:
			return openalex.topic(call, words, years, call.limit, notes)
		except lit.ServiceError as second:
			note_failure(call, "openalex", second.reason)
			raise error from None

def topic_at_scholar(call, error, argument, settings, sort):
	years = [f"{k}={settings[k]}" for k in ("year_from", "year_to") if k in settings]
	try:
		found = catalogs.semantic_scholar(call, " ".join([argument, *years]),
			openalex.read_cap(settings, call.limit), sort)
	except lit.ServiceError as second:
		note_failure(call, "semanticscholar", second.reason)
		raise error from None
	found["notes"].insert(0, switched(call, error, "semanticscholar"))
	return found

def preprint_elsewhere(call, wanted, result):
	"""Look up an arXiv paper whose DOI is not in OpenAlex."""
	gap = "This DOI is not in OpenAlex yet."
	if "arxiv" not in call.fallback:
		result["notes"].append("This is an arXiv DOI. The source arxiv can look up "
			f"{wanted[0].versioned}, or add --fallback arxiv.")
		return result
	note_failure(call, "openalex", "it has no record of this DOI")
	try:
		return arxiv.lookup(call, wanted, [f"{gap} arXiv supplied this result."])
	except lit.ServiceError as error:
		note_failure(call, "arxiv", error.reason)
		providers = [name for name in call.fallback if name == "semanticscholar"]
		if error.unavailable and providers:
			try:
				found = arxiv_elsewhere(call, wanted, error, providers)
				found["notes"].insert(0, gap)
				return found
			except lit.ServiceError:
				pass
		result["notes"].append(f"arXiv could not be asked either ({error.reason}).")
		return result

def ask_openalex(call, text, sort):
	command, argument, settings = openalex.read_request(text)
	try:
		result = openalex.run(call, text, call.limit, sort)
	except lit.ServiceError as error:
		only_topic = command is None and not {"open_access_only", "work_type", "venue"} & set(settings)
		if not may_switch(call, error, ("semanticscholar",) if only_topic else ()):
			raise
		return topic_at_scholar(call, error, argument, settings, sort)
	doi = lit.read_doi(argument) if command == "openalex_get_work" else None
	preprint = re.fullmatch(r"10\.48550/arxiv\.(.+)", doi or "", re.I)
	wanted = arxiv.read_ids(preprint[1]) if preprint and not result["returned"] else []
	if wanted and all(item.base for item in wanted):
		return preprint_elsewhere(call, wanted, result)
	return result

def rate_advice(client, error):
	"""Name the setting that raises the limit of the host that refused."""
	if error.host == "api.crossref.org":
		faster = "" if client.crossref_mailto else (
			" The setting CROSSREF_MAILTO opens a faster pool.")
		return ["Wait a while before the next try." + faster]
	if error.host not in KEY_HINTS or client.keys[error.host]:
		return []
	return [f"{KEY_HINTS[error.host]} The setting {lit.KEYS[error.host].variable} can hold "
		"your own key."]

def next_step(call, error):
	"""Name the index to ask next. Only Europe PMC has article text."""
	needs_text = call.source == "pubmed" or europepmc.wants_full_text(call.query) is not None
	if error.host == lit.EBI and needs_text:
		return ("No other index of this tool has article text or its licence. The PMC page of "
			"the article can have both.")
	return f"You can choose {NEXT_CHOICE[call.source]} next."

def explain(call, error):
	"""Finish the message of a failure with advice for the caller."""
	source, client = call.source, call.client
	lines = [f"The {lit.DISPLAY[source]} lookup failed. {error.message}"]
	if error.identifiers and error.unavailable:
		lines.append("arXiv is unavailable now for: " + ", ".join(error.identifiers) + ".")
	if error.kind == "rate":
		lines += rate_advice(client, error)
	if error.kind in ("timeout", "network"):
		lines.append("Try again later.")
	error.fallback_failed = [entry for entry in call.failed if entry["source"] != source]
	if error.fallback_failed:
		names = ", ".join(lit.DISPLAY[entry["source"]] for entry in error.fallback_failed)
		lines.append(f"The fallback gave no answer either: {names}.")
	else:
		lines.append(next_step(call, error))
	if call.offers:
		lines.append("To permit another index in the same run, add --fallback "
			+ ",".join(call.offers) + ".")
	error.message = client.scrub(" ".join(lines))
	error.args = (error.message,)
	error.requests = client.scrub(call.requests)
	return error

def finish(call, result, sort):
	"""Add the parts that every index has in common."""
	if sort and "sort" not in result:
		result["notes"].append(f"This {lit.DISPLAY[result['source']]} lookup ignores sort.")
	if call.failed:
		answered = result["source"] if result["source"] != call.source else None
		result["fallback"] = {"failed": call.failed, "answered_by": answered}
	for name in ("top_works", "records"):
		if name in result:
			result[name] = [lit.identified(record) for record in result.pop(name)]
	return call.client.scrub(result)

ROUTES = {
	"arxiv": ask_arxiv,
	"biorxiv": lambda call, text, sort: preprints.run(call, text, call.limit),
	"medrxiv": lambda call, text, sort: preprints.run(call, text, call.limit),
	"crossref": lambda call, text, sort: catalogs.crossref(call, text, call.limit),
	"europepmc": lambda call, text, sort: europepmc.run(call, text, call.limit),
	"openalex": ask_openalex,
	"pubmed": lambda call, text, sort: pubmed.run(call, text, call.limit, sort),
	"semanticscholar": ask_scholar,
}

def search(source, query, limit=None, sort=None, fallback=None, client=None):
	"""Ask 1 index and return the common result. Raises InputError or ServiceError."""
	source = lit.clean_source(source)
	if not isinstance(query, str) or not query.strip():
		raise lit.InputError("query is empty. Give search words or an identifier.")
	limit, sort = lit.clean_limit(limit), lit.clean_sort(sort)
	client = client or lit.Client()
	text = query.strip()
	call = lit.Call(client, source, text)
	call.limit, call.fallback, call.offers = limit, clean_fallback(source, fallback), []
	try:
		return finish(call, ROUTES[source](call, text, sort), sort)
	except lit.InputError as error:
		error.args = (client.scrub(str(error)),)
		raise
	except lit.ServiceError as error:
		raise explain(call, error)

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
	parser.add_argument("--fallback", help="indexes that may get the query after a failure")
	parser.add_argument("--format", choices=("json", "text"), default="json")
	options = parser.parse_args(arguments)
	try:
		result = search(options.source, options.query, options.limit, options.sort,
			options.fallback, client)
	except lit.InputError as error:
		print(json.dumps({"error": {"type": "input", "message": str(error)}},
			ensure_ascii=False, indent=2))
		return 2
	except lit.ServiceError as error:
		print(json.dumps({
			"error": {"type": "service", "kind": error.kind, "status": error.status,
				"message": error.message, "fallback_failed": error.fallback_failed},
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
