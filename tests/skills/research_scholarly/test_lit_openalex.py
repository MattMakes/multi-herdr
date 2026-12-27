import unittest

from skill_scripts import lit_common as lit
from skill_scripts import lit_openalex as openalex
from test_lit_common import Web, sent

HOME = "https://openalex.org/"

def work(ident, **more):
    return {"id": HOME + ident, "display_name": "Toy " + ident, **more}

def listed(*items, count=None):
    return {"meta": {"count": len(items) if count is None else count}, "results": list(items)}

def run(web, text, limit=None):
    return openalex.run(lit.Call(web.client(), "openalex", text), text, limit)

class OpenAlex(unittest.TestCase):
    def test_id_t14_restricted_search(self):
        web = Web(("/works?", listed(*(work(f"W{n}") for n in range(10, 16)), count=80)))
        result = run(web, "openalex_search_works:open_access_only=true urban heat "
            "islands max_records=4 year_to=2021 year_from=2019")
        first = sent(web.urls[0])
        self.assertEqual((first["search"], first["filter"], first["per_page"]), (
            "urban heat islands", "publication_year:2019-2021,open_access.is_oa:true", "4"))
        self.assertEqual((result["returned"], result["total"], result["truncated"]), (4, 80, True))

    def test_id_t15_lookups_agree(self):
        base = work("W7000001", referenced_works=[HOME + "W7000002", HOME + "W7000009"],
            abstract_inverted_index={"study": [2], "City": [0], "heat": [1]})
        web = Web(("/works/", base), ("cites", listed(work("W7000003"))),
            ("ids.openalex", listed(work("W7000002"))))
        record = run(web, "openalex_get_work:W7000001")["records"][0]
        self.assertEqual(record["abstract"], "City heat study")
        self.assertEqual(record["referenced_works"], ["W7000002", "W7000009"])
        for argument in ("W7000001", "10.5555/toy"):
            cited = run(web, "openalex_citations:" + argument)
            self.assertEqual(cited["records"][0]["openalex_id"], "W7000003")
            self.assertEqual(sent(web.urls[-1])["filter"], "cites:W7000001")
        result = run(web, "openalex_references:W7000001")
        self.assertEqual(result["records"][0]["openalex_id"], "W7000002")
        self.assertEqual((result["referenced_ids"], result["no_record"]),
            (["W7000002", "W7000009"], ["W7000009"]))

    def test_id_t16_profiles(self):
        author = {"id": HOME + "A7000010", "display_name": "Mira Solberg",
            "summary_stats": {"h_index": 7}}
        venue = {"id": HOME + "S7000020", "display_name": "Journal of Invented Climates"}
        web = Web(("/authors?", listed(author)), ("/authors/A7000010", author),
            ("author.id", listed(work("W11"), work("W12"))), ("/sources", venue))
        found = run(web, "openalex_search_authors: Mira Solberg")["records"][0]
        self.assertEqual((found["author_id"], found["h_index"]), ("A7000010", 7))
        profile = run(web, "openalex_get_author: A7000010 works_sample=1")
        self.assertEqual(len(profile["top_works"]), 1)
        self.assertEqual(sent(web.urls[-1])["per_page"], "1")
        for argument, step in (("S7000020", "S7000020"), ("1234-567x", "issn:1234-567X")):
            result = run(web, "openalex_venue_info: " + argument)
            self.assertTrue(web.urls[-1].endswith("/sources/" + step))
            self.assertEqual((result["name"], result["returned"]),
                ("Journal of Invented Climates", 1))
            self.assertEqual(result["records"][0]["venue_id"], "S7000020")

    def test_venue_name_runs_a_search(self):
        web = Web(("/sources?search=", listed()))
        self.assertEqual(run(web, "openalex_venue_info: Toy")["mode"], "venue-search")

    def test_topic_is_a_search_by_meaning(self):
        web = Web(("/works?", listed(work("W11"))))
        run(web, "coral reef acoustics year_from=2020")
        first = sent(web.urls[0])
        self.assertEqual((first["search.semantic"], first["filter"]),
            ("coral reef acoustics", "publication_year:2020-"))

    def test_unknown_work(self):
        for reply in (404, listed()):
            result = run(Web(("/works/doi:10.5555%2Fx", reply)), "10.5555/x")
            self.assertEqual((result["returned"], len(result["notes"])), (0, 1))

    def test_refusals(self):
        for text, why in (("openalex_get_work:", "DOI"), ("openalex_venue_info", "ISSN"),
                ("openalex_get_author: Mira", "author identifier"),
                ("openalex_citations: A7000010", "work identifier"),
                ("openalex_get_topic: now", "Unknown"),
                ("openalex_usage: now", "nothing after"),
                ("x" * 1501, "1500 characters"),
                ("openalex_search_works: " + "x" * 1501, "1500 characters"),
                ("heat open_access_only=yes", "true or false"),
                ("heat year_from=2021,type:x", "4 digits")):
            web = Web()
            with self.assertRaisesRegex(lit.InputError, why):
                run(web, text)
            self.assertEqual(web.urls, [])

    def test_retraction_flag(self):
        for flag in (True, False, None):
            web = Web(("/works/W11", work("W11", is_retracted=flag)))
            self.assertIs(run(web, "W11")["records"][0]["retracted"], flag)
            self.assertIn("is_retracted", sent(web.urls[0])["select"])

    def usage(self, web, **env):
        text = "openalex_usage:"
        return openalex.run(lit.Call(web.client(**env), "openalex", text), text, None)

    def test_usage_without_a_key_sends_nothing(self):
        web = Web()
        result = self.usage(web)
        self.assertEqual((result["mode"], result["returned"], web.urls), ("usage", 0, []))
        self.assertIn("OPENALEX_API_KEY", result["notes"][0])

    def test_usage_shows_the_allowance_and_not_the_key(self):
        web = Web(("/rate-limit", {"api_key": "toy...lex", "rate_limit": {
            "daily_budget_usd": 1, "daily_used_usd": 0.25, "daily_remaining_usd": 0.75,
            "prepaid_balance_usd": 0, "resets_at": "2024-07-01T14:37:00.000Z",
            "resets_in_seconds": 10612, "api_key": "toy...lex",
            "per_second_limits": {"all_requests": 30, "semantic_search": 1, "docs": "x"}}}))
        result = self.usage(web, OPENALEX_API_KEY="toy-openalex")
        self.assertEqual(result["records"], [{
            "daily_budget_usd": 1, "daily_used_usd": 0.25, "daily_remaining_usd": 0.75,
            "prepaid_balance_usd": 0, "resets_at": "2024-07-01T14:37:00.000Z",
            "resets_in_seconds": 10612, "requests_per_second": 30,
            "semantic_searches_per_second": 1}])
        self.assertEqual(web.headers, [{"Authorization": "Bearer toy-openalex"}])

    def test_usage_with_an_unknown_layout(self):
        with self.assertRaisesRegex(lit.ServiceError, "no allowance"):
            self.usage(Web(("/rate-limit", {"x": 1})), OPENALEX_API_KEY="toy-openalex")

if __name__ == "__main__":
    unittest.main()
