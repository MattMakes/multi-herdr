# lit_preprints.py

Block 1 is the script, block 2 is its test.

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

BIORXIV_CATEGORIES = sorted([
	"zoology", "plant biology", "ecology", "paleontology", "evolutionary biology",
	"animal behavior and cognition", "neuroscience", "physiology", "genetics", "biochemistry",
	"molecular biology", "cell biology", "developmental biology", "genomics", "bioinformatics",
	"systems biology", "synthetic biology", "bioengineering", "biophysics", "microbiology",
	"immunology", "pathology", "cancer biology", "pharmacology and toxicology", "epidemiology",
	"clinical trials", "scientific communication and education",
])

def value(row, name):
	found = row.get(name)
	return found if found not in ("", "NA", "N/A", None) else None

def ask(call, path, params=()):
	return call.get_json("preprints", path, params, name=lit.DISPLAY[call.source])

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

def postings(data, category=None):
	"""The entries that have a DOI and, on request, 1 category."""
	rows = [r for r in lit.rows(data, "collection") if value(r, "doi")]
	return in_category(rows, category, "category")

def records_of(call, rows):
	return [preprint(row, call.source) for row in rows]

def by_doi(call, doi, limit):
	prefix, _, suffix = doi.partition("/")
	data = ask(call, f"/details/{call.source}/{prefix}/{lit.segment(suffix)}/na/json")
	rows = postings(data)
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
	data = ask(call, f"/details/{call.source}/{interval(window)}/{offset}/json",
		[("category", category)])
	page = postings(data)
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
	total = page_total(ask(call, path + "0/json", params)) or 0
	rows = []
	if total:
		data = ask(call, f"{path}{max(0, total - wanted)}/json", params)
		rows = postings(data, category)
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
	data = ask(call, path)
	records = []
	for row in in_category(lit.rows(data, "collection"), category, "preprint_category"):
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
	data = ask(call, f"/funder/{call.source}/{interval(window)}/{shown.lower()}/{offset}/json",
		[("category", category)])
	rows = postings(data, category)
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
	data = ask(call, path) or {}
	rows = next((lit.rows(v) for k, v in data.items() if k != "messages" and lit.rows(v)), [])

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

