# Script: fetch_file.py

Downloads listed files and checks them, without opening or executing them.
Use it inside a `fetch` container for datasets and for packages that exist
only as source. `pip download` is not suitable for a source package, because
it executes the package's build code to read the metadata. Save the first
block as `fetch_file.py` in the `scripts/` folder of the experiment, and the
second as `test_fetch_file.py` beside it.

```text
python /scripts/fetch_file.py /lock/files.txt /downloads
```

Each line of `files.txt` has 3 fields: the `https` address, the SHA-256 value
and the file name to save. A dataset with no published checksum gets `-` as
its value. The script then prints the value it computed, and you put that in
`files.txt` for later fetches. A source package always needs a real value.

The script deletes a file that does not match and exits 1.

```python
import hashlib
import os
import re
import sys
import urllib.request

LINE = re.compile(r"(https://\S+)\s+([0-9a-f]{64}|-)\s+([A-Za-z0-9][A-Za-z0-9._-]*)")


def parse(text):
    entries = []
    for line in text.splitlines():
        if line.strip():
            match = LINE.fullmatch(line.strip())
            if not match:
                raise ValueError(f"bad line: {line}")
            entries.append(match.groups())
    return entries


def fetch(url, expected, target, opener=urllib.request.urlopen):
    digest = hashlib.sha256()
    with opener(url) as response, open(target, "xb") as handle:
        if not response.geturl().startswith("https://"):
            os.unlink(target)
            return "left https", False
        while chunk := response.read(1024 * 1024):
            digest.update(chunk)
            handle.write(chunk)
    actual = digest.hexdigest()
    if expected == "-":
        return f"not verified, sha256 {actual}", True
    if actual != expected:
        os.unlink(target)
        return f"checksum mismatch, deleted, got {actual}", False
    return "verified", True


def main(argv):
    with open(argv[1], encoding="utf-8") as handle:
        entries = parse(handle.read())
    good = True
    for url, expected, name in entries:
        message, ok = fetch(url, expected, os.path.join(argv[2], name))
        print(f"{name}: {message}")
        good = good and ok
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
```

```python
import hashlib
import io
import os
import tempfile
import unittest

import fetch_file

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
```
