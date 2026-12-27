import pathlib
import tempfile
import unittest

from skill_scripts import lit_arxiv as arxiv
from skill_scripts import lit_common as lit
from test_lit_common import Web, sent

def paper(ident, title="Toy", extra=""):
    return (f"<entry><title>{title}</title><id>http://arxiv.org/abs/{ident}</id>"
        f"<summary>  A\n  toy  </summary>{extra}</entry>")

def feed(*entries):
    return ('<feed xmlns="http://www.w3.org/2005/Atom" '
        'xmlns:arxiv="http://arxiv.org/schemas/atom">'
        + "".join(entries) + "</feed>")

def run(web, text):
    return arxiv.run(lit.Call(web.client(), "arxiv", text), text)

class Lookup(unittest.TestCase):
    def test_index_t1_spellings_meet(self):
        web = Web(("api/query", feed(paper("2301.00099v2"))))
        page = "https://arxiv.org/abs/2301.00099"
        result = run(web, f"2301.00099v2, {page}, banana")
        self.assertEqual([r["version"] for r in result["records"]], [2])
        self.assertEqual(result["duplicates"],
            [{"identifier": page, "covered_by": "2301.00099v2"}])
        self.assertEqual((result["not_found"], len(web.urls)), (["banana"], 1))
        self.assertEqual((result["asked_for"], result["found"]), (3, 2))

    def test_index_t2_topic_words(self):
        web = Web()
        with self.assertRaisesRegex(lit.InputError, "openalex.*: lake sediment"):
            run(web, "ti:lake AND sediment")
        self.assertEqual(web.urls, [])

    def test_index_t3_stays_limited(self):
        web = Web(("api/query", 429))
        with self.assertRaises(lit.ServiceError) as caught:
            run(web, "2301.00099")
        self.assertEqual((len(web.urls), caught.exception.identifiers), (3, ["2301.00099"]))

    def test_id_t1_link(self):
        web = Web(("api/query", feed(paper("2105.04321v3"))))
        result = run(web, "https://arxiv.org/abs/2105.04321")
        record = result["records"][0]
        self.assertEqual((record["arxiv_id"], record["version"], record["abstract"]),
            ("2105.04321", 3, "A toy"))
        self.assertEqual(result["mode"], "arxiv-lookup")
        self.assertEqual(sent(web.urls[0]), {"id_list": "2105.04321", "max_results": "1"})

    def test_id_t2_feed_order(self):
        for order in ((3, 2), (2, 3), (3, 2, 3)):
            web = Web(("api/query", feed(*(paper(f"2105.04321v{v}") for v in order))))
            result = run(web, "2105.04321, 2105.04321v2 arXiv:2105.04321v3")
            self.assertEqual([r["version"] for r in result["records"]], [3, 2])
            self.assertEqual(result["duplicates"],
                [{"identifier": "arXiv:2105.04321v3", "covered_by": "2105.04321"}])
            self.assertEqual(result["not_found"], [])

    def test_id_t3_missing_version(self):
        result = run(Web(("api/query", feed(paper("2105.04321v4")))), "2105.04321v1,2105.04321")
        self.assertEqual([r["version"] for r in result["records"]], [4])
        self.assertEqual((result["not_found"], result["duplicates"]), (["2105.04321v1"], []))

    def test_id_t4_malformed_is_not_sent(self):
        web = Web(("api/query", feed(paper("2105.04321v1"))))
        result = run(web, "2105.04321,banana")
        self.assertEqual((result["returned"], result["not_found"]), (1, ["banana"]))
        self.assertNotIn("banana", web.urls[0])

    def test_id_t7_topic_words(self):
        for text in ("all:low-power radio telescopes max_results=15 AND "
                "submittedDate:[20210101 TO 20231231]",
                'search_query=all:"low-power radio telescopes"&max_results=15'):
            self.assertEqual(arxiv.subject_words(text), "low-power radio telescopes")

    def test_id_t8_third_attempt(self):
        web = Web(("api/query", 429, 429, feed(paper("2105.04321v1"))))
        result = run(web, "2105.04321")
        self.assertEqual((len(web.urls), result["returned"], result["notes"]), (3, 1, []))

    def test_id_t13_local_file_stays_closed(self):
        with tempfile.TemporaryDirectory() as folder:
            secret = pathlib.Path(folder, "note.txt")
            secret.write_text("MARKER-7731")
            hostile = (f'<!DOCTYPE feed [<!ENTITY x SYSTEM "{secret.as_uri()}">]>'
                + feed(paper("2105.04321v1", "&x;")))
            with self.assertRaises(lit.ServiceError) as caught:
                run(Web(("api/query", hostile)), "2105.04321")
        self.assertNotIn("MARKER", str(caught.exception))

    def test_accept_t5_fixed_version(self):
        extra = ('<link href="https://arxiv.org/abs/2502.04321v3" rel="alternate" type="text/html"/>'
            '<link href="https://arxiv.org/pdf/2502.04321v3" rel="related" '
            'type="application/pdf" title="pdf"/>'
            '<arxiv:primary_category term="cs.DL"/><category term="cs.DL"/>')
        web = Web(("api/query", feed(paper("2502.04321v3", extra=extra))))
        record = run(web, "2502.04321v3")["records"][0]
        self.assertEqual(sent(web.urls[0])["id_list"], "2502.04321v3")
        self.assertEqual((record["version"], record["primary_category"], record["pdf_link"]),
            (3, "cs.DL", "https://arxiv.org/pdf/2502.04321v3"))
        self.assertEqual(record["abstract_link"], "https://arxiv.org/abs/2502.04321v3")

    def test_accept_t11_recovery(self):
        web = Web(("api/query", 429, feed()))
        result = run(web, "2502.04321")
        self.assertEqual((len(web.urls), result["not_found"]), (2, ["2502.04321"]))
        self.assertGreaterEqual(web.starts[1] - web.starts[0], 3)

    def test_spellings(self):
        for text, versioned in (
                ("arXiv: 2301.00099v2", "2301.00099v2"), ("hep-th/9901001", "hep-th/9901001"),
                ("math.GT/0309136v1", "math/0309136v1"),
                ("arxiv.org/pdf/2301.00099v1.pdf", "2301.00099v1"),
                ("10.48550/arXiv.2301.00099", "2301.00099"), ("2301.00099.", "2301.00099")):
            self.assertEqual([w.versioned for w in arxiv.read_ids(text)], [versioned])

    def test_error_entry_and_retired_command(self):
        entry = ("<entry><id>http://arxiv.org/api/errors#x</id><title>Error</title>"
            "<summary>bad id</summary></entry>")
        with self.assertRaisesRegex(lit.ServiceError, "untrusted.*bad id"):
            run(Web(("api/query", feed(entry))), "2301.00099")
        web = Web()
        with self.assertRaisesRegex(lit.InputError, "does not exist any more"):
            run(web, "arxiv_search_papers: lakes")
        self.assertEqual(web.urls, [])

    def test_batch_ceiling(self):
        web = Web(("api/query", feed()))
        result = run(web, " ".join(f"2301.{n:05d}" for n in range(1, 103)))
        self.assertEqual((len(result["not_found"]), len(result["not_processed"])), (100, 2))
        self.assertEqual(len(web.urls), 1)

if __name__ == "__main__":
    unittest.main()