```python
import unittest

import lit_common as lit
import lit_preprints as preprints
from test_lit_common import Web

def posting(title, doi="10.1101/1", **more):
	return {"title": title, "doi": doi, "version": "2", "published": "NA", **more}

def page(*rows, total=None):
	return {"messages": [{"total": str(total or len(rows))}], "collection": list(rows)}

def run(web, text, limit=None, source="biorxiv"):
	return preprints.run(lit.Call(web.client(), source, text), text, limit)

class Preprints(unittest.TestCase):
	def test_accept_t6_word_filter(self):
		web = Web(("details", page(posting("Growth of lichen on basalt"),
			posting("Moth wing scales"), posting("Lichen", doi=""))))
		result = run(web, "Lichen", 5)
		self.assertEqual([r["title"] for r in result["records"]], ["Growth of lichen on basalt"])
		self.assertEqual((result["mode"], result["window"]["days"]), ("recent-window-filter", 60))
		self.assertTrue(web.urls[0].endswith("/details/biorxiv/2024-05-01/2024-06-30/0/json"))
		self.assertIn("2024-05-01", result["notes"][0])

	def test_accept_t7_doi(self):
		doi = "10.1101/2024.05.06.24300777"
		web = Web(("details", page(posting("Toy", doi))))
		for text in (doi, f"doi:{doi}.", "https://doi.org/10.1101%2F2024.05.06.24300777"):
			result = run(web, text, source="medrxiv")
			self.assertEqual((result["mode"], result["records"][0]["doi"]), ("doi-lookup", doi))
			self.assertTrue(web.urls[-1].endswith(f"/details/medrxiv/{doi}/na/json"))
		record = result["records"][0]
		self.assertEqual(record["link"], f"https://www.medrxiv.org/content/{doi}v2")
		self.assertIsNone(record["journal_doi"])

	def test_index_t14_route_stays_fixed(self):
		web = Web(("details", page()))
		with self.assertRaises(lit.InputError):
			run(web, "10.5555/../../usage?x=1")
		self.assertEqual(web.urls, [])
		run(web, "10.5555/a/b?x=1#y")
		self.assertTrue(web.urls[0].endswith("/details/biorxiv/10.5555/a%2Fb%3Fx%3D1%23y/na/json"))

	def test_index_t15_latest(self):
		rows = [posting(f"P{n}") for n in range(4)]
		web = Web(("/0/json", page(total=50)), ("/46/json", page(*rows, total=50)))
		result = run(web, "latest: 4")
		self.assertEqual((result["returned"], result["window"]["days"]), (4, 90))
		self.assertEqual(len(result["provenance"]["requests"]), 2)
		web = Web(("/0/json", page(*rows)))
		self.assertEqual(run(web, "latest 9")["returned"], 4)

	def test_index_t16_yearly_statistics(self):
		rows = [{"year": str(y), "new_papers": y} for y in (2021, 2022, 2023)]
		web = Web(("/sum/y/json", {"messages": [{"status": "ok"}], "toy statistics": rows}))
		result = run(web, "stats: yearly until=2022")
		self.assertEqual([r["year"] for r in result["records"]], ["2021", "2022"])
		rows = [{"month": m} for m in ("2021-12", "2022-01", "2022-02")]
		web = Web(("/usage/m/medrxiv/json", {"toy": rows}))
		result = run(web, "usage: until=2022-01", source="medrxiv")
		self.assertEqual([r["month"] for r in result["records"]], ["2021-12", "2022-01"])

	def test_windows(self):
		web = Web(("details", page()))
		same = "/2024-01-01/2024-01-31/30/json"
		for text in ("moth 2024-01-01/2024-01-31 offset=30",
				"moth 2024-01-01 to 2024-01-31 offset=30",
				"moth date_from=2024-01-01 date_to=2024-01-31 offset=30"):
			run(web, text)
			self.assertTrue(web.urls[-1].endswith(same), web.urls[-1])
		run(web, 'days=7 category="cell biology"')
		self.assertTrue(web.urls[-1].endswith("/2024-06-23/2024-06-30/0/json?category=cell+biology"))

	def test_published_and_publisher(self):
		row = {"biorxiv_doi": "10.1101/1", "published_doi": "10.5555/j",
			"published_journal": "Toy", "preprint_title": "T"}
		web = Web(("/pubs/biorxiv/", page(row)), ("/publisher/10.5555/", page(row)))
		for text in ("published:", "published: publisher=10.5555"):
			record = run(web, text)["records"][0]
			self.assertEqual((record["preprint_doi"], record["journal_doi"]),
				("10.1101/1", "10.5555/j"))
		self.assertTrue(web.urls[1].endswith("/2024-06-30/0"))

	def test_funder(self):
		web = Web(("/funder/", page(posting("Toy"))))
		self.assertEqual(run(web, "funder: https://ror.org/012abcd34")["returned"], 1)
		self.assertIn("/2024-05-01/2024-06-30/012abcd34/0/json", web.urls[0])

	def test_refusals(self):
		for text, source, why in (
				("stats:", "medrxiv", "usage"), ("published: publisher=10.5555", "medrxiv", "Only"),
				("published: publisher=toy", "biorxiv", "DOI prefix"),
				("funder: toyfund", "biorxiv", "toyfund"),
				("moth date_from=2024-02-31", "biorxiv", "real date")):
			web = Web()
			with self.assertRaisesRegex(lit.InputError, why):
				run(web, text, source=source)
			self.assertEqual(web.urls, [])

	def test_categories_need_no_request(self):
		web = Web()
		result = run(web, "categories", source="medrxiv")
		self.assertEqual((result["returned"], result["list_of"], web.urls), (27, "biorxiv", []))

if __name__ == "__main__":
	unittest.main()
```
