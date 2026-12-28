import io
import json
import threading
import time
import unittest
import urllib.parse
from datetime import date
from unittest import mock

from skill_scripts import lit_common as lit

class Web:

    def __init__(self, *routes):
        self.routes = [(part, list(replies)) for part, *replies in routes]
        self.urls, self.headers, self.starts, self.now = [], [], [], 0.0

    def clock(self):
        return self.now

    def sleep(self, seconds):
        self.now += max(seconds, 0.001)

    def __call__(self, url, timeout, headers):
        self.urls.append(url)
        self.headers.append(headers)
        self.starts.append(self.now)
        for part, replies in self.routes:
            if part in url:
                reply = replies.pop(0) if len(replies) > 1 else replies[0]
                break
        else:
            raise AssertionError("unexpected request: " + url)
        if isinstance(reply, Exception):
            raise reply
        if isinstance(reply, lit.Answer):
            return reply
        if isinstance(reply, int):
            return lit.Answer(reply)
        if isinstance(reply, dict):
            reply = json.dumps(reply)
        return lit.Answer(200, "OK", {}, reply.encode() if isinstance(reply, str) else reply)

    def client(self, **env):
        return lit.Client(env, self, self.clock, self.sleep, lambda: date(2024, 6, 30))

def sent(url):
    query = urllib.parse.parse_qs(urllib.parse.urlsplit(url).query)
    return {name: values[0] for name, values in query.items()}

class Arguments(unittest.TestCase):
    def test_loose_limits(self):
        for raw, value in (("7", 7), (4.9, 4), ("null", None), ("", None),
                (float("nan"), None), (float("inf"), None)):
            self.assertEqual(lit.clean_limit(raw), value)
        self.assertEqual([lit.bounded(n) for n in (0, 500, 4, None)], [1, 20, 4, 5])
        with self.assertRaisesRegex(lit.InputError, "limit"):
            lit.clean_limit("many")

    def test_loose_sort(self):
        for raw in ("null", None, "", "Citations", "citation", "citationCount",
                "Citation_Count"):
            self.assertIsNone(lit.clean_sort(raw))
        self.assertEqual(lit.clean_sort(" PUB_DATE "), "pub_date")
        with self.assertRaisesRegex(lit.InputError, "sort"):
            lit.clean_sort("oldest")

    def test_doi_forms(self):
        for raw in ("10.5555/a.1", "doi: 10.5555/a.1.", "https://doi.org/10.5555%2Fa.1;",
                "http://dx.doi.org/10.5555/a.1?x=1", "10.5555/a.1)."):
            self.assertEqual(lit.read_doi(raw), "10.5555/a.1")
        self.assertEqual(lit.read_doi("10.5555/a(1)"), "10.5555/a(1)")
        for raw in ("see 10.5555/a.1", "10.5555/.", "10.5555", "lake"):
            self.assertIsNone(lit.read_doi(raw))
        for raw in ("10.5555/../../usage?x=1", "https://doi.org/10.5555/%2e%2e/a"):
            with self.assertRaises(lit.InputError):
                lit.read_doi(raw)

class Reading(unittest.TestCase):
    def test_hostile_xml(self):
        deep = b"<a>" * 300 + b"</a>" * 300
        bomb = b'<!DOCTYPE a [<!ENTITY x "yy"><!ENTITY z "&x;&x;">]><a>&z;</a>'
        for body, why in ((deep, "nested"), (bomb, "entities"), (b"<a>", "readable"),
                (b"<?xml version='1.0' encoding='no'?><a/>", "readable")):
            with self.assertRaisesRegex(ValueError, why):
                lit.parse_xml(body)

    def test_external_doctype_is_not_loaded(self):
        root = lit.parse_xml(b'<!DOCTYPE a SYSTEM "file:///nowhere"><a>x&nbsp;&#38;&eacute;</a>')
        self.assertEqual(root.text, "x\u00a0&\u00e9")

    def test_size_ceiling_holds_while_reading(self):
        stream = io.BytesIO(b"x" * 300000)
        with self.assertRaises(lit.BodyTooLarge):
            lit.read_bounded(stream, 100000)
        self.assertLess(stream.tell(), 200000)

    def test_deep_json(self):
        web = Web(("works", b'{"a":' + b"[" * 200000 + b"]" * 200000 + b"}"))
        with self.assertRaisesRegex(lit.ServiceError, "JSON"):
            lit.Call(web.client(), "crossref", "x").get_json("crossref", "/works")

