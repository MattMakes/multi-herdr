import json
import unittest

from skill_scripts import lit_catalogs as catalogs
from skill_scripts import lit_common as lit
from test_lit_common import Web, sent

def crossref(web, text, limit=None, **env):
    client = web.client(**env)
    return client.scrub(catalogs.crossref(lit.Call(client, "crossref", text), text, limit))

def scholar(web, text, limit=None, sort=None):
    call = lit.Call(web.client(), "semanticscholar", text)
    return catalogs.semantic_scholar(call, text, limit, sort)

def work(**more):
    return {"message": {"DOI": "10.5555/toy", "title": ["", "Toy"], **more}}

class Crossref(unittest.TestCase):
    def test_accept_t3_word_search(self):
        web = Web(("/works?", {"message": {"total-results": 9, "items": [
            {"DOI": "10.5555/soil.7", "title": ["Soil carbon survey"],
            "issued": {"date-parts": [[2020, 3]]}, "published-print": {"date-parts": [[None]]},
            "author": [{"given": "Mira", "family": "Solberg"}, {"name": "Toy Team"}]}]}}))
        result = crossref(web, "soil carbon survey", 1)
        record = result["records"][0]
        self.assertEqual(sent(web.urls[0])["rows"], "1")
        self.assertEqual((record["doi"], record["title"], record["date"]),
            ("10.5555/soil.7", "Soil carbon survey", "2020-03"))
        self.assertEqual(record["authors"], ["Mira Solberg", "Toy Team"])
        self.assertEqual(result["total"], 9)

    def test_dispatch_t1_doi_link(self):
        web = Web(("/works/10.5555%2Fdemo.77", work()))
        result = crossref(web, "https://doi.org/10.5555%2Fdemo.77.")
        self.assertEqual((len(web.urls), result["total"], result["returned"]), (1, 1, 1))

    def test_dispatch_t2_index_t17_notices_merge(self):
        notices = [{"type": "retraction", "DOI": "10.5555/N1", "source": "Demo Press",
            "updated": {"date-parts": [[2021, 2, 3]]}},
            {"type": "Retraction", "DOI": "10.5555/n1", "source": "Demo Watch"}]
        record = crossref(Web(("/works/", work(**{"updated-by": notices}))),
            "10.5555/toy")["records"][0]
        self.assertTrue(record["retracted"])
        self.assertEqual(record["notices_about_this_work"], [{
            "type": "retraction", "doi": "10.5555/N1", "link": "https://doi.org/10.5555/N1",
            "date": "2021-02-03", "reported_by": ["Demo Press", "Demo Watch"]}])

    def test_dispatch_t3_other_notices_do_not_flag(self):
        for field, kind in (("updated-by", "correction"), ("update-to", "retraction")):
            web = Web(("/works/", work(**{field: [{"type": kind, "DOI": "10.5555/x"}]})))
            record = crossref(web, "10.5555/toy")["records"][0]
            self.assertNotIn("retracted", record)
            self.assertEqual(sum(key.startswith("notices") for key in record), 1)
        plain = crossref(Web(("/works/", work())), "10.5555/toy")["records"][0]
        self.assertFalse([key for key in plain if key.startswith("notices")])

    def test_dispatch_t4_index_t18_unknown_doi(self):
        result = crossref(Web(("/works/", 404)), "10.5555/none")
        self.assertEqual((result["total"], result["records"]), (0, []))
        self.assertIn("openalex", result["notes"][0])

    def test_dispatch_t5_t6_contact(self):
        web = Web(("/works", {"message": {"items": []}}))
        result = crossref(web, "soil moisture sensors", CROSSREF_MAILTO="reader@example.org")
        self.assertEqual(sent(web.urls[0])["mailto"], "reader@example.org")
        self.assertNotIn("example.org", json.dumps(result))
        crossref(web, "soil", NCBI_EMAIL="reader@example.org")
        self.assertNotIn("mailto", web.urls[1])

class SemanticScholar(unittest.TestCase):
    def test_dispatch_t7_years(self):
        web = Web(("search/bulk", {"total": 0, "data": []}))
        scholar(web, "semantic: year_from=2021 coral bleaching")
        first = sent(web.urls[0])
        self.assertEqual((first["query"], first["year"], first["sort"]),
            ("coral bleaching", "2021-", "citationCount:desc"))
        scholar(web, "coral year_to=2022", sort="pub_date")
        second = sent(web.urls[1])
        self.assertEqual((second["year"], second["sort"]), ("-2022", "publicationDate:desc"))
        with self.assertRaises(lit.InputError):
            scholar(web, "semantic: year_from=2021")

    def test_dispatch_t8_local_cut(self):
        papers = [{"paperId": str(n), "abstract": "y" * 601} for n in range(40)]
        result = scholar(Web(("bulk", {"total": 900, "data": [{}, *papers]})), "x", 3)
        self.assertEqual((result["returned"], result["total"]), (3, 900))
        self.assertEqual(result["records"][0]["abstract"], "y" * 600 + "\u2026")
        self.assertTrue(result["license_page"].endswith("/product/api/license"))

    def test_dispatch_t9_relevance_degrades(self):
        web = Web(("search/bulk", {"total": 1, "data": [{"paperId": "a"}]}), ("paper/search", 429))
        result = scholar(web, "tides", sort="relevance")
        self.assertEqual((len(web.urls), result["returned"]), (3, 1))
        self.assertIn("429", result["notes"][0])
        self.assertEqual(result["sort"], "citationCount:desc")
        self.assertEqual(len(result["provenance"]["requests"]), 2)
        self.assertTrue(all("api.semanticscholar.org" in url for url in web.urls))

    def test_identifiers(self):
        web = Web(("ARXIV:hep-th%2F9901001", {"paperId": "a", "externalIds": {
            "DOI": "10.5555/a", "PubMed": "5"}, "openAccessPdf": {"url": ""}}), ("ARXIV", 404))
        call = lit.Call(web.client(), "arxiv", "x")
        record = catalogs.paper_by_arxiv(call, "hep-th/9901001")
        self.assertEqual((record["doi"], record["pmid"], record["open_access_pdf"]),
            ("10.5555/a", "5", None))
        self.assertIsNone(catalogs.paper_by_arxiv(call, "2105.04321"))

    def test_hyphens_leave_only_the_ranked_search(self):
        web = Web(("paper/search", {"total": 0, "data": []}))
        scholar(web, "low-power radio -optical", sort="relevance")
        scholar(web, "low-power radio -optical")
        self.assertEqual([sent(url)["query"] for url in web.urls],
            ["low power radio -optical", "low-power radio -optical"])

if __name__ == "__main__":
    unittest.main()
