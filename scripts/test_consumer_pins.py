"""Mutation tests for the candidate, release and publication boundaries."""
import json
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch

from check_consumers import check_fixture, check_tree
from ecosystem import (ARCH, LOCK, adoption, published_checks, verify_candidate,
                       verify_mirror, verify_pin, verify_release, verify_wiki)
from test_doc_snippets import extract_snippets


class ConsumerPins(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.lock = json.loads(LOCK.read_text())
        self.tag = self.lock["published"]
        self.cli = "target/debug/nokymac"

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(exist_ok=True, parents=True)
        path.write_text(text)
        return path

    def test_exact_pins(self):
        docker = f"ARG NOKYMA_VERSION={self.tag}\n"
        for arch, digest in self.lock["sha256"].items():
            docker += f"ARG NOKYMA_SHA256_{arch.upper()}={digest}\n"
        docker += 'RUN echo "$NOKYMA_SHA256  archive" | sha256sum -c -'
        files = {".github/workflows/ci.yml": f'  NOKYMA_VERSION: "{self.tag}"',
                 "Dockerfile": docker, "docs/wiki/Home.md": f"# Compiler `{self.tag}`",
                 "docs/wiki/Inicio-ES.md": f"# Compilador `{self.tag}`"}
        for path, text in files.items():
            self.write(path, text)
        verify_pin(self.root, self.lock, "examples")
        for path, text in files.items():
            with self.subTest(path=path):
                self.write(path, text.replace(self.tag, self.tag + "0") + "\n# " + text.splitlines()[0])
                with self.assertRaises(ValueError):
                    verify_pin(self.root, self.lock, "examples")
                self.write(path, text)
        for digest in self.lock["sha256"].values():
            self.write("Dockerfile", docker.replace(digest, "0" * 64))
            with self.assertRaises(ValueError):
                verify_pin(self.root, self.lock, "examples")

    def test_release_missing_or_wrong_asset(self):
        release = dict(tag_name=self.tag, draft=False, assets=[
            dict(name=f"nokymac-{self.tag}-{triple}-unknown-linux-gnu.tar.gz",
                 digest="sha256:" + self.lock["sha256"][arch]) for arch, triple in ARCH.items()])
        verify_release(self.lock, release)
        release["assets"].pop()
        with self.assertRaises(ValueError):
            verify_release(self.lock, release)

    def test_inaccessible_release(self):
        with patch("ecosystem.api", side_effect=OSError("unavailable")), self.assertRaises(OSError):
            published_checks(self.lock)

    def test_wiki_missing_page_and_failed_publication(self):
        wiki = self.root / "docs/wiki"
        mirror = self.root / "mirror"
        for page in ("Home", "Inicio-ES", "_Sidebar"):
            self.write(f"docs/wiki/{page}.md", f"# `{self.tag}`")
        with self.assertRaises(ValueError):
            verify_mirror(wiki, mirror)
        shutil.copytree(wiki, mirror)
        verify_mirror(wiki, mirror)
        self.write("mirror/Inicio-ES.md", "old")
        with self.assertRaises(ValueError):
            verify_mirror(wiki, mirror)
        self.write("docs/wiki/Home.md", f"# `{self.tag}`\n[broken](Missing)")
        with self.assertRaisesRegex(ValueError, "broken link"):
            verify_wiki(self.root, self.tag)

    def test_candidate_metadata_and_index(self):
        version = json.loads(Path("docs/manifest.json").read_text())["version"]
        with self.assertRaisesRegex(ValueError, "manifest"):
            verify_candidate(Path("."), version + "0", self.lock)
        self.lock["wiki_examples"].pop("JSON-Integers")
        with self.assertRaisesRegex(ValueError, "Wiki examples"):
            verify_candidate(Path("."), version, self.lock)

    def test_stale_snippets_and_wrong_diagnostic(self):
        path = self.write("app.nk", "fn main() -> Int { return 42 }")
        check_fixture(self.cli, path, None)
        with self.assertRaises(ValueError):
            check_fixture(self.cli, path, "NK1001")
        path.write_text('fn main() -> Int { return "wrong" }')
        for expected in [None, "NK1205"]:
            with self.assertRaises(ValueError):
                check_fixture(self.cli, path, expected)
        path = self.write("broken.md", "```nokyma\nfn main() -> Int { return 42 }")
        with self.assertRaises(ValueError):
            extract_snippets(path)

    def test_wrong_checkout(self):
        with patch("check_consumers.run", return_value="0" * 40), self.assertRaisesRegex(ValueError, "wrong commit"):
            check_tree(self.cli, self.root, "examples", self.lock)

    def test_impact_required_for_both(self):
        valid = ("Examples impact: https://github.com/nokyma-lang/nokyma-examples/pull/45\n"
                 "Playground impact: unchanged — No editor behavior changed in this patch.")
        adoption(valid)
        for invalid in [valid.splitlines()[0], "<!--" + valid + "-->", valid.replace("examples/", "other/"),
                        Path(".github/PULL_REQUEST_TEMPLATE.md").read_text()]:
            with self.assertRaises(ValueError):
                adoption(invalid)


if __name__ == "__main__":
    unittest.main()
