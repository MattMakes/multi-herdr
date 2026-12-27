import unittest
import urllib.parse

from skill_scripts import lit_common as lit
from skill_scripts import lit_europepmc as epmc
from test_lit_common import Web

def entry(**changes):
    return {"id": "31000001", "source": "MED", "pmid": "31000001", "pmcid": "PMC7000001",
        "title": "Toy", "isOpenAccess": "Y", "inEPMC": "Y", "inPMC": "N",
        "journalInfo": {"journal": {"title": "Toy Journal"}}, **changes}

def found(*entries, **extra):
    return {"hitCount": len(entries), "resultList": {"result": list(entries)}, **extra}

def article(body, front="", back=""):
    return (f"<article><front><article-meta>{front}</article-meta></front>"
        f"<body>{body}</body><back>{back}</back></article>")

def run(web, text, limit=None):
    return epmc.run(lit.Call(web.client(), "europepmc", text), text, limit)

class Metadata(unittest.TestCase):
    def test_accept_t4_search_with_next_page(self):
        web = Web(("/search", found({"id": "70000001", "source": "MED", "pmid": "70000001",
            "pmcid": "PMC7000001"}, nextCursorMark="abc")))
        result = run(web, "tick saliva", 1)
        sent = urllib.parse.parse_qs(urllib.parse.urlsplit(web.urls[0]).query)
        self.assertEqual((sent["resultType"], sent["pageSize"]), (["lite"], ["1"]))
        record = result["records"][0]
        self.assertEqual((record["pmid"], record["pmcid"]), ("70000001", "PMC7000001"))
        self.assertEqual(record["link"], "https://europepmc.org/article/MED/70000001")
        self.assertTrue(result["has_more"])

    def test_dispatch_t15_incomplete_entry_is_skipped(self):
        data = found({"id": "1", "source": "MED"}, {"id": "2"})
        result = run(Web(("/search", {**data, "hitCount": 57})), "x")
        self.assertEqual((result["returned"], result["total"]), (1, 57))
        self.assertFalse(result["has_more"])

class Requests(unittest.TestCase):
    def test_what_counts_as_full_text(self):
        for text in ("PMC7000001", "pmid: 31000001", "PMCID=7000001", "fulltext: 31000001",
                "full text PMC7000001", "sections: 31000001"):
            self.assertIsNotNone(epmc.wants_full_text(text), text)
        for text in ("31000001", "tick saliva", "full text mining", "pmid:1 AND tick"):
            self.assertIsNone(epmc.wants_full_text(text), text)

    def test_spellings_of_one_article(self):
        nih = "ncbi.nlm.nih.gov"
        same = ("PMC7000001, pmc7000001 pmcid=7000001 "
            f"https://pmc.{nih}/articles/PMC7000001/ "
            f"www.{nih}/pmc/articles/PMC7000001 "
            "https://europepmc.org/article/PMC/PMC7000001")
        self.assertEqual([e[1:] for e in epmc.read_ids(same)], [("pmcid", "PMC7000001")])
        same = (f"31000001 PMID:31000001 https://pubmed.{nih}/31000001/ "
            "https://europepmc.org/abstract/MED/31000001")
        self.assertEqual([e[1:] for e in epmc.read_ids(same)], [("pmid", "31000001")])

    def test_missing_identifier(self):
        web = Web()
        with self.assertRaisesRegex(lit.InputError, "Example"):
            run(web, "fulltext:")
        record = run(web, "fulltext: banana")["records"][0]
        self.assertEqual((record["status"], web.urls), ("unrecognised", []))

