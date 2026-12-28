# lit_pubmed.py

The script is the code block of this page.

```python
"""PubMed through the NCBI E-utilities and the PMC ID converter."""
import re

import lit_common as lit
import lit_europepmc as epmc

EUTILS = "/entrez/eutils/"
IDCONV = "/tools/idconv/api/v1/articles/"
NCBI = "ncbi.nlm.nih.gov"
MANY = 20

COMMANDS = {
	"search": "search",
	"metadata": "metadata",
	"convert": "convert",
	"related": "related",
	"copyright": "copyright",
	"license": "copyright",
	"licence": "copyright",
	"cite": "cite",
	"fulltext": "fulltext",
}
MONTHS = "jan feb mar apr may jun jul aug sep oct nov dec".split()
DATE_TYPES = {"publication": "pdat", "entry": "edat", "modified": "mdat"}

def private(call):
	return [("email", call.client.ncbi_email)]

def eutil(call, program, params, reader="get_json"):
	params = [("db", "pubmed"), *params, ("tool", lit.TOOL)]
	return getattr(call, reader)("eutils", EUTILS + program, params, private(call))

def pubmed_link(pmid):
	return f"https://pubmed.{NCBI}/{lit.segment(pmid)}/" if pmid else None

def pmc_link(pmcid):
	return f"https://pmc.{NCBI}/articles/{lit.segment(pmcid)}/" if pmcid else None

def links(pmid=None, pmcid=None, doi=None):
	found = {"pubmed": pubmed_link(pmid), "pmc": pmc_link(pmcid), "doi": lit.doi_link(doi)}
	return {name: link for name, link in found.items() if link}

def read_pmids(text, example):
	"""Return (PMIDs to use, words that are no PMID, PMIDs over the ceiling)."""
	good, bad = [], []
	for spelling, kind, value in epmc.read_ids(text):
		if kind == "pmid":
			good.append(value)
		else:
			bad.append(spelling)
	if not good:
		raise lit.InputError(f"A PMID is needed. Example: {example}")
	return good[:MANY], bad, good[MANY:]

def query_date(value, name):
	if not re.fullmatch(r"\d{4}([-/]\d\d?([-/]\d\d?)?)?", value):
		raise lit.InputError(f"{name} must look like 2021, 2021-05 or 2021-05-31.")
	return value.replace("-", "/")

def search(call, text, limit, sort):
	names = ("offset", "limit", "sort", "date_from", "date_to", "date_type")
	settings, words = lit.take_settings(text, names)
	if not words:
		raise lit.InputError("The PubMed search has no words. Example: search: lake sediment")
	size = lit.bounded(lit.clean_limit(settings.get("limit")) if limit is None else limit)
	order = sort or lit.clean_sort(settings.get("sort")) or "relevance"
	offset = lit.whole(settings.get("offset", "0"), "offset", 0, 10**9)
	params = [("term", words), ("retmode", "json"), ("retmax", size), ("retstart", offset),
		("sort", order)]
	first, last = settings.get("date_from"), settings.get("date_to")
	kind = DATE_TYPES.get(settings.get("date_type", "publication").lower())
	if kind is None:
		raise lit.InputError("date_type must be publication, entry or modified.")
	if first or last:
		params += [("datetype", kind),
			("mindate", query_date(first or "1000", "date_from")),
			("maxdate", query_date(last or "3000", "date_to"))]
	data = lit.dig(eutil(call, "esearch.fcgi", params), "esearchresult")
	if not isinstance(data, dict) or data.get("ERROR"):
		raise call.unreadable("eutils", "the service reports a problem with the query")
	if lit.number(data.get("count")) is None or not isinstance(data.get("idlist"), list):
		raise call.unreadable("eutils", "it has no list of PMIDs")
	pmids = [str(p) for p in data["idlist"] if str(p).isdigit()][:size]
	total = lit.number(data["count"])
	records = summaries(call, pmids) if pmids else []
	return call.result(
		"pubmed", "search", records, total=total, sort=order, offset=offset,
		has_more=offset + len(pmids) < total, remote=["query_translation"],
		not_loaded=[p for p in pmids if p not in {r["pmid"] for r in records}],
		query_translation=lit.cut(data.get("querytranslation"), 1000),
	)

def summaries(call, pmids):
	data = eutil(call, "esummary.fcgi", [("id", ",".join(pmids)), ("retmode", "json")])
	if not isinstance(lit.dig(data, "result"), dict):
		raise call.unreadable("eutils", "it holds no summaries")
	records = []
	for pmid in pmids:
		entry = lit.dig(data, "result", pmid)
		if not isinstance(entry, dict) or entry.get("error"):
			continue
		ids = lit.rows(entry, "articleids")
		doi = next((i.get("value") for i in ids if i.get("idtype") == "doi"), None) or None
		names = [a.get("name") for a in lit.rows(entry, "authors") if a.get("name")]
		records.append({
			"pmid": pmid,
			"title": lit.clean_title(entry.get("title")),
			"journal": entry.get("fulljournalname") or entry.get("source"),
			"date": entry.get("pubdate") or entry.get("epubdate"),
			"authors": names[:8],
			"publication_types": entry.get("pubtype") or [],
			"doi": doi,
			"link": pubmed_link(pmid),
			"doi_link": lit.doi_link(doi),
		})
	return records

def two_digits(value):
	value = (value or "").strip().lower()
	if value[:3] in MONTHS:
		return f"{MONTHS.index(value[:3]) + 1:02d}"
	return value.zfill(2) if re.fullmatch(r"\d{1,2}", value) else None

def read_date(node):
	year = lit.inner(node.find("Year")) if node is not None else ""
	if not re.fullmatch(r"\d{4}", year):
		return None
	month = two_digits(lit.inner(node.find("Month")))
	day = two_digits(lit.inner(node.find("Day"))) if month else None
	return {"year": year, "month": month, "day": day}

def publication_date(article):
	issue = article.find("Journal/JournalIssue/PubDate")
	dates = [issue, article.find("ArticleDate[@DateType='Electronic']"),
		article.find("ArticleDate")]
	for node in dates:
		found = read_date(node)
		if found:
			return found
	loose = re.search(r"\b\d{4}\b", lit.inner(issue))
	return {"year": loose[0] if loose else None, "month": None, "day": None}

def read_author(node):
	places = [lit.inner(n) for n in node.findall("AffiliationInfo/Affiliation")]
	group = lit.inner(node.find("CollectiveName"))
	if group:
		author = {"group": group}
	else:
		named = {"family": "LastName", "given": "ForeName", "initials": "Initials"}
		author = {key: lit.inner(node.find(tag)) for key, tag in named.items()}
		author = {key: value for key, value in author.items() if value}
	return {**author, "affiliations": [place for place in places if place]}

def read_abstract(article):
	parts = []
	for node in article.findall("Abstract/AbstractText"):
		text, label = lit.inner(node), node.get("Label")
		if text:
			parts.append(f"{label}: {text}" if label else text)
	return lit.cut("\n".join(parts))

def read_record(node):
	citation = node.find("MedlineCitation")
	article = citation.find("Article")
	ids = {n.get("IdType"): lit.inner(n) for n in node.findall("PubmedData/ArticleIdList/ArticleId")}
	pmid = lit.inner(citation.find("PMID"))
	doi = ids.get("doi") or lit.inner(article.find("ELocationID[@EIdType='doi']")) or None
	pmcid = ids.get("pmc") or None

	def text(path):
		return lit.inner(article.find(path)) or None

	subjects = []
	for heading in citation.findall("MeshHeadingList/MeshHeading"):
		descriptor = heading.find("DescriptorName")
		if descriptor is None:
			continue
		subjects.append({
			"heading": lit.inner(descriptor),
			"major": any(n.get("MajorTopicYN") == "Y" for n in heading),
			"qualifiers": [lit.inner(n) for n in heading.findall("QualifierName")],
		})
	return {
		"pmid": pmid,
		"pmcid": pmcid,
		"doi": doi,
		"publisher_item": ids.get("pii") or None,
		"title": text("ArticleTitle") or text("VernacularTitle"),
		"abstract": read_abstract(article),
		"journal": text("Journal/Title"),
		"journal_abbreviation": text("Journal/ISOAbbreviation"),
		"volume": text("Journal/JournalIssue/Volume"),
		"issue": text("Journal/JournalIssue/Issue"),
		"pages": text("Pagination/MedlinePgn"),
		"publication_date": publication_date(article),
		"language": [lit.inner(n) for n in article.findall("Language")],
		"publication_types": [
			lit.inner(n) for n in article.findall("PublicationTypeList/PublicationType")
		],
		"mesh_headings": subjects,
		"authors": [read_author(n) for n in article.findall("AuthorList/Author")],
		"links": links(pmid, pmcid, doi),
	}

def fetch_nodes(call, pmids):
	"""Load complete records. Return {PMID: XML node}."""
	root, _ = eutil(call, "efetch.fcgi", [("id", ",".join(pmids)), ("retmode", "xml")], "get_xml")
	if root.tag != "PubmedArticleSet":
		raise call.unreadable("eutils", "it is not a set of PubMed records")
	return {
		lit.inner(node.find("MedlineCitation/PMID")): node
		for node in root.iter("PubmedArticle")
		if node.find("MedlineCitation/Article") is not None
	}

def metadata(call, text):
	pmids, bad, over = read_pmids(text, "metadata: 31000001")
	nodes = fetch_nodes(call, pmids)
	records = [read_record(nodes[p]) for p in pmids if p in nodes]
	return call.result("pubmed", "metadata", records, not_processed=over,
		not_found=bad + [p for p in pmids if p not in nodes])

def convert_ids(call, ids, kind):
	data = call.get_json(
		"idconv", IDCONV,
		[("tool", lit.TOOL), ("format", "json"), ("idtype", kind), ("ids", ",".join(ids))],
		private(call),
	)
	return call.records_in("idconv", data, "records")

def convert(call, text):
	settings, rest = lit.take_settings(text, ("idtype",))
	kind = settings.get("idtype", "pmid").lower()
	shapes = {"pmid": r"\d{1,9}", "pmcid": r"PMC\d+(\.\d+)?", "doi": r"10\.\d{4,9}/[^\s,]+"}
	if kind not in shapes:
		raise lit.InputError("idtype must be pmid, pmcid or doi.")
	asked = list(dict.fromkeys(filter(None, re.split(r"[\s,]+", rest))))
	good = [i for i in asked if re.fullmatch(shapes[kind], i, re.I)]
	if not good:
		raise lit.InputError(
			f"No identifier of the type {kind} was given. Examples: convert: 31000001, "
			"or convert: idtype=pmcid PMC7000001"
		)
	use, records = good[:MANY], []
	for row in convert_ids(call, use, kind):
		pmid = str(row.get("pmid") or "") or None
		pmcid, doi = row.get("pmcid") or None, row.get("doi") or None
		records.append({
			"requested": row.get("requested-id"),
			"pmid": pmid,
			"pmcid": pmcid,
			"doi": doi,
			"links": links(pmid, pmcid, doi),
			"status": row.get("status") or "ok",
			"error": row.get("errmsg"),
		})
	return call.result("pubmed", "convert", records, idtype=kind, not_processed=good[MANY:],
		not_valid=[i for i in asked if i not in good])

def related(call, text, limit):
	settings, rest = lit.take_settings(text, ("limit", "link"))
	pmids, bad, over = read_pmids(rest, "related: 31000001")
	link = settings.get("link", "pubmed_pubmed").lower()
	shape = re.fullmatch(r"pubmed_([a-z]+)(?:_[a-z0-9_]+)?", link)
	if not shape:
		raise lit.InputError("link must be an NCBI link name such as pubmed_pubmed_citedin.")
	inside = lit.clean_limit(settings.get("limit"))
	size = lit.bounded(limit if inside is None else inside)
	data = call.get_json("eutils", EUTILS + "elink.fcgi", [
		("dbfrom", "pubmed"), ("db", shape[1]), ("id", ",".join(pmids)), ("linkname", link),
		("cmd", "neighbor"), ("retmode", "json"), ("tool", lit.TOOL),
	], private(call))
	groups = {}
	for linkset in call.records_in("eutils", data, "linksets"):
		for found in lit.rows(linkset, "linksetdbs"):
			ids = groups.setdefault((found.get("linkname") or link, found.get("dbto")), [])
			ids += [str(i) for i in found.get("links") or [] if str(i) not in ids]
	records, overview = [], []
	for (name, target), ids in groups.items():
		overview.append({"link_type": name, "available": len(ids), "returned": len(ids[:size])})
		for value in ids[:size]:
			record = {"link_type": name, "id": value}
			if target == "pubmed":
				record.update(pmid=value, link=pubmed_link(value))
			elif target == "pmc":
				record.update(pmcid="PMC" + value, link=pmc_link("PMC" + value))
			records.append(record)
	return call.result("pubmed", "related", records, remote=["groups"], groups=overview,
		total=sum(len(ids) for ids in groups.values()),
		not_found=bad, not_processed=over)

def rights_from_text(call, pmcid, in_time):
	"""Return (open access or None, facts of the article file or {}, file was read)."""
	hit = epmc.find_article(call, "pmcid", pmcid)
	if hit is None:
		return None, {}, False
	status, _, article, _ = epmc.open_article(call, hit, in_time)
	facts = epmc.article_facts(article) if status == "ok" else {}
	if not facts.get("license_type"):
		facts["license_type"] = hit.get("license")
	return epmc.flag(hit.get("isOpenAccess")), facts, status == "ok"

def rights(call, text):
	pmids, bad, over = read_pmids(text, "copyright: 31000001")
	converted = {str(r.get("pmid")): r for r in convert_ids(call, pmids, "pmid")}
	nodes = fetch_nodes(call, pmids)
	in_time, records = epmc.timer(call), []
	for pmid in pmids:
		node = nodes.get(pmid)
		known = read_record(node) if node is not None else {}
		row = converted.get(pmid, {})
		pmcid = str(row.get("pmcid") or known.get("pmcid") or "").split(".")[0].upper() or None
		doi = row.get("doi") or known.get("doi")
		path = "MedlineCitation/Article/Abstract/CopyrightInformation"
		from_index = lit.inner(node.find(path)) if node is not None else ""
		checked, is_open, facts = ["pmc-id-converter", "pubmed"], None, {}
		if pmcid and re.fullmatch(r"PMC\d+", pmcid) and in_time():
			is_open, facts, read = rights_from_text(call, pmcid, in_time)
			checked += ["europe-pmc"] + ["pmc-full-text"] * read
		from_text = facts.get("copyright_statement")
		answer = any(facts.get(k) for k in ("copyright_statement", "license_type", "license_link"))
		year = re.search(r"\b(?:19|20)\d\d\b", from_text or from_index)
		records.append({
			"pmid": pmid,
			"pmcid": pmcid,
			"doi": doi,
			"copyright_statement": from_text or lit.cut(from_index, 600),
			"copyright_year": facts.get("copyright_year") or (year[0] if year else None),
			"license_type": facts.get("license_type"),
			"license_link": facts.get("license_link"),
			"open_access": is_open,
			"checked": checked,
			"answered_by": "pmc" if answer else "pubmed" if from_index else None,
			"links": links(pmid, pmcid, doi),
		})
	answers = [r["answered_by"] for r in records]
	summary = {
		"checked": len(records),
		"answered_by_pubmed": answers.count("pubmed"),
		"answered_by_pmc": answers.count("pmc"),
		"no_answer": answers.count(None),
		"open_access": sum(r["open_access"] is True for r in records),
	}
	notes = ["Europe PMC supplied the licence data of articles that have a PMCID."]
	if not in_time():
		notes.append("Time ran out, so some article files were not opened. See `checked`.")
	return call.result("pubmed", "copyright", records, notes=notes, summary=summary,
		not_found=bad, not_processed=over)

CITATION_FIELDS = ("journal", "year", "volume", "page", "author", "label")

def read_citations(text):
	"""Read `journal="..." year=...; ...` into a list of field dictionaries."""
	found = []
	for part in re.findall(r'(?:"[^"]*"|[^;"])+', text):
		names = "|".join(CITATION_FIELDS)
		pattern = rf"\b({names})\s*=\s*(\"[^\"]*\"|.*?)(?=[,\s]+(?:{names})\s*=|[,\s]*\Z)"
		fields = {}
		for name, value in re.findall(pattern, part.strip(), re.I | re.S):
			fields[name.lower()] = lit.squeeze(value.strip('"').replace("|", " "))
		if part.strip():
			found.append(fields)
	usable = [f for f in found if any(f.get(k) for k in ("journal", "year", "page", "author"))]
	if not usable or len(usable) < len(found):
		raise lit.InputError(
			"Each citation needs a journal, year, page or author. All fields: "
			+ ", ".join(CITATION_FIELDS)
			+ '. Example: cite: journal="Toy Journal" year=2020 page=12 author="Rivera A"'
		)
	if len(found) > MANY:
		raise lit.InputError(f"Match at most {MANY} citations in 1 call.")
	taken = [f["label"] for f in found if f.get("label")]
	if len(set(taken)) < len(taken):
		raise lit.InputError("Every label must be different.")
	for position, fields in enumerate(found, 1):
		label = fields.get("label") or f"citation-{position}"
		while not fields.get("label") and label in taken:
			label += "x"
		if not re.fullmatch(r"[\w.-]{1,40}", label):
			raise lit.InputError("A label may hold letters, digits, dots and hyphens.")
		fields["label"] = label
	return found

def cite(call, text):
	citations = read_citations(text)
	lines = ["|".join(c.get(k, "") for k in CITATION_FIELDS) + "|" for c in citations]
	answer = call.get("eutils", EUTILS + "ecitmatch.cgi", [
		("db", "pubmed"), ("retmode", "xml"), ("bdata", "\r".join(lines)), ("tool", lit.TOOL),
	], private(call))
	answers = {}
	for line in answer.body.decode("utf-8", "replace").splitlines():
		parts = [part.strip() for part in line.split("|")]
		if len(parts) > 6:
			answers[parts[5]] = parts[6]
	if any(citation["label"] not in answers for citation in citations):
		raise call.unreadable("eutils", "it does not answer each citation")
	records = []
	for citation in citations:
		value = answers[citation["label"]]
		good = re.fullmatch(r"[0-9]{1,9}", value) is not None
		record = {"label": citation["label"], "status": "found" if good else "not-found"}
		if good:
			record.update(pmid=value, link=pubmed_link(value))
		elif value.upper().startswith("AMBIGUOUS"):
			record["reason"] = "More than 1 article fits. Add fields."
		records.append(record)
	return call.result("pubmed", "cite", records,
		found=sum(r["status"] == "found" for r in records))

def own_sections(article, facts):
	"""Licence facts, and the top sections without their subsections."""
	sections = []
	for position, title, _, node in epmc.top_sections(article):
		body = epmc.section_text(node, nested=False)
		if body:
			sections.append({"position": position, "title": title, "text": lit.cut(body, 1200)})
	extra = {"sections": sections[:epmc.SECTIONS_SHOWN], "license_link": facts["license_link"],
		"copyright": facts["copyright_statement"]}
	if facts["license_type"]:
		extra["license"] = facts["license_type"]
	return extra

def full_text(call, text, limit):
	ids = epmc.read_ids(text, bare="pmcid")
	good = [entry for entry in ids if entry[1] == "pmcid"]
	if not good:
		raise lit.InputError("A PMCID is needed. Example: fulltext: PMC7000001")
	late = [entry[0] for entry in good][lit.bounded(limit, 5, 5):]
	records = epmc.read_articles(call, good, late, own_sections)
	for record in records:
		record["link"] = pmc_link(record.get("pmcid"))
	notes = ["Europe PMC, not NCBI, supplied this text.", epmc.EXTRACT_NOTE]
	return call.result("pubmed", "full-text", records, notes=notes, not_processed=late,
		not_valid=[entry[0] for entry in ids if entry[1] != "pmcid"])

BARE_PMIDS = re.compile(r"(?:pmid\W*)?\d{1,9}(?:[\s,;]+(?:pmid\W*)?\d{1,9})*", re.I)

def run(call, text, limit, sort):
	command, rest = lit.split_command(text, COMMANDS)
	if command is None and BARE_PMIDS.fullmatch(text.strip()):
		command = "metadata"
	if command in (None, "search"):
		return search(call, rest, limit, sort)
	if command in ("related", "fulltext"):
		return {"related": related, "fulltext": full_text}[command](call, rest, limit)
	simple = {"metadata": metadata, "convert": convert, "copyright": rights, "cite": cite}
	return simple[command](call, rest)
```
