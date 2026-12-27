import json
import unittest

from skill_scripts import lit_common as lit
from skill_scripts import lit_pubmed as pubmed
from test_lit_common import Web, sent
from test_lit_europepmc import article, entry, found

def run(web, text, limit=None, sort=None, **env):
    client = web.client(**env)
    return client.scrub(pubmed.run(lit.Call(client, "pubmed", text), text, limit, sort))

def matches(count, *ids):
    return {"esearchresult": {"count": str(count), "idlist": list(ids),
        "querytranslation": "toy"}}

def summary(*ids, **changes):
    return {"result": {"uids": list(ids), **{
        i: {"uid": i, "title": "T" + i, "fulljournalname": "Toy Journal", "source": "TJ",
            "pubdate": "2020", "authors": [{"name": f"N{n}"} for n in range(9)],
            "articleids": changes.get("ids" + i, [])} for i in ids}}}

def record(pmid="1", title="T", authors="", dates="<PubDate><Year>2020</Year></PubDate>",
        abstract="", extra="", ids=""):
    return (f"<PubmedArticle><MedlineCitation Owner='T'><PMID>{pmid}</PMID><Article><Journal>"
        f"<JournalIssue>{dates}</JournalIssue><Title>Toy Journal</Title></Journal>"
        f"<ArticleTitle>{title}</ArticleTitle><Abstract>{abstract}</Abstract>"
        f"<AuthorList>{authors}</AuthorList>{extra}</Article></MedlineCitation><PubmedData>"
        f"<ArticleIdList>{ids}</ArticleIdList></PubmedData></PubmedArticle>")

def feed(*records):
    return "<PubmedArticleSet>" + "".join(records) + "</PubmedArticleSet>"

class Search(unittest.TestCase):
    def test_accept_t1_two_steps(self):
        web = Web(("esearch", matches(2, "900001", "900002")), ("esummary", summary(
            "900002", "900001", ids900001=[{"idtype": "doi", "value": "10.5555/fin.1"}])))
        result = run(web, "zebrafish fin regrowth", 2, "pub_date", NCBI_EMAIL="lab@sample.test")
        self.assertEqual([r["pmid"] for r in result["records"]], ["900001", "900002"])
        self.assertEqual([r["doi"] for r in result["records"]], ["10.5555/fin.1", None])
        self.assertEqual(result["records"][0]["journal"], "Toy Journal")
        self.assertEqual(len(result["records"][0]["authors"]), 8)
        first, second = map(sent, web.urls)
        self.assertEqual((first["sort"], first["email"]), ("pub_date", "lab@sample.test"))
        self.assertEqual((first["tool"], second["id"]), ("scholarly-search", "900001,900002"))
        self.assertNotIn("sample.test", json.dumps(result))

    def test_accept_t2_no_match(self):
        web = Web(("esearch", matches(0)))
        result = run(web, "qqzzxx")
        self.assertEqual((len(web.urls), result["returned"], result["total"]), (1, 0, 0))

    def test_index_t4_settings(self):
        web = Web(("esearch", matches(13, "1", "2")), ("esummary", summary("1", "2")))
        text = 'search: lake sediment offset=10 limit=9 date_from="2020-01" date_type=entry'
        result = run(web, text, 2)
        first = sent(web.urls[0])
        self.assertEqual((first["term"], first["retmax"]), ("lake sediment", "2"))
        self.assertEqual((first["datetype"], first["mindate"]), ("edat", "2020/01"))
        self.assertEqual((result["offset"], result["total"], result["returned"]), (10, 13, 2))
        self.assertTrue(result["has_more"])

class Records(unittest.TestCase):
    def one(self, **parts):
        return run(Web(("efetch", feed(record(**parts)))), "1")["records"][0]

    def test_index_t5_inline_marks(self):
        title = ("Effect of <u>TOY<sup>47</sup> salt</u> &#38;\n light on "
            "<i>Examplea lacus</i>")
        self.assertEqual(self.one(title=title)["title"],
            "Effect of TOY47 salt & light on Examplea lacus")

    def test_index_t6_affiliations(self):
        def place(name):
            code = "<Identifier Source='ROR'>x</Identifier>"
            return f"<AffiliationInfo><Affiliation>{name}</Affiliation>{code}</AffiliationInfo>"

        authors = ("<Author><LastName>Rivera</LastName>" + place("North Lab") + place("South Lab")
            + "</Author><Author><CollectiveName>Toy Trial Team</CollectiveName>"
            + place("East Clinic") + "</Author><Author><LastName>Okafor</LastName></Author>")
        self.assertEqual(self.one(authors=authors)["authors"], [
            {"family": "Rivera", "affiliations": ["North Lab", "South Lab"]},
            {"group": "Toy Trial Team", "affiliations": ["East Clinic"]},
            {"family": "Okafor", "affiliations": []},
        ])

    def test_dates_and_abstract(self):
        dates = "<PubDate><Year>2020</Year><Month>Mar</Month><Day>4</Day></PubDate>"
        self.assertEqual(self.one(dates=dates)["publication_date"],
            {"year": "2020", "month": "03", "day": "04"})
        online = "<ArticleDate DateType='Electronic'><Year>2019</Year><Month>1</Month></ArticleDate>"
        self.assertEqual(self.one(dates="<PubDate/>", extra=online)["publication_date"],
            {"year": "2019", "month": "01", "day": None})
        abstract = ("<AbstractText Label='AIM'>One.</AbstractText><AbstractText Label='END'>Two."
            "</AbstractText><CopyrightInformation>(c) 2020</CopyrightInformation>")
        self.assertEqual(self.one(abstract=abstract)["abstract"], "AIM: One.\nEND: Two.")

    def test_ceiling_and_unknown(self):
        web = Web(("efetch", feed(record("1"))))
        result = run(web, "metadata: " + ",".join(str(n) for n in range(1, 23)))
        self.assertEqual(result["not_processed"], ["21", "22"])
        self.assertEqual((result["returned"], len(result["not_found"])), (1, 19))