class Reply(io.BytesIO):
    def __init__(self, body, code=200, **headers):
        super().__init__(body)
        self.code, self.reason, self.headers = code, "Phrase", headers

class Network(unittest.TestCase):
    def test_honest_client_name(self):
        with mock.patch.object(lit.OPENER, "open", return_value=Reply(b"ok")) as opened:
            answer = lit.https_get("https://api.crossref.org/works", 5, {"X-api-key": "toy"})
        self.assertEqual(answer.body, b"ok")
        request = opened.call_args[0][0]
        self.assertEqual(request.get_header("User-agent"), "scholarly-search/1.0")
        self.assertEqual(request.get_header("X-api-key"), "toy")

    def test_time_limit_covers_the_body(self):
        class Slow(Reply):
            def read1(self, size=-1):
                time.sleep(0.02)
                return b"x"

        with mock.patch.object(lit.OPENER, "open", return_value=Slow(b"")):
            began = time.monotonic()
            with self.assertRaises(TimeoutError):
                lit.https_get("https://api.crossref.org/works", 0.2, {})
        self.assertLess(time.monotonic() - began, 2)

    def test_short_body_is_a_broken_connection(self):
        reply = Reply(b"ab", **{"Content-Length": "9"})
        with mock.patch.object(lit.OPENER, "open", return_value=reply), \
            self.assertRaises(ConnectionError):
            lit.https_get("https://api.crossref.org/", 5, {})

    def test_redirect_to_another_host_is_refused(self):
        request = lit.urllib.request.Request("https://api.crossref.org/works")
        follow = lit.SameHostRedirects().redirect_request
        self.assertIsNone(follow(request, None, 302, "", {}, "https://example.org/x"))
        self.assertIsNotNone(follow(request, None, 302, "", {}, "https://api.crossref.org/y"))

    def test_timeout_names_service_and_time(self):
        web = Web(("works", TimeoutError()))
        with self.assertRaisesRegex(lit.ServiceError, "Crossref.*25 seconds"):
            lit.Call(web.client(), "crossref", "x").get_json("crossref", "/works")
        self.assertEqual(len(web.urls), 1)

    def test_waits_heed_advice_up_to_the_cap(self):
        limited = lit.Answer(429, "", {"retry-after": "60"})
        for key, cap in (("crossref", 5), ("s2", 15), ("epmc-text", 10), ("eutils", 1.5)):
            web = Web(("/x", limited, {}))
            lit.Call(web.client(), "crossref", "x").get_json(key, "/x")
            self.assertAlmostEqual(web.starts[1] - web.starts[0], cap, places=2)

    def test_arxiv_waits_grow_from_three_seconds(self):
        web = Web(("/x", 429, 429, "<a/>"))
        lit.Call(web.client(), "arxiv", "x").get_xml("arxiv", "/x")
        self.assertEqual([round(s, 1) for s in web.starts], [3, 6, 12])

    def test_arxiv_gets_a_longer_limit_than_the_others(self):
        limits = {}

        def transport(url, timeout, headers):
            limits[lit.urllib.parse.urlsplit(url).hostname] = timeout
            return lit.Answer(200)

        client = lit.Client({}, transport, Web().clock, lambda seconds: None)
        client.pacers = {name: lit.Pacer(0, False, lambda: 0, None, False)
            for name in client.pacers}
        for key in lit.SERVICES:
            if key != "epmc-text":
                lit.Call(client, "arxiv", "x").get(key, "/x")
        self.assertEqual(limits.pop("export.arxiv.org"), 60)
        self.assertEqual(set(limits.values()), {25})

    def test_article_files_may_need_more_than_a_minute(self):
        self.assertGreaterEqual(lit.SERVICES["epmc-text"].timeout, 64 * 1.5)

    def test_arxiv_is_not_asked_before_the_wait_that_it_names(self):
        web = Web(("/x", lit.Answer(429, "", {"retry-after": "20"}), "<a/>"))
        lit.Call(web.client(), "arxiv", "x").get_xml("arxiv", "/x")
        self.assertGreaterEqual(web.starts[1] - web.starts[0], 20)
        web = Web(("/x", lit.Answer(429, "", {"retry-after": "600"})))
        with self.assertRaisesRegex(lit.ServiceError, "429.*600 seconds"):
            lit.Call(web.client(), "arxiv", "x").get_xml("arxiv", "/x")
        self.assertEqual(len(web.urls), 1)

    def test_semantic_scholar_gets_six_tries_with_a_key_and_two_without(self):
        for env, starts in (({}, [0, 1]),
                ({"SEMANTIC_SCHOLAR_API_KEY": "toy-key-value"}, [0, 1, 3, 7, 15, 30])):
            web = Web(("/x", 429))
            with self.assertRaisesRegex(lit.ServiceError, "429"):
                lit.Call(web.client(**env), "semanticscholar", "x").get("s2", "/x")
            self.assertEqual([round(start) for start in web.starts], starts)
        web = Web(("/x", 429))
        with self.assertRaises(lit.ServiceError):
            lit.Call(web.client(OPENALEX_API_KEY="toy-key-value"), "openalex", "x").get(
                "openalex", "/x")
        self.assertEqual(len(web.urls), 2)

