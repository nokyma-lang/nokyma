"""Validate the editor entry points and LSP registrations without an IDE."""
import json
from pathlib import Path
import subprocess
from xml.etree import ElementTree

vscode = Path("editors/vscode")
manifest = json.loads((vscode / "package.json").read_text())
entry = vscode / manifest["main"]
subprocess.run(["node", "--check", entry], check=True)
assert "vscode-languageclient" in manifest["dependencies"]
assert "'lsp'" in entry.read_text()
language = next(x for x in manifest["contributes"]["languages"] if x["id"] == "nokyma")
assert ".nk" in language["extensions"]
json.loads((vscode / language["configuration"]).read_text())
grammar = next(x for x in manifest["contributes"]["grammars"] if x["language"] == language["id"])
assert json.loads((vscode / grammar["path"]).read_text())["scopeName"] == grammar["scopeName"]

idea = Path("editors/intellij/src/main")
plugin = ElementTree.parse(idea / "resources/META-INF/plugin.xml")
server = plugin.find(".//server")
mapping = plugin.find(".//fileNamePatternMapping")
assert mapping.get("serverId") == server.get("id")
assert mapping.get("languageId") == language["id"] and mapping.get("patterns") == "*.nk"
factory = idea / "kotlin" / (server.get("factoryClass").replace(".", "/") + ".kt")
assert '"lsp"' in factory.read_text()
for editor in ("vscode", "intellij"):
    assert "../LSP.md" in (Path("editors") / editor / "README.md").read_text()
