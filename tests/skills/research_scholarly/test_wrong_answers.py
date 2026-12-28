import contextlib
import io
import json
import unittest

from skill_scripts import lit_search
from test_lit_common import Web
from test_lit_europepmc import entry, found
from test_lit_openalex import listed, work
from test_lit_pubmed import feed, matches, record

WRONG_BODIES = ("<html>captive portal</html>", {})
QUERIES = {
    "arxiv": ("2504.04718",),
    "semanticscholar": ("lake",),
    "openalex": ("lake", "openalex_search_works: lake", "W1234567890", "10.5555/x", "A7000010",
        "S7000020", "openalex_search_authors: Mira", "openalex_venue_info: Toy",
        "openalex_citations: W1234567890", "openalex_references: W1234567890"),
    "crossref": ("lake", "10.7717/peerj.4375"),
    "pubmed": ("lake", "metadata: 1", "convert: 1", "related: 1", "copyright: 1",
        "cite: journal=J year=2020", "fulltext: PMC7000001"),
    "europepmc": ("lake", "fulltext: PMC7000001"),
    "biorxiv": ("lake", "10.1101/1", "latest: 4", "published:", "funder: 012abcd34", "stats:",
        "usage:"),
    "medrxiv": ("latest: 4", "usage:"),
}

class WrongAnswers(unittest.TestCase):
    def refused(self, web, source, query, *options):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = lit_search.main(["--source", source, "--query", query, *options], web.client())
        result = json.loads(out.getvalue())
        self.assertEqual((code, result.get("error", {}).get("kind")), (1, "answer"), result)
        self.assertIn("cannot be used", result["error"]["message"])
        return result["error"]["message"]

    def test_a_wrong_body_is_never_an_empty_result(self):
        for source, queries in QUERIES.items():
            for query in queries:
                for body in WRONG_BODIES:
                    with self.subTest(source=source, query=query, body=body):
                        self.refused(Web(("https://", body)), source, query)

    def test_a_wrong_second_answer_is_not_an_empty_result(self):
        cases = (
            ("pubmed", "lake", ("esearch", matches(1, "5")), "esummary"),
            ("pubmed", "copyright: 1", ("idconv", {"records": [{"pmid": 1}]}), "efetch"),
            ("biorxiv", "latest: 4",
                ("/0/json", {"messages": [{"total": "50"}], "collection": []}), "/46/json"),
            ("openalex", "A7000010", ("/authors/", {"id": "https://openalex.org/A7000010"}),
                "author.id"),
            ("openalex", "openalex_references: W7000001", ("/works/", work("W7000001",
                referenced_works=["https://openalex.org/W7000002"])), "ids.openalex"),
        )
        for source, query, good, second in cases:
            for body in WRONG_BODIES:
                with self.subTest(source=source, query=query, body=body):
                    self.refused(Web(good, (second, body)), source, query)

    def test_a_wrong_body_at_the_permitted_index_is_a_failure_too(self):
        web = Web(("export.arxiv.org", 503), ("api.semanticscholar.org", {}),
            ("api.openalex.org", listed(work("W11"))))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = lit_search.main(["--source", "arxiv", "--query", "2105.04321",
                "--fallback", "semanticscholar"], web.client())
        error = json.loads(out.getvalue())["error"]
        self.assertEqual((code, [e["source"] for e in error["fallback_failed"]]),
            (1, ["semanticscholar"]))

    def test_real_empty_answers_stay_empty_results(self):
        cases = (
            ("arxiv", "2504.04718", '<feed xmlns="http://www.w3.org/2005/Atom"/>'),
            ("semanticscholar", "lake", {"total": 0, "offset": 0}),
            ("openalex", "lake", listed()),
            ("crossref", "lake", {"message": {"total-results": 0, "items": []}}),
            ("crossref", "10.5555/none", 404),
            ("pubmed", "lake", matches(0)),
            ("pubmed", "metadata: 1", feed()),
            ("europepmc", "lake", {"hitCount": 0, "resultList": {"result": []}}),
            ("biorxiv", "10.1101/1", {"messages": [{"status": "no posts found"}],
                "collection": []}),
        )
        for source, query, body in cases:
            with self.subTest(source=source, query=query):
                result = lit_search.search(source, query, client=Web(("https://", body)).client())
                self.assertEqual(result["returned"], 0)

    def test_a_failure_of_europe_pmc_does_not_lead_back_to_europe_pmc(self):
        for reply in (503, 429, TimeoutError(), ConnectionError(), *WRONG_BODIES):
            for query in ("fulltext: PMC7000001", "copyright: 1"):
                web = Web(("idconv", {"records": [{"pmid": 1, "pmcid": "PMC7000001"}]}),
                    ("efetch", feed(record("1"))), ("www.ebi.ac.uk", reply))
                with self.assertRaises(lit_search.lit.ServiceError) as caught:
                    lit_search.search("pubmed", query, client=web.client())
                self.assertNotIn("choose europepmc", str(caught.exception))
                self.assertIn("article text", str(caught.exception))
            with self.assertRaises(lit_search.lit.ServiceError) as caught:
                lit_search.search("europepmc", "fulltext: PMC7000001",
                    client=Web(("www.ebi.ac.uk", reply)).client())
            self.assertNotIn("choose pubmed", str(caught.exception))
        with self.assertRaisesRegex(lit_search.lit.ServiceError, "choose europepmc"):
            lit_search.search("pubmed", "lake", client=Web(("eutils", 503)).client())
        with self.assertRaisesRegex(lit_search.lit.ServiceError, "choose pubmed"):
            lit_search.search("europepmc", "lake", client=Web(("www.ebi.ac.uk", 503)).client())

    def test_an_article_file_with_a_wrong_body_names_the_reason(self):
        web = Web(("/search", found(entry())), ("fullTextXML", "<html>captive portal</html>"))
        result = lit_search.search("europepmc", "fulltext: PMC7000001", client=web.client())
        article = result["records"][0]
        self.assertEqual(article["status"], "file-unavailable")
        self.assertIn("holds no article", article["reason"])

if __name__ == "__main__":
    unittest.main()
