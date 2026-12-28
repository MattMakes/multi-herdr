import hashlib
import importlib.util
import io
import os
import tempfile
import unittest

from script_page import unpack_script

PAGE_SCRIPT = importlib.util.spec_from_file_location(
    "fetch_file", unpack_script("isolated-experiment-runs", "fetch-file")
)
fetch_file = importlib.util.module_from_spec(PAGE_SCRIPT)
PAGE_SCRIPT.loader.exec_module(fetch_file)
BODY = b"a,b\n1,2\n"
SUM = hashlib.sha256(BODY).hexdigest()


class Response(io.BytesIO):
    address = "https://example.org/x.csv"

    def geturl(self):
        return self.address


class Downgraded(Response):
    address = "http://example.org/x.csv"


class FetchFile(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.target = os.path.join(holder.name, "x.csv")

    def fetch(self, expected, response=Response):
        return fetch_file.fetch(
            "https://example.org/x.csv", expected, self.target, lambda url: response(BODY)
        )

    def test_match_is_kept(self):
        self.assertEqual(self.fetch(SUM), ("verified", True))
        with open(self.target, "rb") as handle:
            self.assertEqual(handle.read(), BODY)

    def test_mismatch_is_deleted(self):
        message, ok = self.fetch("0" * 64)
        self.assertFalse(ok)
        self.assertIn(SUM, message)
        self.assertFalse(os.path.exists(self.target))

    def test_unknown_sum_is_reported(self):
        message, ok = self.fetch("-")
        self.assertTrue(ok)
        self.assertIn("not verified, sha256 " + SUM, message)

    def test_redirect_to_plain_http_is_rejected(self):
        self.assertFalse(self.fetch(SUM, Downgraded)[1])
        self.assertFalse(os.path.exists(self.target))

    def test_list_format(self):
        good = f"https://example.org/x.csv {SUM} x.csv\n\n"
        self.assertEqual(len(fetch_file.parse(good)), 1)
        for bad in (
            f"http://example.org/x.csv {SUM} x.csv",
            "https://example.org/x.csv x.csv",
            f"https://example.org/x.csv {SUM} ../x.csv",
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                fetch_file.parse(bad)


if __name__ == "__main__":
    unittest.main()
