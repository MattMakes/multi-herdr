import json
import resource
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

from script_page import script_source

SCRIPT = script_source("document-reading", "docx-text")
SPACE = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
MATH = "http://schemas.openxmlformats.org/officeDocument/2006/math"
HEAD = f'<w:document xmlns:w="{SPACE}" xmlns:m="{MATH}"><w:body>'
TAIL = "</w:body></w:document>"
MEMORY_LIMIT = 250 * 1024 * 1024


def paragraph(content):
    return f"<w:p><w:r>{content}</w:r></w:p>"


def words(text):
    return paragraph(f"<w:t>{text}</w:t>")


class DocxTextTest(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.outside = Path(holder.name)
        self.folder = self.outside / "work"
        self.folder.mkdir()

    def package(self, body, name="paper.docx", method=zipfile.ZIP_DEFLATED, part="word/document.xml"):
        path = self.folder / name
        with zipfile.ZipFile(path, "w", method) as archive:
            archive.writestr(part, HEAD + body + TAIL)
        return path

    def run_helper(self, *arguments):
        done = subprocess.run(
            [sys.executable, "-I", "-", *arguments],
            input=SCRIPT,
            cwd=self.folder,
            capture_output=True,
            encoding="utf-8",
        )
        self.assertEqual(done.stderr, "")
        return done.returncode, json.loads(done.stdout)

    def read(self, *arguments):
        code, result = self.run_helper(*arguments)
        self.assertEqual((code, result["status"]), (0, "partial"), result)
        return result

    def assert_refused(self, reason, name="paper.docx"):
        code, result = self.run_helper(name)
        self.assertEqual((code, result["status"], result.get("reason")), (1, "failed", reason))
        self.assertNotIn("text", result)
        return result["message"]

    def test_ordinary_manuscript(self):
        site = paragraph("<w:t>Site A</w:t><w:tab/><w:t>Wetland</w:t>")
        self.package(words("Field Notes: Zoë &amp; Partners") + "<w:p/>" * 3 + site)
        before = (self.folder / "paper.docx").read_bytes()
        result = self.read("paper.docx")
        self.assertEqual(result["text"], "Field Notes: Zoë & Partners\n\nSite A\tWetland")
        self.assertFalse(result["truncated"])
        self.assertIn("Partial", result["notice"])
        self.assertEqual((self.folder / "paper.docx").read_bytes(), before)
        self.assertEqual([item.name for item in self.folder.iterdir()], ["paper.docx"])

    def test_character_references(self):
        self.package(words("&lt;&gt;&amp;&quot;&apos; caf&#233; &#x3B2;"))
        self.assertEqual(self.read("paper.docx")["text"], "<>&\"' café β")

    def test_breaks_and_edges(self):
        middle = paragraph("<w:t>one</w:t><w:br/><w:t>two</w:t>")
        self.package("<w:p/><w:p/>" + middle + words("three") + words(" ") + "<w:p/>")
        self.assertEqual(self.read("paper.docx")["text"], "one\ntwo\nthree")

    def test_tab_stop_setting_is_not_text(self):
        setting = "<w:pPr><w:tabs><w:tab/></w:tabs></w:pPr>"
        self.package(f"<w:p>{setting}<w:r><w:t>a</w:t></w:r></w:p>")
        self.assertEqual(self.read("paper.docx")["text"], "a")

    def test_left_out_content(self):
        deleted = "<w:del><w:r><w:delText>old</w:delText><w:tab/></w:r></w:del>"
        equation = "<m:oMath><m:r><m:t>x2</m:t></m:r></m:oMath>"
        symbol = "<w:r><w:sym/></w:r>"
        self.package(f"<w:p><w:r><w:t>a</w:t></w:r>{deleted}{equation}{symbol}</w:p>")
        self.assertEqual(self.read("paper.docx")["text"], "a[equation][symbol]")

    def test_macro_variant(self):
        self.package(words("body"), name="paper.docm")
        self.assertEqual(self.read("paper.docm")["text"], "body")

    def test_long_manuscript(self):
        self.package(words("x" * 350_000))
        result = self.read("paper.docx")
        self.assertEqual((len(result["text"]), result["full_length"]), (200_000, 350_000))
        self.assertTrue(result["truncated"])
        self.assertIn("350000", result["notice"])
        self.assertFalse(self.read("paper.docx", "--max-chars", "350000")["truncated"])

    def test_not_a_package(self):
        (self.folder / "paper.docx").write_text("plain text")
        self.assertIn("no valid Word package", self.assert_refused("not-word-package"))

    def test_missing_and_empty_body(self):
        self.package(words("x"), part="word/other.xml")
        self.assertIn("No text found", self.assert_refused("no-text"))
        self.package("<w:p/>")
        self.assertIn("No text found", self.assert_refused("no-text"))

    def test_other_compression(self):
        for method in (zipfile.ZIP_BZIP2, zipfile.ZIP_LZMA):
            self.package(words("x"), method=method)
            self.assert_refused("unsupported-compression")

    def test_body_under_another_name(self):
        kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
        relations = "http://schemas.openxmlformats.org/package/2006/relationships"
        for target in ("word/document2.xml", "/word/document2.xml"):
            self.package(words("x"), part="word/document2.xml")
            with zipfile.ZipFile(self.folder / "paper.docx", "a") as archive:
                archive.writestr(
                    "_rels/.rels",
                    f'<Relationships xmlns="{relations}"><Relationship Id="r2" Type="urn:x" Target="y"/>'
                    f'<Relationship Id="r1" Type="{kind}" Target="{target}"/></Relationships>',
                )
            self.assertEqual(self.read("paper.docx")["text"], "x")

    def test_damaged_package_index(self):
        for index in ("<broken", '<!DOCTYPE r [<!ENTITY e "x">]><r/>'):
            self.package(words("x"))
            with zipfile.ZipFile(self.folder / "paper.docx", "a") as archive:
                archive.writestr("_rels/.rels", index)
            self.assert_refused("damaged")

    def test_strict_namespace(self):
        with zipfile.ZipFile(self.folder / "paper.docx", "w") as archive:
            strict = HEAD.replace(SPACE, "http://purl.oclc.org/ooxml/wordprocessingml/main")
            archive.writestr("word/document.xml", strict + words("strict") + TAIL)
        self.assertEqual(self.read("paper.docx")["text"], "strict")

    def test_stored_body(self):
        self.package(words("x"), method=zipfile.ZIP_STORED)
        self.assertEqual(self.read("paper.docx")["text"], "x")

    def test_damaged_content(self):
        path = self.package(words("secret"), method=zipfile.ZIP_STORED)
        path.write_bytes(path.read_bytes().replace(b"secret", b"sacred", 1))
        self.assert_refused("damaged")

    def test_cut_off_package(self):
        path = self.package(words("secret"))
        path.write_bytes(path.read_bytes()[:-30])
        self.assert_refused("not-word-package")

    def test_broken_markup(self):
        self.package(words("secret") + "<w:p>")
        self.assert_refused("damaged")

    def test_document_type_is_refused(self):
        with zipfile.ZipFile(self.folder / "paper.docx", "w") as archive:
            entity = '<!DOCTYPE d [<!ENTITY e "boom">]>'
            archive.writestr("word/document.xml", entity + HEAD + words("&e;") + TAIL)
        self.assert_refused("damaged")

    def test_unsupported_type(self):
        self.package(words("x"), name="talk.pptx")
        message = self.assert_refused("unsupported-type", "talk.pptx")
        self.assertIn(".docx", message)
        self.assertIn(".docm", message)

    def test_locations_outside(self):
        target = self.package(words("secret")).rename(self.outside / "target.docx")
        (self.folder / "link.docx").symlink_to(target)
        (self.folder / "dangling.docx").symlink_to(self.outside / "absent.docx")
        (self.folder / "door").symlink_to(self.outside)
        names = ("link.docx", "dangling.docx", "door/target.docx", "../target.docx", str(target))
        for name in names:
            with self.subTest(name=name):
                self.assert_refused("outside-folder", name)

    def test_link_inside_folder(self):
        self.package(words("x"))
        (self.folder / "link.docx").symlink_to("paper.docx")
        self.assertEqual(self.read("link.docx")["text"], "x")

    def test_missing_file(self):
        self.assert_refused("unreadable", "absent.docx")

    def test_oversized_body(self):
        block = b"x" * (16 * 1024 * 1024)
        with zipfile.ZipFile(self.folder / "paper.docx", "w", zipfile.ZIP_DEFLATED, compresslevel=1) as archive:
            with archive.open("word/document.xml", "w", force_zip64=True) as part:
                part.write((HEAD + "<w:p><w:r><w:t>").encode())
                for _ in range(128):
                    part.write(block)
                part.write(("</w:t></w:r></w:p>" + TAIL).encode())
        self.assert_refused("too-large")
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        peak_bytes = peak if sys.platform == "darwin" else peak * 1024
        self.assertLess(peak_bytes, MEMORY_LIMIT)


if __name__ == "__main__":
    unittest.main()
