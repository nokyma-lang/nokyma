"""Read-only checks for the source candidate, immutable consumers and published artifacts."""
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

from test_doc_snippets import extract_snippets

LOCK = Path("docs/ecosystem.json")
CONSUMERS = ("examples", "playground")
ARCH = {"amd64": "x86_64", "arm64": "aarch64"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify_wiki(root, tag, playground=False):
    wiki = root / "docs/wiki"
    for page in ("Home", "Inicio-ES"):
        path = wiki / f"{page}.md"
        lines = path.read_text().splitlines()
        header = lines[0]
        if playground:
            version = tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"]
            require(f"`v{version}`" in header, f"{path}: wrong Playground package")
            header = next(line for line in lines if "Nokyma (`v" in line)
        require(re.findall(r"`(v\d[^\x60]*)`", header) == [tag], f"{path}: expected {tag}")
    for path in wiki.glob("*.md"):
        require(not path.is_symlink(), f"{path}: symlink")
        for text in path.read_text().split("```")[::2]:
            for link in re.findall(r"\]\(([^)#\s]+)", text):
                if link.startswith(("https://", "http://", "mailto:")):
                    continue
                require((wiki / link).exists() or (wiki / (link + ".md")).is_file(),
                        f"{path}: broken link {link}")


def verify_mirror(source, mirror):
    def pages(directory):
        files = {f.name: f.read_bytes() for f in directory.glob("*.md") if not f.is_symlink()}
        require({"Home.md", "Inicio-ES.md", "_Sidebar.md"} <= files.keys(),
                f"Unavailable or incomplete Wiki at {directory}")
        return files
    expected, actual = pages(source), pages(mirror)
    changed = sorted(k for k in expected.keys() | actual.keys() if expected.get(k) != actual.get(k))
    require(not changed, f"Wiki drift: {changed}")
    print(f"Verified {len(expected)} published Wiki pages")


def verify_index(root, candidate, published):
    index = (root / "llms.txt").read_text()
    expected = f"Compiler source `{candidate}` · Published consumer compiler `{published}`"
    require([line for line in index.splitlines() if line.startswith("Compiler source ")] == [expected],
            "llms.txt compiler versions missing or stale")
    for link in re.findall(r"`((?:docs|std|evals)/[^`]+)`", index):
        require((root / link).exists(), f"llms.txt: broken link {link}")
    for slug in ("Home", "Inicio-ES", "_Sidebar"):
        page = (root / f"docs/wiki/{slug}.md").read_text()
        for name in ("JSON-Integers", "Atomic-Fixes", "Target-Reports", "Backend-Benchmarks",
                     "Ecosystem-Checks", "Failure-Reports", "Minimal-Context", "Resource-Budgets"):
            require(f"]({name})" in page and f"`docs/wiki/{name}.md`" in index,
                    f"Missing {name} in {slug} or llms.txt")


def verify_candidate(root, version, lock):
    tag = "v" + version
    manifest = json.loads((root / "docs/manifest.json").read_text())
    require((manifest["version"], manifest["version_tag"]) == (version, tag), "Compiler manifest drift")
    require(json.loads((root / "docs/api/openapi.json").read_text())["info"]["version"] == version,
            "API version drift")
    cargo = tomllib.loads((root / "Cargo.toml").read_text())
    require(cargo["workspace"]["package"]["version"] == version, "Cargo version drift")
    packages = tomllib.loads((root / "Cargo.lock").read_text())["package"]
    for member in cargo["workspace"]["members"]:
        pkg = tomllib.loads((root / member / "Cargo.toml").read_text())["package"]
        require(pkg["version"] == {"workspace": True} and
                [p["version"] for p in packages if p["name"] == pkg["name"] and "source" not in p] == [version],
                f"{member}: package or lock version drift")
    verify_wiki(root, tag)
    verify_index(root, tag, lock["published"])
    modes = {p.stem: [mode for _, mode, _ in extract_snippets(p)]
             for p in (root / "docs/wiki").glob("*.md")}
    expected = {page: ["compile-fail" if x.startswith("NK") else x for x in codes]
                for page, codes in lock["wiki_examples"].items()}
    require(expected and {k: v for k, v in modes.items() if v} == expected,
            "Wiki examples changed or missing. Review docs/ecosystem.json")


def verify_pin(root, lock, name):
    tag = lock["published"]
    workflow = (root / ".github/workflows/ci.yml").read_text()
    require(re.findall(r"^\s*NOKYMA_VERSION:\s*(.*)$", workflow, re.M) == [f'"{tag}"'],
            f"{root}: incorrect CI release")
    docker = (root / "Dockerfile").read_text()
    for key, value in {"VERSION": tag, **{f"SHA256_{a.upper()}": lock["sha256"][a] for a in ARCH}}.items():
        require(re.findall(rf"^\s*ARG\s+NOKYMA_{key}=(.*)$", docker, re.M | re.I) == [value],
                f"{root}: incorrect Docker {key}")
    require(any("sha256sum -c -" in line and "$" in line and "NOKYMA_SHA256" in line
                for line in docker.splitlines() if not line.lstrip().startswith("#")), "Missing archive verification")
    verify_wiki(root, tag, name == "playground")


def verify_release(lock, release):
    tag = lock["published"]
    require(release["tag_name"] == tag and release["draft"] is False, f"Unpublished release {tag}")
    for arch, triple in ARCH.items():
        name = f"nokymac-{tag}-{triple}-unknown-linux-gnu.tar.gz"
        digest = lock["sha256"][arch]
        require(re.fullmatch("[a-f0-9]{64}", digest) and
                [a["digest"] for a in release["assets"] if a["name"] == name] == ["sha256:" + digest],
                f"Missing or mismatched release digest for {name}")


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", "repos/nokyma-lang/" + path], timeout=45))


def published_checks(lock):
    tag = lock["published"]
    require(re.fullmatch(r"v\d+\.\d+\.\d+(?:-[\w.-]+)?", tag), "Invalid release tag")
    verify_release(lock, api(f"nokyma/releases/tags/{tag}"))
    for name in CONSUMERS:
        pin = lock["consumers"][name]
        sha = pin["commit"]
        require(re.fullmatch("[0-9a-f]{40}", sha) and type(pin["pr"]) is int, "Invalid consumer pin")
        repo = "nokyma-" + name
        pr = api(f"{repo}/pulls/{pin['pr']}")
        require(pr["merged"] and pr["merge_commit_sha"] == sha and pr["base"]["ref"] == "main",
                f"{repo}: pin must match the merged adoption PR")
        checks = api(f"{repo}/commits/{sha}/check-runs?per_page=100")["check_runs"]
        for arch in ARCH:
            runs = [r for r in checks if r["name"].endswith(f"(linux/{arch})")
                    and r["app"]["slug"] == "github-actions"]
            require(runs and all(r["conclusion"] == "success" for r in runs),
                    f"{repo}: missing green {arch} checks at {sha}")
        print(f"Verified {repo}#{pin['pr']} at {sha}")


def adoption(body):
    body = re.sub(r"<!--.*?-->", "", body, flags=re.S)
    for name in CONSUMERS:
        matches = re.findall(rf"^{name} impact: (.+)$", body, re.I | re.M)
        require(len(matches) == 1, f"Provide one {name} impact line")
        value = matches[0].strip()
        require(re.fullmatch(rf"https://github.com/nokyma-lang/nokyma-{name}/pull/[1-9]\d*", value)
                or (value.startswith("unchanged — ") and len(value[12:].split()) >= 5),
                f"{name}: link an adoption PR or explain why unchanged")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["published"]:
            published_checks(json.loads(LOCK.read_text()))
        case ["mirror", source, mirror]:
            verify_mirror(Path(source), Path(mirror))
        case ["adoption", event]:
            adoption(json.loads(Path(event).read_text())["pull_request"]["body"] or "")
        case _:
            raise SystemExit("Expected published, mirror SOURCE MIRROR or adoption EVENT")
