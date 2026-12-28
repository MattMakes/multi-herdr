import unittest

from skill_scripts import lit_common as lit
from skill_scripts import lit_preprints as preprints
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

    def test_posting_has_the_address_of_its_article_xml(self):
        address = "https://www.biorxiv.org/content/early/2024/05/06/1.source.xml"
        for given, shown in ((address, address), ("", None)):
            web = Web(("details", page(posting("Toy", jatsxml=given))))
            self.assertEqual(run(web, "10.1101/1")["records"][0]["xml_link"], shown)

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
            "published_journal": "Toy", "preprint_title": "T", "preprint_platform": "bioRxiv",
            "preprint_author_corresponding_institution": "Toy Institute"}
        web = Web(("/pubs/biorxiv/", page(row)), ("/publisher/10.5555/", page(row)))
        for text in ("published:", "published: publisher=10.5555"):
            record = run(web, text)["records"][0]
            self.assertEqual((record["preprint_doi"], record["journal_doi"]),
                ("10.1101/1", "10.5555/j"))
            self.assertEqual((record["platform"], record["institution"]),
                ("bioRxiv", "Toy Institute"))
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