class Pacing(unittest.TestCase):
    def run_together(self, client, key, count):
        def one():
            try:
                lit.Call(client, "pubmed", "x").get(key, "/x")
            except lit.ServiceError:
                pass

        threads = [threading.Thread(target=one) for _ in range(count)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()

    def recorder(self, delay=0.0, fail_first=False):
        seen = {"starts": [], "open": 0, "most": 0}
        lock = threading.Lock()

        def transport(url, timeout, headers):
            with lock:
                first = not seen["starts"]
                seen["starts"].append(time.monotonic())
                seen["open"] += 1
                seen["most"] = max(seen["most"], seen["open"])
            time.sleep(delay)
            with lock:
                seen["open"] -= 1
            if first and fail_first:
                raise ConnectionError()
            return lit.Answer(200, "OK", {}, b"{}")

        return seen, transport

    def assert_gaps(self, starts, least):
        gaps = [b - a for a, b in zip(starts, starts[1:])]
        self.assertGreaterEqual(min(gaps), least - 0.02)

    def test_index_t8_ncbi_spacing_has_a_floor(self):
        runs, threads = [], []
        for spacing in ("", "0", "soon"):
            seen, transport = self.recorder(0.7, fail_first=True)
            client = lit.Client({"NCBI_MIN_INTERVAL_MS": spacing}, transport)
            runs.append(seen)
            threads.append(threading.Thread(target=self.run_together, args=(client, "eutils", 3)))
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        for seen in runs:
            self.assertEqual(len(seen["starts"]), 3)
            self.assert_gaps(seen["starts"], 0.5)
            self.assertGreater(seen["most"], 1)

    def test_accept_t8_crossref_runs_one_at_a_time(self):
        seen, transport = self.recorder(0.03, fail_first=True)
        client = lit.Client({"CROSSREF_MAILTO": "reader@example.org"}, transport)
        self.run_together(client, "crossref", 4)
        self.assertEqual((len(seen["starts"]), seen["most"]), (4, 1))
        self.assert_gaps(seen["starts"], 0.4)

    def test_gaps_on_a_simulated_clock(self):
        for key, env, gap in (("crossref", {}, 1.2), ("eutils", {}, 0.5),
            ("idconv", {"NCBI_MIN_INTERVAL_MS": "900"}, 0.9), ("s2", {}, 1),
            ("eutils", {"NCBI_API_KEY": "toy-key-value"}, 0.125),
            ("eutils", {"NCBI_API_KEY": "toy-key-value", "NCBI_MIN_INTERVAL_MS": "50"}, 0.125),
            ("eutils", {"NCBI_API_KEY": "toy-key-value", "NCBI_MIN_INTERVAL_MS": "300"}, 0.3)):
            web = Web(("/x", {}))
            call = lit.Call(web.client(**env), "pubmed", "x")
            call.get(key, "/x")
            web.now += 100
            for _ in range(3):
                call.get(key, "/x")
            self.assert_gaps(web.starts, gap)
            self.assertLess(web.starts[-1] - web.starts[-2], gap + 0.02)

KEYS = {
    "OPENALEX_API_KEY": "toy-openalex+1", "SEMANTIC_SCHOLAR_API_KEY": "toy-scholar+2",
    "CROSSREF_API_KEY": "toy-crossref+3", "NCBI_API_KEY": "toy-ncbi/+4",
}

class Keys(unittest.TestCase):
    def ask(self, web, key, **env):
        call = lit.Call(web.client(**env), "pubmed", "x")
        call.get(key, "/x", [("q", "a")])
        return call

    def test_each_key_reaches_only_its_own_host(self):
        expected = {
            "openalex": {"Authorization": "Bearer toy-openalex+1"},
            "s2": {"x-api-key": "toy-scholar+2"},
            "crossref": {"crossref-api-key": "Bearer toy-crossref+3"},
        }
        for service in lit.SERVICES:
            web = Web(("/x", {}))
            self.ask(web, service, **KEYS)
            self.assertEqual(web.headers, [expected.get(service, {})])
            in_address = {"api_key": "toy-ncbi/+4"} if service == "eutils" else {}
            self.assertEqual(sent(web.urls[0]), {"q": "a", **in_address})

    def test_no_key_sends_nothing_extra(self):
        for service in lit.SERVICES:
            web = Web(("/x", {}))
            self.ask(web, service, OPENALEX_API_KEY="  ")
            self.assertEqual((web.headers, sent(web.urls[0])), ([{}], {"q": "a"}))

    def test_reported_address_has_no_key(self):
        call = self.ask(Web(("/x", {})), "eutils", **KEYS)
        self.assertEqual(call.requests[0]["url"], "https://eutils.ncbi.nlm.nih.gov/x?q=a")

    def test_unusable_key_is_named_and_not_shown(self):
        for value in ("short", "two words here", "line\nbreak-in-key", "caf\u00e9-caf\u00e9"):
            web = Web(("/x", {}))
            with self.assertRaisesRegex(lit.InputError, "OPENALEX_API_KEY") as caught:
                self.ask(web, "openalex", OPENALEX_API_KEY=value)
            self.assertNotIn(value, str(caught.exception))
            self.assertEqual(web.urls, [])
            self.ask(web, "crossref", OPENALEX_API_KEY=value)

    def test_echoed_keys_are_removed(self):
        shown = Web().client(**KEYS).scrub({"a": [
            "k=toy-ncbi/+4", "k=toy-ncbi%2F%2B4", "k=toy-ncbi%2f%2b4", "Bearer toy-openalex+1"]})
        self.assertEqual(shown, {"a": ["k=[key hidden]"] * 3 + ["Bearer [key hidden]"]})

    def test_refused_key_names_its_variable(self):
        for status in (401, 403):
            with self.assertRaisesRegex(lit.ServiceError, "SEMANTIC_SCHOLAR_API_KEY") as caught:
                self.ask(Web(("/x", status)), "s2", **KEYS)
            self.assertNotIn("toy-scholar", str(caught.exception))
            with self.assertRaises(lit.ServiceError) as caught:
                self.ask(Web(("/x", status)), "s2")
            self.assertNotIn("API_KEY", str(caught.exception))

class Identity(unittest.TestCase):
    def test_strongest_identifier_wins(self):
        for record, ident, link in (
                ({"arxiv_id": "2301.00099", "versioned_id": "2301.00099v2", "doi": "10.5555/a",
                    "abstract_link": "https://arxiv.org/abs/2301.00099v2",
                    "doi_link": "https://doi.org/10.5555/a"},
                    "arXiv:2301.00099v2", "https://arxiv.org/abs/2301.00099v2"),
                ({"doi": "10.5555/a", "openalex_id": "W1", "link": "https://openalex.org/W1"},
                    "doi:10.5555/a", "https://openalex.org/W1"),
                ({"pmid": "5", "pmcid": "PMC6", "doi": None, "links": {"pubmed": "p", "pmc": "c"}},
                    "pmid:5", "p"),
                ({"pmcid": "PMC6", "links": {"pmc": "c"}}, "pmcid:PMC6", "c"),
                ({"openalex_id": "W1", "link": "l"}, "openalex:W1", "l"),
                ({"author_id": "A1", "link": "l"}, "openalex:A1", "l"),
                ({"venue_id": "S1", "link": "l"}, "openalex:S1", "l"),
                ({"paper_id": "a", "arxiv_id": "2301.00099", "link": "l"},
                    "arXiv:2301.00099", "l"),
                ({"paper_id": "a", "link": "l"}, "semanticscholar:a", "l"),
                ({"id": "PPR1", "collection": "PPR", "link": "l"}, "europepmc:PPR/PPR1", "l"),
                ({"preprint_doi": "10.5555/p", "preprint_link": "l"}, "doi:10.5555/p", "l")):
            shown = lit.identified(record)
            self.assertEqual((shown["stable_id"], shown["link"]), (ident, link))
            self.assertEqual({**shown, **record}, shown)

    def test_rows_without_an_identifier_stay_as_they_are(self):
        for row in ({"category": "zoology"}, {"month": "2024-01", "new_papers": 4},
                {"label": "a", "status": "not-found"}):
            self.assertEqual(lit.identified(row), row)

if __name__ == "__main__":
    unittest.main()
