import json
import unittest

from skill_scripts import lit_common as lit
from skill_scripts import lit_openalex as openalex
from test_lit_common import Web, sent

HOME = "https://openalex.org/"

def work(ident, **more):
    return {"id": HOME + ident, "display_name": "Toy " + ident, **more}

def listed(*items, count=None):
    return {"meta": {"count": len(items) if count is None else count}, "results": list(items)}

def run(web, text, limit=None, sort=None):
    return openalex.run(lit.Call(web.client(), "openalex", text), text, limit, sort)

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
        web = Web(("/works/", base), ("filter=doi", listed(base)), ("cites", listed(work("W7000003"))),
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

    def test_profiles_have_yearly_counts_with_the_newest_year_first(self):
        profile = {"display_name": "Toy", "homepage_url": "https://toy.example/",
            "summary_stats": {"i10_index": 9},
            "topics": [{"display_name": f"Topic {n}"} for n in range(12)],
            "counts_by_year": [
                {"year": 2022, "works_count": 1, "oa_works_count": 1, "cited_by_count": 4},
                {"year": 2024, "works_count": 3, "oa_works_count": 2, "cited_by_count": 6}]}
        web = Web(("/authors/", {"id": HOME + "A7000010", **profile}), ("/works?", listed()),
            ("/sources/", {"id": HOME + "S7000020", **profile}))
        author, venue = (run(web, ident)["records"][0] for ident in ("A7000010", "S7000020"))
        for record in (author, venue):
            self.assertEqual(record["i10_index"], 9)
            self.assertEqual(record["counts_by_year"], [
                {"year": 2024, "works_count": 3, "cited_by_count": 6},
                {"year": 2022, "works_count": 1, "cited_by_count": 4}])
        self.assertEqual(author["topics"], [f"Topic {n}" for n in range(8)])
        self.assertEqual(venue["homepage"], "https://toy.example/")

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
        for query, web in (("W11", Web(("/works/W11", 404))),
                ("10.5555/x", Web(("/works?", listed())))):
            for command in ("openalex_get_work", "openalex_references"):
                result = run(web, f"{command}: {query}")
                self.assertEqual((result["returned"], len(result["notes"])), (0, 1))
                self.assertIn(query, result["notes"][0])
                self.assertIn("openalex_search_works", result["notes"][0])

    def test_refusals(self):
        for text, why in (("openalex_get_work:", "DOI"), ("openalex_venue_info", "ISSN"),
                ("openalex_get_author: Mira", "author identifier"),
                ("openalex_citations: A7000010", "work identifier"),
                ("openalex_get_topic: now", "Unknown"),
                ("openalex_usage: now", "nothing after"),
                ("x" * 1501, "1500 characters"),
                ("openalex_search_works: " + "x" * 1501, "1500 characters"),
                ("heat open_access_only=yes", "true or false"),
                ("heat year_from=2021,type:x", "4 digits"),
                ("openalex_search_works:", "search words or a filter"),
                ("openalex_search_works: open_access_only=false", "search words or a filter"),
                ("openalex_search_works: sort=date", "search words or a filter"),
                ("year_from=2020", "openalex_search_works"),
                ("openalex_search_works: year_from=2020 sort=relevance", "relevance needs"),
                ("openalex_search_works: heat sort=oldest", "sort must be"),
                ("heat sort=date", "openalex_search_works"),
                ("openalex_search_works: heat work_type=banana", "work_type.*article"),
                ('openalex_search_works: heat venue="Toy Journal"', "venue.*openalex_venue_info"),
                ("heat venue=A7000010", "venue"),
                ("openalex_citations: W11 work_type=review", "work_type"),
                ("openalex_citations: W11 sort=oldest", "sort must be"),
                ("openalex_citations: W11 sort=relevance", "relevance needs"),
                ("openalex_references: W11 sort=date", "sort"),
                ("W11 venue=S7000020", "venue"),
                ("openalex_search_authors: Mira sort=date", "sort")):
            web = Web()
            with self.assertRaisesRegex(lit.InputError, why):
                run(web, text)
            self.assertEqual(web.urls, [])

    def test_retraction_flag(self):
        for flag in (True, False, None):
            web = Web(("/works/W11", work("W11", is_retracted=flag)))
            self.assertIs(run(web, "W11")["records"][0]["retracted"], flag)
            self.assertIn("is_retracted", sent(web.urls[0])["select"])

    def test_search_filters_by_work_type_and_venue(self):
        for command in ("openalex_search_works: ", ""):
            for venue in ("s7000020", HOME + "S7000020"):
                web = Web(("/works?", listed()))
                run(web, f"{command}urban heat work_type=Review venue={venue} year_from=2020")
                self.assertEqual(sent(web.urls[0])["filter"], "publication_year:2020-,"
                    "type:review,primary_location.source.id:S7000020")

    def test_venue_filter_takes_an_issn(self):
        for command in ("openalex_search_works: ", ""):
            for issn in ("1234-567x", "issn:1234-567X"):
                web = Web(("/sources/issn:1234-567X", {"id": HOME + "S7000020"}),
                    ("/works?", listed(work("W11"))))
                result = run(web, f"{command}urban heat venue={issn}")
                self.assertEqual(result["returned"], 1)
                self.assertEqual(sent(web.urls[-1])["filter"],
                    "primary_location.source.id:S7000020")

    def test_venue_filter_with_an_unknown_issn_does_not_search_everywhere(self):
        web = Web(("/sources/issn:1234-5678", 404))
        with self.assertRaisesRegex(lit.InputError, "1234-5678.*openalex_venue_info"):
            run(web, "openalex_search_works: urban heat venue=1234-5678")
        self.assertEqual(len(web.urls), 1)

    def test_search_order(self):
        for setting, flag, order, name in (
                ("", None, None, "relevance"), ("sort=relevance", None, None, "relevance"),
                ("sort=citations", None, "cited_by_count:desc", "citations"),
                ("sort=Date", None, "publication_date:desc", "date"),
                ("", "pub_date", "publication_date:desc", "date"),
                ("sort=citations", "relevance", None, "relevance")):
            with self.subTest(setting=setting, flag=flag):
                web = Web(("/works?", listed()))
                result = run(web, "openalex_search_works: urban heat " + setting, sort=flag)
                self.assertEqual((sent(web.urls[0]).get("sort"), result["sort"]), (order, name))

    def test_order_of_citing_works(self):
        for setting, flag, order, name in (
                ("", None, "cited_by_count:desc", "citations"),
                (" sort=citations", None, "cited_by_count:desc", "citations"),
                (" sort=date", None, "publication_date:desc", "date"),
                ("", "pub_date", "publication_date:desc", "date")):
            with self.subTest(setting=setting, flag=flag):
                web = Web(("filter=doi", listed(work("W11"))), ("cites", listed(work("W12"))))
                for argument in ("W11", "10.5555/x"):
                    result = run(web, f"openalex_citations: {argument}{setting}", sort=flag)
                    self.assertEqual((sent(web.urls[-1])["sort"], result["sort"]), (order, name))

    def test_search_with_filters_only(self):
        web = Web(("/works?", listed(work("W11"))))
        result = run(web, "openalex_search_works: venue=S7000020 year_from=2024")
        first = sent(web.urls[0])
        self.assertNotIn("search", first)
        self.assertEqual((first["sort"], result["sort"], result["returned"]),
            ("cited_by_count:desc", "citations", 1))
        run(web, "openalex_search_works: work_type=review sort=date")
        self.assertEqual(sent(web.urls[-1])["sort"], "publication_date:desc")

    def test_doi_of_several_works(self):
        chosen = work("W901", cited_by_count=75, referenced_works=[HOME + "W5"])
        other = work("W900", cited_by_count=4, publication_year=2019, is_retracted=True)
        web = Web(("filter=doi", listed(chosen, other)), ("cites", listed(work("W3"))),
            ("ids.openalex", listed(work("W5"))))
        for command, first in (("openalex_get_work", "W901"), ("openalex_citations", "W3"),
                ("openalex_references", "W5")):
            result = run(web, command + ": https://doi.org/10.5555/demo,42")
            self.assertEqual(result["records"][0]["openalex_id"], first)
            self.assertEqual(result["other_works_with_this_doi"], [{"openalex_id": "W900",
                "title": "Toy W900", "year": 2019, "cited_by_count": 4, "retracted": True}])
            self.assertIn("other_works_with_this_doi", result["untrusted"]["fields"])
            self.assertRegex(result["notes"][0], "2 works.*W901.*75 citations")
        request = sent(web.urls[0])
        self.assertEqual((request["filter"], request["sort"], request["per_page"]),
            ('doi:"10.5555/demo,42"', "cited_by_count:desc", "20"))

    def test_doi_lookup_asks_for_retracted_works_too(self):
        web = Web(("/works?", listed(work("W11", is_retracted=True))))
        result = run(web, "10.5555/x")
        self.assertIs(result["records"][0]["retracted"], True)
        self.assertNotIn("other_works_with_this_doi", result)
        self.assertEqual(result["notes"], [])
        request = sent(web.urls[0])
        self.assertEqual((request["include_pulled"], request["corpus"]), ("true", "all"))

    def test_author_by_orcid(self):
        author = {"id": HOME + "A7000010", "display_name": "Mira Solberg"}
        for query in ("0000-0002-1825-009x", "https://orcid.org/0000-0002-1825-009X",
                "openalex_get_author: orcid:0000-0002-1825-009X works_sample=1"):
            web = Web(("/authors/orcid:0000-0002-1825-009X", author),
                ("/works?", listed(work("W11"))))
            result = run(web, query)
            self.assertEqual(result["records"][0]["author_id"], "A7000010")
            self.assertEqual(sent(web.urls[1])["filter"], "author.id:A7000010")

    def test_unknown_profile_leads_to_the_search_by_name(self):
        for query, command in (("A7000010", "openalex_search_authors"),
                ("0000-0002-1825-0097", "openalex_search_authors"),
                ("S7000020", "openalex_venue_info"),
                ("openalex_venue_info: 1234-5678", "openalex_venue_info")):
            result = run(Web(("https://", 404)), query)
            self.assertEqual((result["returned"], len(result["notes"])), (0, 1))
            self.assertIn(query.split()[-1], result["notes"][0])
            self.assertIn(command + ": NAME", result["notes"][0])

    def test_work_record_has_identifiers_and_licence(self):
        for pmcid in ("7000001", "PMC7000001"):
            web = Web(("/works/W11", work("W11", ids={
                "pmid": "https://pubmed.ncbi.nlm.nih.gov/31000001",
                "pmcid": "https://www.ncbi.nlm.nih.gov/pmc/articles/" + pmcid},
                best_oa_location={"license": "cc-by"}, primary_location={"license": None})))
            record = run(web, "W11")["records"][0]
            self.assertEqual([record[name] for name in ("openalex_id", "pmid", "pmcid", "license")],
                ["W11", "31000001", "PMC7000001", "cc-by"])
            asked = sent(web.urls[0])["select"].split(",")
            self.assertLessEqual({"ids", "best_oa_location"}, set(asked))
        record = run(Web(("/works/W11", work("W11"))), "W11")["records"][0]
        self.assertEqual([record[name] for name in ("pmid", "pmcid", "license")], [None] * 3)

    def test_work_record_has_publication_details(self):
        web = Web(("/works/W11", work("W11", language="en", fwci=2.5, referenced_works_count=31,
            biblio={"volume": "6", "issue": "2", "first_page": "101", "last_page": "118"},
            open_access={"is_oa": True, "oa_status": "green"},
            best_oa_location={"pdf_url": "https://repo.example/w11.pdf"},
            primary_topic={"display_name": "Kelp Ecology"},
            keywords=[{"display_name": "kelp"}, {"display_name": "grazing"}],
            primary_location={"source": {"id": HOME + "S7000020", "display_name": "Toy Journal",
                "issn": ["1234-5678", "1234-567X"]}})))
        record = run(web, "W11")["records"][0]
        details = {"language": "en", "volume": "6", "issue": "2", "pages": "101-118",
            "fwci": 2.5, "reference_count": 31, "open_access_status": "green",
            "pdf_link": "https://repo.example/w11.pdf", "main_topic": "Kelp Ecology",
            "keywords": ["kelp", "grazing"], "venue_id": "S7000020",
            "venue_issn": ["1234-5678", "1234-567X"]}
        self.assertEqual({name: record[name] for name in details}, details)
        self.assertLessEqual({"language", "biblio", "fwci", "referenced_works_count",
            "primary_topic", "keywords"}, set(sent(web.urls[0])["select"].split(",")))

    def test_pages_of_a_work(self):
        for first, last, pages in (("e4375", "e4375", "e4375"), ("201", None, "201"),
                (None, None, None)):
            web = Web(("/works/W11", work("W11", biblio={"first_page": first, "last_page": last})))
            self.assertEqual(run(web, "W11")["records"][0]["pages"], pages)

    def test_work_record_names_each_author(self):
        people = [{"author": {"id": HOME + f"A{n}", "display_name": f"Toy {n}",
            "orcid": f"https://orcid.org/0000-0000-0000-{n:04d}"},
            "author_position": "first" if n == 10 else "middle", "is_corresponding": n == 10,
            "institutions": [{"display_name": "Toy Institute"}]} for n in range(10, 22)]
        people[1] = {"author": {"id": None, "display_name": "Toy Group", "orcid": None}}
        web = Web(("/works/W11", work("W11", authorships=people)),
            ("/works?", listed(work("W11", authorships=people))))
        record = run(web, "W11")["records"][0]
        self.assertEqual((record["author_count"], len(record["author_details"])), (12, 12))
        self.assertEqual(record["author_details"][:2], [
            {"name": "Toy 10", "author_id": "A10", "orcid": "https://orcid.org/0000-0000-0000-0010",
                "position": "first", "corresponding": True, "institutions": ["Toy Institute"]},
            {"name": "Toy Group", "author_id": None, "orcid": None, "position": None,
                "corresponding": None, "institutions": []}])
        record = run(web, "openalex_search_works: toy")["records"][0]
        self.assertEqual((record["author_count"], len(record["author_details"]),
            len(record["authors"])), (12, 8, 8))

    def test_author_count_is_unknown_when_openalex_cuts_the_list(self):
        web = Web(("/works?", listed(work("W11", is_authors_truncated=True,
            authorships=[{"author": {"display_name": "Toy 1"}}]))))
        self.assertIsNone(run(web, "kelp")["records"][0]["author_count"])
        self.assertIn("is_authors_truncated", sent(web.urls[0])["select"])

    def test_abstract_is_shown_with_any_licence(self):
        for licence in ("cc-by-nc", None):
            web = Web(("/works", listed(work("W11", best_oa_location={"license": licence},
                abstract_inverted_index={"grow": [1], "Kelp": [0]}))))
            for query in ("kelp", "openalex_search_works: kelp", "10.5555/x"):
                record = run(web, query)["records"][0]
                self.assertEqual((record["abstract"], record["license"]), ("Kelp grow", licence))

    def test_next_page_of_a_search(self):
        for command, words in (("openalex_search_works: ", "urban heat"),
                ("openalex_citations: ", "W7000001")):
            with self.subTest(command=command):
                web = Web(("/works?", listed(work("W11"), work("W12"), count=5)))
                first = run(web, f"{command}{words} max_records=2")
                self.assertNotIn("page", sent(web.urls[0]))
                self.assertEqual((first["next_page"], first["truncated"]), (2, True))
                second = run(web, f"{command}{words} max_records=2 page=2")
                asked = sent(web.urls[1])
                self.assertEqual((asked["page"], asked["per_page"]), ("2", "2"))
                self.assertEqual((second["next_page"], second["truncated"]), (3, True))
                last = run(web, f"{command}{words} max_records=2 page=3")
                self.assertEqual((last["next_page"], last["truncated"]), (None, False))
                self.assertEqual(len(web.urls), 3)

    def test_a_page_past_the_end_says_so(self):
        web = Web(("/works?", listed(count=5)))
        result = run(web, "openalex_search_works: urban heat page=4")
        self.assertEqual((result["returned"], result["total"], result["next_page"]), (0, 5, None))
        self.assertIn("Page 4", result["notes"][0])

    def test_pages_stop_at_10000_works(self):
        web = Web(("/works?", listed(work("W11"), count=20000)))
        result = run(web, "openalex_search_works: urban heat max_records=50 page=200")
        self.assertIsNone(result["next_page"])
        self.assertIs(result["truncated"], True)
        self.assertIn("10000", result["notes"][0])
        for text, why in (("openalex_search_works: heat max_records=50 page=201", "last page is 200"),
                ("openalex_search_works: heat max_records=30 page=334", "last page is 333"),
                ("openalex_citations: 10.5555/toy max_records=50 page=201", "last page is 200"),
                ("openalex_search_works: heat page=0", "whole number"),
                ("openalex_search_works: heat page=two", "whole number"),
                ("heat page=2", "openalex_search_works"),
                ("openalex_references: W11 page=2", "page"),
                ("openalex_search_authors: Mira page=2", "page")):
            web = Web()
            with self.assertRaisesRegex(lit.InputError, why):
                run(web, text)
            self.assertEqual(web.urls, [])

    def test_search_in_title_and_abstract(self):
        web = Web(("/works?", listed(work("W11"))))
        run(web, 'openalex_search_works: "kelp forest" AND decline, loss|gain '
            "search_in=title_abstract year_from=2015")
        asked = sent(web.urls[0])
        self.assertNotIn("search", asked)
        self.assertEqual(asked["filter"], "publication_year:2015-,"
            'title_and_abstract.search:"kelp forest" AND decline loss gain')
        for text, why in (("openalex_search_works: kelp search_in=title", "title_abstract"),
                ("openalex_search_works: year_from=2020 search_in=title_abstract", "words"),
                ("kelp search_in=title_abstract", "openalex_search_works"),
                ("openalex_citations: W11 search_in=title_abstract", "search_in")):
            web = Web()
            with self.assertRaisesRegex(lit.InputError, why):
                run(web, text)
            self.assertEqual(web.urls, [])

    def test_each_request_shows_the_budget_that_is_left(self):
        budget = {"x-ratelimit-remaining-usd": "0.0421", "x-ratelimit-reset": "5120"}
        body = json.dumps(listed(work("W11"))).encode()
        web = Web(("/works?", lit.Answer(200, "OK", budget, body)))
        request = run(web, "openalex_search_works: kelp")["provenance"]["requests"][0]
        self.assertEqual((request["budget_left_usd"], request["budget_resets_in_seconds"]),
            (0.0421, 5120))
        call = lit.Call(Web(("/works?", lit.Answer(429, "Slow", budget))).client(), "openalex", "x")
        with self.assertRaises(lit.ServiceError):
            openalex.run(call, "openalex_search_works: kelp", None)
        self.assertEqual(call.requests[0]["budget_left_usd"], 0.0421)
        odd = {"x-ratelimit-remaining-usd": "run this", "x-ratelimit-reset": "-1"}
        web = Web(("/works?", lit.Answer(200, "OK", odd, body)))
        request = run(web, "openalex_search_works: kelp")["provenance"]["requests"][0]
        self.assertEqual(set(request), {"url", "attempts"})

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