class Lookups(unittest.TestCase):
    def test_convert(self):
        web = Web(("idconv", {"records": [
            {"requested-id": "PMC1", "pmid": 5, "pmcid": "PMC1", "doi": "10.5555/a"},
            {"requested-id": "PMC2", "status": "error", "errmsg": "unknown"}]}))
        rows = run(web, "convert: idtype=pmcid PMC1,PMC2")["records"]
        self.assertEqual((rows[0]["pmid"], rows[1]["error"]), ("5", "unknown"))
        self.assertEqual(sent(web.urls[0])["idtype"], "pmcid")
        self.assertIn("/tools/idconv/api/v1/articles/?", web.urls[0])

    def test_related(self):
        web = Web(("elink", {"linksets": [{"linksetdbs": [
            {"linkname": "pubmed_pubmed", "dbto": "pubmed", "links": ["1", "2", "3"]},
            {"linkname": "toy_link", "dbto": "pubmed", "links": ["4"]}]}]}))
        result = run(web, "related: 9 limit=2", 5)
        self.assertEqual([r["id"] for r in result["records"]], ["1", "2", "4"])
        self.assertEqual(result["total"], 4)
        self.assertEqual(sent(web.urls[0])["linkname"], "pubmed_pubmed")

    def test_copyright(self):
        rights = ("<permissions><copyright-statement>(c) 2021 Toy</copyright-statement>"
            "<license license-type='open-access' href='https://example.org/by'/>"
            "</permissions>")
        note = "<CopyrightInformation>(c) 2019 Index</CopyrightInformation>"
        web = Web(
            ("idconv", {"records": [{"pmid": 1, "pmcid": "PMC7000001"}, {"pmid": 2}]}),
            ("efetch", feed(record("1", abstract=note), record("2", abstract=note), record("3"))),
            ("/search", found(entry(pmid="1"))),
            ("fullTextXML", article("", rights)))
        result = run(web, "copyright: 1 2 3")
        first, second, third = result["records"]
        self.assertEqual((first["copyright_statement"], first["copyright_year"]),
            ("(c) 2021 Toy", "2021"))
        self.assertEqual((first["license_link"], first["open_access"]),
            ("https://example.org/by", True))
        self.assertEqual((second["answered_by"], second["copyright_year"]), ("pubmed", "2019"))
        self.assertIsNone(third["answered_by"])
        self.assertEqual(result["summary"], {
            "checked": 3, "answered_by_pubmed": 1, "answered_by_pmc": 1, "no_answer": 1,
            "open_access": 1})

    def test_index_t9_unclear_citation(self):
        web = Web(("ecitmatch", "J|2020||||b|31000001\nK|2021||||a|AMBIGUOUS 1,2\n"))
        rows = run(web, "cite: journal=K year=2021 label=a; journal=J year=2020 label=b")["records"]
        self.assertEqual([r["status"] for r in rows], ["not-found", "found"])
        self.assertNotIn("link", rows[0])
        self.assertEqual(rows[1]["pmid"], "31000001")

    def test_citation_fields(self):
        parsed = pubmed.read_citations(
            'journal="Toy; Journal" page=3; author=O\'Neil A, year=2020')
        self.assertEqual(parsed[0], {"journal": "Toy; Journal", "page": "3", "label": "citation-1"})
        self.assertEqual((parsed[1]["author"], parsed[1]["label"]), ("O'Neil A", "citation-2"))
        with self.assertRaisesRegex(lit.InputError, "journal"):
            pubmed.read_citations("volume=3")

    def test_missing_identifier(self):
        for text in ("metadata:", "related: lake", "copyright:", "fulltext:", "convert:"):
            with self.assertRaisesRegex(lit.InputError, "Example"):
                run(Web(), text)

class FullText(unittest.TestCase):
    def test_index_t7_contact_stays_with_ncbi(self):
        web = Web(("esearch", matches(1, "1")), ("esummary", summary("1")),
            ("/search", found(entry())), ("fullTextXML", article("<sec><p>x</p></sec>")))
        mail = "reader@example.org"
        both = [run(web, text, NCBI_EMAIL=mail) for text in ("lake", "fulltext: 7000001")]
        for url in web.urls:
            self.assertEqual("reader" in url, "ncbi" in url, url)
        self.assertEqual(len(web.urls), 4)
        self.assertNotIn(mail, json.dumps(both))

    def test_sections_leave_out_subsections(self):
        body = ("<sec><p>Own</p><sec><p>Nested</p></sec></sec><sec><title>Empty</title></sec>")
        web = Web(("/search", found(entry(license="cc by"))), ("fullTextXML", article(body)))
        result = run(web, "fulltext: 7000001")
        row = result["records"][0]
        self.assertEqual([(s["title"], s["text"]) for s in row["sections"]], [("Section 1", "Own")])
        self.assertEqual((row["title"], row["license"]), ("Toy", "cc by"))
        self.assertGreater(row["file_bytes"], 50)
        self.assertIn("Europe PMC", result["notes"][0])

if __name__ == "__main__":
    unittest.main()
