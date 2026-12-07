use nokyma_json::parse_json_str;
use std::fs;

#[test]
fn test_vscode_and_intellij_plugin_manifests_are_valid() {
    for path in [
        "editors/vscode/package.json",
        "editors/vscode/language-configuration.json",
        "editors/vscode/syntaxes/nokyma.tmLanguage.json",
    ] {
        let raw = fs::read_to_string(path).unwrap_or_else(|e| panic!("missing {}: {}", path, e));
        parse_json_str(&raw).unwrap_or_else(|e| panic!("invalid JSON in {}: {}", path, e));
    }

    let pkg = fs::read_to_string("editors/vscode/package.json").unwrap();
    assert!(pkg.contains("\"nokyma\""));
    assert!(pkg.contains("\".nk\""));
    assert!(pkg.contains("nokyma.testFile"));

    let ext_js = fs::read_to_string("editors/vscode/extension.js").unwrap();
    assert!(ext_js.contains("'lsp'"));

    let plugin_xml =
        fs::read_to_string("editors/intellij/src/main/resources/META-INF/plugin.xml").unwrap();
    assert!(plugin_xml.contains("org.nokymac.intellij.NokymaLspServerFactory"));
    assert!(plugin_xml.contains("*.nk"));

    let kt = fs::read_to_string(
        "editors/intellij/src/main/kotlin/org/nokymac/intellij/NokymaLspServerFactory.kt",
    )
    .unwrap();
    assert!(kt.contains("nokymac"));
    assert!(kt.contains("\"lsp\""));
}