class FullText(unittest.TestCase):
    def read(self, body, front="", back="", text="PMC7000001"):
        web = Web(("/search", found(entry())), ("fullTextXML", article(body, front, back)))
        return run(web, text)["records"][0]

    def test_index_t10_closed_article(self):
        web = Web(("/search", found(entry(isOpenAccess="N"))))
        record = run(web, "fulltext: 31000001")["records"][0]
        self.assertEqual((record["status"], record["title"]), ("closed-access", "Toy"))
        self.assertEqual(record["journal"], "Toy Journal")
        self.assertEqual(len(web.urls), 1)

    def test_other_statuses(self):
        self.assertEqual(run(Web(("/search", found())), "PMC1")["records"][0]["status"],
            "not-found")
        web = Web(("/search", found(entry(pmcid=None))))
        self.assertEqual(run(web, "pmid:31000001")["records"][0]["status"], "no-pmcid")
        web = Web(("/search", found(entry())), ("fullTextXML", 503))
        record = run(web, "PMC7000001")["records"][0]
        self.assertEqual((record["status"], len(web.urls)), ("file-unavailable", 3))

    def test_index_t11_sections_and_captions(self):
        record = self.read(
            "<sec><title>2. Findings</title><p>Al<b>pha</b></p>"
            "<fig id='f1'><label>1</label><caption><p>Toy plot</p></caption></fig>"
            "<sec><title>More</title><p>Beta 007</p>"
            "<fig id='f2'><label>2</label><caption><p>Second plot</p></caption></fig>"
            "</sec></sec>", back="<ref-list><ref/><ref/></ref-list>")
        section = record["sections"][0]
        self.assertEqual((section["category"], section["text"]), ("results", "Alpha More Beta 007"))
        self.assertEqual(record["figure_count"], 2)
        self.assertEqual([f["caption"] for f in record["figures"]], ["Toy plot", "Second plot"])
        self.assertEqual(record["reference_count"], 2)

    def test_index_t12_long_article(self):
        record = self.read("<sec><p>" .join([""] + ["x" * 5000 + "</p></sec>"] * 14))
        self.assertEqual((len(record["overview"]), len(record["sections"])), (14, 10))
        self.assertEqual(record["overview"][13]["length"], 5000)
        self.assertEqual(record["overview"][13]["title"], "Section 14")
        self.assertTrue(all(s["text"] == "x" * 1200 + "\u2026" for s in record["sections"]))

    def test_index_t13_hostile_files(self):
        bomb = ('<!DOCTYPE a [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;">]>'
            "<article>&b;</article>")
        files = ((b" " * (lit.MAX_BODY + 1), "larger"), ("<a>" * 300, "nested"),
            (bomb, "entities"))
        for body, why in files:
            web = Web(("/search", found(entry())), ("fullTextXML", body))
            record = run(web, "PMC7000001")["records"][0]
            self.assertEqual(record["status"], "file-unavailable")
            self.assertIn(why, record["reason"])

    def test_cells_breaks_and_lists_are_set_apart(self):
        node = lit.parse_xml(b"<x>H<sub>2</sub>O<break/>a<list><list-item><p>b</p></list-item>"
            b"</list><table><tr><td>01</td><td>02</td></tr></table></x>")
        self.assertEqual(epmc.plain(node), "H2O a b 01 02")

    def test_loose_opening_text_is_a_section(self):
        record = self.read("<p>Opening</p><sec sec-type='methods'><title>How</title>"
            "<p>Done</p></sec>")
        self.assertEqual([(s["category"], s["text"]) for s in record["sections"]],
            [("other", "Opening"), ("methods", "Done")])

    def test_categories(self):
        for title, name in (("1. Background", "introduction"), ("II. Methodology", "methods"),
                ("Experimental procedure", "methods"), ("3.1 Findings", "results"),
                ("Results and Discussion", "results-discussion"),
                ("Findings with discussion", "results-discussion"),
                ("Summary", "conclusion"), ("Data", "other"),
                ("4 Discussion", "discussion"), ("Introductory", "other")):
            self.assertEqual(epmc.category(None, title), name, title)
        self.assertEqual(epmc.category("materials|methods", "Results"), "methods")
        self.assertEqual(epmc.category("results|discussion", ""), "results-discussion")

    def test_number_of_articles(self):
        hits = [found(entry(pmcid=f"PMC{n}", isOpenAccess="N")) for n in range(1, 8)]
        text = "fulltext: " + " ".join(f"PMC{n}" for n in range(1, 8))
        for limit, count in ((None, 2), (20, 5)):
            result = run(Web(("/search", *hits)), text, limit)
            self.assertEqual((result["returned"], len(result["not_processed"])),
                (count, 7 - count))

    def test_time_budget(self):
        web = Web(("/search", found(entry(pmcid="PMC1")), found(entry(pmcid="PMC2"))),
            ("fullTextXML", article("<sec><p>x</p></sec>")))
        client = web.client()

        def slow(url, timeout, headers):
            web.now += 21
            return web(url, timeout, headers)

        client.transport = slow
        result = epmc.run(lit.Call(client, "europepmc", "x"), "fulltext: PMC1 PMC2 PMC3", 3)
        self.assertEqual([r["status"] for r in result["records"]],
            ["ok", "skipped-time", "skipped-time"])
        self.assertEqual(sum("fullText" in url for url in web.urls), 1)

if __name__ == "__main__":
    unittest.main()
