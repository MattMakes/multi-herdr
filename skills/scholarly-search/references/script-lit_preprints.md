# lit_preprints.py

The script is the code block of this page.

```python
"""bioRxiv and medRxiv through their shared public API."""
import re
from datetime import timedelta

import lit_common as lit

COMMANDS = {
	"latest": "latest",
	"published": "published",
	"funder": "funder",
	"stats": "stats",
	"usage": "usage",
	"categories": "categories",
}
SETTINGS = ("date_from", "date_to", "days", "offset", "category", "publisher", "until")

BIORXIV_CATEGORIES = [
	"animal behavior and cognition", "biochemistry", "bioengineering", "bioinformatics",
	"biophysics", "cancer biology", "cell biology", "clinical trials", "developmental biology",
	"ecology", "epidemiology", "evolutionary biology", "genetics", "genomics", "immunology",
	"microbiology", "molecular biology", "neuroscience", "paleontology", "pathology",
	"pharmacology and toxicology", "physiology", "plant biology",
	"scientific communication and education", "synthetic biology", "systems biology", "zoology",
]

def value(row, name):
	found = row.get(name)
	return found if found not in ("", "NA", "N/A", None) else None

def ask(call, path, params=()):
	return call.get_json("preprints", path, params, name=lit.DISPLAY[call.source])

def ask_page(call, path, params=()):
	"""Load 1 page of postings. Return (page, entries)."""
	data = ask(call, path, params)
	return data, call.records_in("preprints", data, "collection", name=lit.DISPLAY[call.source])

def page_total(data):
	return lit.number(lit.dig(data, "messages", 0, "total"))

def read_category(settings):
	category = settings.get("category")
	if category is None:
		return None
	category = lit.squeeze(re.sub(r"[_+]", " ", category)).lower()
	if not re.fullmatch(r"[a-z][a-z ,&/-]{1,60}", category):
		raise lit.InputError('category must be a subject name such as "cell biology".')
	return category

def read_window(call, text, settings, default_days):
	"""Return (words left over, window). The window is 2 dates or a number of days."""
	day = r"\d{4}-\d\d-\d\d"
	pair = re.search(rf"(?<!\S)({day})\s*(?:/|\.\.|to|until|\s)\s*({day})(?!\S)", text, re.I)
	first, last = settings.get("date_from"), settings.get("date_to")
	if pair:
		first, last = pair[1], pair[2]
		text = lit.squeeze(text[:pair.start()] + " " + text[pair.end():])
	end = lit.read_day(last, "date_to") if last else call.client.today()
	days = lit.whole(settings.get("days", str(default_days)), "days", 1, 3650)
	start = lit.read_day(first, "date_from") if first else end - timedelta(days=days)
	if start > end:
		raise lit.InputError("date_from is later than date_to.")
	window = {"from": start.isoformat(), "to": end.isoformat(), "days": (end - start).days}
	return text, window

def interval(window):
	return f"{window['from']}/{window['to']}"

def in_category(rows, category, field):
	if not category:
		return rows
	return [r for r in rows if lit.squeeze(r.get(field)).lower().replace("_", " ") == category]

def preprint(row, server):
	doi = value(row, "doi")
	version = value(row, "version")
	published = value(row, "published")
	page = f"https://www.{server}.org/content/{lit.urllib.parse.quote(doi, safe='/')}"
	return {
		"doi": doi,
		"title": lit.clean_title(value(row, "title")),
		"authors": value(row, "authors"),
		"corresponding_author": value(row, "author_corresponding"),
		"institution": value(row, "author_corresponding_institution"),
		"date": value(row, "date"),
		"version": lit.number(version) or version,
		"type": value(row, "type"),
		"license": value(row, "license"),
		"category": value(row, "category"),
		"xml_link": value(row, "jatsxml"),
		"abstract": lit.cut(value(row, "abstract")),
		"funding": value(row, "funder") or value(row, "funding"),
		"journal_doi": published,
		"journal_link": lit.doi_link(published),
		"server": server,
		"link": page + (f"v{lit.segment(version)}" if version else ""),
		"doi_link": lit.doi_link(doi),
	}

def read_offset(settings):
	return lit.whole(settings.get("offset", "0"), "offset", 0, 10**7)

def postings(entries, category=None):
	"""The entries that have a DOI and, on request, 1 category."""
	rows = [r for r in entries if value(r, "doi")]
	return in_category(rows, category, "category")

def records_of(call, rows):
	return [preprint(row, call.source) for row in rows]

def by_doi(call, doi, limit):
	prefix, _, suffix = doi.partition("/")
	_, entries = ask_page(call, f"/details/{call.source}/{prefix}/{lit.segment(suffix)}/na/json")
	rows = postings(entries)
	kept = rows[-lit.bounded(limit):]
	notes = [] if rows else [
		f"{lit.DISPLAY[call.source]} has no preprint with this DOI. The other preprint server "
		"or Crossref may have it."
	]
	return call.result(call.source, "doi-lookup", records_of(call, kept),
		total=len(rows), notes=notes)

def by_window(call, words, window, settings, limit):
	category = read_category(settings)
	offset = read_offset(settings)
	data, entries = ask_page(call, f"/details/{call.source}/{interval(window)}/{offset}/json",
		[("category", category)])
	page = postings(entries)
	phrase = words.lower()

	def fits(row):
		fields = ("title", "abstract", "authors", "category", "doi")
		return any(phrase in lit.squeeze(row.get(name)).lower() for name in fields)

	hits = [r for r in in_category(page, category, "category") if fits(r)]
	notes = [
		"The server offers no word search. This result filters 1 page of the postings from "
		f"{window['from']} to {window['to']}, so it can miss matches."
	] if phrase else []
	kept = hits[:lit.bounded(limit)]
	return call.result(
		call.source, "recent-window-filter" if phrase else "window-list",
		records_of(call, kept), total=len(hits), notes=notes, window=window,
		offset=offset, scanned=len(page), in_window=page_total(data))

def latest(call, text, settings, limit):
	text, window = read_window(call, text, settings, 90)
	if text and not re.fullmatch(r"\d{1,6}", text):
		raise lit.InputError("latest takes a number. Example: latest: 4")
	wanted = lit.bounded(int(text) if text else limit)
	category = read_category(settings)
	path = f"/details/{call.source}/{interval(window)}/"
	params = [("category", category)]
	total = page_total(ask_page(call, path + "0/json", params)[0]) or 0
	rows = []
	if total:
		_, entries = ask_page(call, f"{path}{max(0, total - wanted)}/json", params)
		rows = postings(entries, category)
	return call.result(call.source, "latest", records_of(call, rows[-wanted:]),
		total=total, window=window, notes=["The newest posting comes last."])

def published(call, text, settings, limit):
	text, window = read_window(call, text, settings, 60)
	if text:
		raise lit.InputError("published takes settings only. Example: published: days=30")
	offset = read_offset(settings)
	category, publisher = read_category(settings), settings.get("publisher")
	if publisher is None:
		path = f"/pubs/{call.source}/{interval(window)}/{offset}/json"
	elif call.source != "biorxiv":
		raise lit.InputError("Only biorxiv can filter by publisher.")
	elif not re.fullmatch(r"10\.\d{4,9}", publisher):
		raise lit.InputError("publisher must be a DOI prefix such as 10.5555.")
	else:
		path = f"/publisher/{publisher}/{interval(window)}/{offset}"
	data, entries = ask_page(call, path)
	records = []
	for row in in_category(entries, category, "preprint_category"):
		preprint_doi = value(row, "preprint_doi") or value(row, f"{call.source}_doi")
		journal_doi = value(row, "published_doi")
		records.append({
			"preprint_doi": preprint_doi,
			"preprint_link": lit.doi_link(preprint_doi),
			"journal_doi": journal_doi,
			"journal_link": lit.doi_link(journal_doi),
			"journal": value(row, "published_journal"),
			"preprint_date": value(row, "preprint_date"),
			"published_date": value(row, "published_date"),
			"title": lit.clean_title(value(row, "preprint_title")),
			"authors": value(row, "preprint_authors"),
			"category": value(row, "preprint_category"),
			"abstract": lit.cut(value(row, "preprint_abstract")),
			"corresponding_author": value(row, "preprint_author_corresponding"),
			"institution": value(row, "preprint_author_corresponding_institution"),
			"platform": value(row, "preprint_platform"),
		})
	total = page_total(data)
	return call.result(call.source, "published", records[:lit.bounded(limit)], window=window,
		total=len(records) if category or total is None else total, offset=offset)

def funder(call, text, settings, limit):
	text, window = read_window(call, text, settings, 60)
	shown = re.sub(r"\A(?:https?://)?(?:www\.)?ror\.org/", "", text, flags=re.I).rstrip("/")
	if not re.fullmatch(r"0[a-z0-9]{6}\d\d", shown, re.I):
		raise lit.InputError(
			f"funder takes a ROR identifier of 9 characters, but the value was: {shown[:60]!r}"
		)
	offset = read_offset(settings)
	category = read_category(settings)
	data, entries = ask_page(call, f"/funder/{call.source}/{interval(window)}/{shown.lower()}/{offset}/json",
		[("category", category)])
	rows = postings(entries, category)
	kept = records_of(call, rows[:lit.bounded(limit)])
	total = page_total(data)
	return call.result(call.source, "funder", kept, window=window, offset=offset,
		total=len(rows) if total is None else total)

def statistics(call, kind, text, settings, limit):
	if kind == "stats" and call.source == "medrxiv":
		raise lit.InputError("medRxiv has no posting statistics. Use usage: instead.")
	steps = {"": "m", "m": "m", "monthly": "m", "y": "y", "yearly": "y"}
	step = steps.get(text.lower())
	if step is None:
		raise lit.InputError(f"{kind} takes monthly or yearly. Example: {kind}: yearly until=2022")
	until = settings.get("until")
	if until is not None and not re.fullmatch(r"\d{4}(-(0[1-9]|1[0-2]))?", until):
		raise lit.InputError("until must look like 2022 or 2022-05.")
	path = f"/sum/{step}/json" if kind == "stats" else f"/usage/{step}/{call.source}/json"
	data = ask(call, path)
	tables = [k for k, v in data.items() if k != "messages" and isinstance(v, list)]
	rows = call.records_in("preprints", data, *(tables[:1] or ["collection"]),
		name=lit.DISPLAY[call.source])

	def period(row):
		return str(row.get("month") or row.get("year") or "")

	if until:
		rows = [r for r in rows if period(r) and period(r)[:len(until)] <= until[:len(period(r))]]
	kept = rows[-lit.bounded(limit):]
	notes = ["Only the last rows are shown. Raise limit for more."] if len(kept) < len(rows) else []
	return call.result(call.source, kind, kept, total=len(rows), notes=notes,
		interval="yearly" if step == "y" else "monthly")

def categories(call):
	records = [{"category": name} for name in BIORXIV_CATEGORIES]
	note = "This built-in list belongs to bioRxiv. The live site may have changed since."
	return call.result(call.source, "categories", records, notes=[note], list_of="biorxiv")

def run(call, text, limit):
	if text.strip().lower().rstrip(":") == "categories":
		return categories(call)
	doi = lit.read_doi(text)
	if doi:
		return by_doi(call, doi, limit)
	settings, rest = lit.take_settings(text, SETTINGS)
	command, rest = lit.split_command(rest + " ", COMMANDS)
	windowed = {"latest": latest, "published": published, "funder": funder}
	if command in windowed:
		return windowed[command](call, rest, settings, limit)
	if command in ("stats", "usage"):
		return statistics(call, command, rest, settings, limit)
	if command == "categories":
		return categories(call)
	words, window = read_window(call, rest, settings, 60)
	return by_window(call, words, window, settings, limit)
```
