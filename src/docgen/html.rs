use super::openapi::RestEndpointDoc;
use super::stdlib_doc::StdlibCategory;
use crate::mcp::introspect::ModuleManifest;

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn slugify(prefix: &str, idx: usize) -> String {
    format!("{}-{}", prefix, idx)
}

pub fn render_portal_html(
    manifests: &[ModuleManifest],
    endpoints: &[RestEndpointDoc],
    categories: &[StdlibCategory],
) -> String {
    let total_primitives: usize = categories.iter().map(|c| c.functions.len()).sum();
    let version = env!("CARGO_PKG_VERSION");

    let mut html = String::with_capacity(65536);
    html.push_str(&format!(
        r##"<!DOCTYPE html>
<html lang="en" data-theme="dark">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Nokyma v{version} — API Docs &amp; LLM-Native Contract Portal</title>
  <link rel="icon" href="logo.jpeg" />
  <style>
    :root {{
      --bg: #111318;
      --sidebar: #161922;
      --panel: #1b1f2b;
      --panel-hover: #242938;
      --code-bg: #0c0e14;
      --text: #f3f5fa;
      --muted: #b6bece;
      --accent: #ff6b72;
      --accent-soft: rgba(255, 107, 114, 0.16);
      --ok: #5eead4;
      --ok-soft: rgba(94, 234, 212, 0.14);
      --warn: #fcd34d;
      --warn-soft: rgba(252, 211, 77, 0.16);
      --info: #93c5fd;
      --info-soft: rgba(147, 197, 253, 0.16);
      --border: #2e3446;
      --topbar-h: 58px;
      --sidebar-w: 296px;
    }}
    [data-theme="light"] {{
      --bg: #f8f9fc;
      --sidebar: #ffffff;
      --panel: #ffffff;
      --panel-hover: #f1f4f9;
      --code-bg: #f3f5f9;
      --text: #111827;
      --muted: #475569;
      --accent: #b91c25;
      --accent-soft: rgba(185, 28, 37, 0.10);
      --ok: #0f766e;
      --ok-soft: rgba(15, 118, 110, 0.12);
      --warn: #92400e;
      --warn-soft: rgba(146, 64, 14, 0.12);
      --info: #1d4ed8;
      --info-soft: rgba(29, 78, 216, 0.12);
      --border: #d5dce8;
    }}
    * {{ box-sizing: border-box; }}
    html, body {{ margin: 0; padding: 0; height: 100%; }}
    body {{
      font-family: ui-sans-serif, system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
      background: var(--bg);
      color: var(--text);
      line-height: 1.55;
    }}
    a {{ color: var(--info); text-decoration: none; }}
    a:hover {{ text-decoration: underline; }}

    /* Top Bar */
    .topbar {{
      position: fixed;
      top: 0; left: 0; right: 0;
      height: var(--topbar-h);
      background: var(--sidebar);
      border-bottom: 1px solid var(--border);
      display: flex;
      align-items: center;
      gap: 0.85rem;
      padding: 0 1rem;
      z-index: 40;
    }}
    .brand {{
      display: flex;
      align-items: center;
      gap: 0.65rem;
      min-width: 210px;
      cursor: pointer;
      text-decoration: none;
      color: var(--text);
    }}
    .brand img {{
      width: 34px;
      height: 34px;
      border-radius: 7px;
      object-fit: cover;
      border: 1px solid var(--border);
    }}
    .brand-title {{ font-weight: 800; font-size: 1.02rem; letter-spacing: -0.02em; line-height: 1.1; }}
    .brand-sub {{ font-size: 0.68rem; color: var(--muted); letter-spacing: 0.08em; text-transform: uppercase; }}
    .ver-pill {{
      font-size: 0.72rem;
      font-weight: 700;
      padding: 0.14rem 0.5rem;
      border-radius: 999px;
      background: var(--accent-soft);
      color: var(--accent);
      border: 1px solid rgba(217, 35, 46, 0.35);
    }}
    .search-wrap {{
      flex: 1;
      max-width: 520px;
      position: relative;
    }}
    .search-input {{
      width: 100%;
      padding: 0.45rem 3.4rem 0.45rem 0.85rem;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--bg);
      color: var(--text);
      font-size: 0.88rem;
      outline: none;
    }}
    .search-input:focus {{ border-color: var(--accent); }}
    .kbd-hint {{
      position: absolute;
      right: 0.55rem;
      top: 50%;
      transform: translateY(-50%);
      font-size: 0.72rem;
      color: var(--muted);
      border: 1px solid var(--border);
      border-radius: 4px;
      padding: 0.05rem 0.35rem;
      pointer-events: none;
    }}
    .topbar-actions {{
      margin-left: auto;
      display: flex;
      align-items: center;
      gap: 0.5rem;
    }}
    .icon-btn {{
      background: var(--panel);
      border: 1px solid var(--border);
      color: var(--text);
      border-radius: 7px;
      padding: 0.38rem 0.7rem;
      font-size: 0.8rem;
      font-weight: 600;
      cursor: pointer;
      text-decoration: none;
      white-space: nowrap;
    }}
    .icon-btn:hover {{ border-color: var(--accent); text-decoration: none; }}
    .menu-toggle {{ display: none; }}

    /* App Shell */
    .shell {{
      display: flex;
      padding-top: var(--topbar-h);
      min-height: 100vh;
    }}

    /* Left Sidebar */
    .sidebar {{
      position: fixed;
      top: var(--topbar-h);
      bottom: 0;
      left: 0;
      width: var(--sidebar-w);
      background: var(--sidebar);
      border-right: 1px solid var(--border);
      overflow-y: auto;
      padding: 0.85rem 0.65rem 2rem;
      z-index: 30;
    }}
    .nav-group {{ margin-bottom: 0.9rem; }}
    .nav-group-hdr {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 0.35rem 0.55rem;
      font-size: 0.73rem;
      font-weight: 800;
      text-transform: uppercase;
      letter-spacing: 0.06em;
      color: var(--muted);
      cursor: pointer;
      user-select: none;
      border-radius: 6px;
    }}
    .nav-group-hdr:hover {{ background: var(--panel-hover); color: var(--text); }}
    .nav-group.collapsed .nav-items {{ display: none; }}
    .nav-item {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 0.4rem;
      width: 100%;
      text-align: left;
      background: transparent;
      border: 0;
      color: var(--text);
      padding: 0.42rem 0.65rem;
      border-radius: 6px;
      font-size: 0.84rem;
      cursor: pointer;
      margin: 1px 0;
    }}
    .nav-item:hover {{ background: var(--panel-hover); }}
    .nav-item.active {{
      background: var(--accent-soft);
      color: var(--accent);
      font-weight: 700;
    }}
    .nav-item .label {{
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }}
    .count-pill {{
      font-size: 0.71rem;
      padding: 0.05rem 0.45rem;
      border-radius: 999px;
      background: var(--panel);
      border: 1px solid var(--border);
      color: var(--muted);
      flex-shrink: 0;
    }}
    .nav-ext {{
      display: block;
      padding: 0.36rem 0.65rem;
      font-size: 0.82rem;
      color: var(--muted);
      border-radius: 6px;
    }}
    .nav-ext:hover {{ background: var(--panel-hover); color: var(--text); text-decoration: none; }}

    /* Main Content */
    .main {{
      margin-left: var(--sidebar-w);
      flex: 1;
      padding: 1.75rem 2.2rem 3.5rem;
      max-width: 1080px;
    }}
    .view-pane {{ display: none; }}
    .view-pane.active {{ display: block; }}

    .hero {{
      display: flex;
      align-items: center;
      gap: 1.25rem;
      padding: 1.4rem 1.5rem;
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 12px;
      margin-bottom: 1.25rem;
    }}
    .hero img {{
      width: 86px;
      height: 86px;
      border-radius: 14px;
      border: 1px solid var(--border);
      flex-shrink: 0;
    }}
    .hero h1 {{ margin: 0 0 0.35rem; font-size: 1.6rem; letter-spacing: -0.02em; }}
    .hero p {{ margin: 0; color: var(--muted); font-size: 0.92rem; }}

    .stats {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
      gap: 0.85rem;
      margin-bottom: 1.35rem;
    }}
    .stat-card {{
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 0.95rem 1.1rem;
      cursor: pointer;
      transition: border-color 0.15s;
    }}
    .stat-card:hover {{ border-color: var(--accent); }}
    .stat-num {{ font-size: 1.6rem; font-weight: 800; color: var(--accent); }}
    .stat-label {{ font-size: 0.82rem; color: var(--muted); }}

    .section-hdr {{
      margin-bottom: 1.15rem;
      padding-bottom: 0.65rem;
      border-bottom: 1px solid var(--border);
    }}
    .section-hdr h2 {{ margin: 0 0 0.25rem; font-size: 1.45rem; letter-spacing: -0.02em; }}
    .section-hdr p {{ margin: 0; color: var(--muted); font-size: 0.9rem; }}

    .card {{
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 1rem 1.15rem;
      margin-bottom: 0.85rem;
    }}
    .fn-card {{
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 0.9rem 1.1rem;
      margin-bottom: 0.75rem;
    }}
    .fn-sig-row {{
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      gap: 0.6rem;
    }}
    .fn-sig {{
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.88rem;
      font-weight: 700;
      color: var(--ok);
      word-break: break-word;
    }}
    .copy-btn {{
      background: var(--bg);
      border: 1px solid var(--border);
      color: var(--muted);
      border-radius: 5px;
      padding: 0.18rem 0.5rem;
      font-size: 0.72rem;
      cursor: pointer;
      flex-shrink: 0;
    }}
    .copy-btn:hover {{ color: var(--text); border-color: var(--accent); }}
    .fn-desc {{ margin: 0.4rem 0 0.2rem; font-size: 0.88rem; }}
    .fn-note {{ font-size: 0.8rem; color: var(--muted); }}

    .badge {{
      display: inline-block;
      padding: 0.15rem 0.55rem;
      border-radius: 999px;
      font-size: 0.73rem;
      font-weight: 700;
      margin-right: 0.35rem;
    }}
    .badge-pure {{ background: var(--ok-soft); color: var(--ok); }}
    .badge-cap {{ background: var(--warn-soft); color: var(--warn); }}
    .badge-method {{ background: var(--info-soft); color: var(--info); font-family: monospace; }}

    code, pre {{
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.84rem;
    }}
    pre {{
      background: var(--code-bg);
      border: 1px solid var(--border);
      border-radius: 7px;
      padding: 0.75rem 0.9rem;
      overflow-x: auto;
      margin: 0.55rem 0 0;
    }}
    details summary {{
      cursor: pointer;
      color: var(--accent);
      font-size: 0.81rem;
      font-weight: 600;
      margin-top: 0.45rem;
    }}
    .quick-grid {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(230px, 1fr));
      gap: 0.75rem;
    }}
    .quick-card {{
      display: block;
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 9px;
      padding: 0.85rem 1rem;
      color: var(--text);
      text-decoration: none;
    }}
    .quick-card:hover {{ border-color: var(--accent); text-decoration: none; }}
    .quick-card strong {{ display: block; color: var(--accent); font-size: 0.9rem; margin-bottom: 0.2rem; }}
    .quick-card span {{ font-size: 0.8rem; color: var(--muted); }}

    @media (max-width: 860px) {{
      .menu-toggle {{ display: inline-block; }}
      .sidebar {{ transform: translateX(-100%); transition: transform 0.2s; }}
      .sidebar.open {{ transform: translateX(0); }}
      .main {{ margin-left: 0; padding: 1.2rem 1rem 3rem; }}
      .brand {{ min-width: auto; }}
      .brand-sub {{ display: none; }}
    }}
  </style>
</head>
<body>
<header class="topbar">
  <button class="icon-btn menu-toggle" id="menuToggle" aria-label="Menu">☰</button>
  <a class="brand" href="#overview" onclick="showView('overview');return false;">
    <img src="logo.jpeg" alt="Nokyma Logo" />
    <div>
      <div class="brand-title">Nokyma</div>
      <div class="brand-sub">The LLM-Native Language</div>
    </div>
  </a>
  <select id="versionSelect" class="ver-pill" aria-label="Documentation Version" title="Switch documentation version">
    <option value="v{version}" selected>v{version}</option>
  </select>
  <div class="search-wrap">
    <input id="globalSearch" class="search-input" type="search" placeholder="Search primitives, modules, REST endpoints, capabilities..." autocomplete="off" />
    <span class="kbd-hint">Ctrl+K</span>
  </div>
  <div class="topbar-actions">
    <select id="langSelect" class="icon-btn" aria-label="Documentation Language">
      <option value="en">EN</option>
      <option value="es">ES</option>
    </select>
    <button class="icon-btn" id="themeToggle" title="Toggle light/dark theme">☀ / ☾</button>
    <a class="icon-btn" href="rustdoc/nokymac/index.html">Rustdoc</a>
    <a class="icon-btn" href="https://github.com/nokyma-lang/nokyma" target="_blank" rel="noopener">GitHub</a>
  </div>
</header>

<div class="shell">
  <aside class="sidebar" id="sidebar">
    <div class="nav-group">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span data-i18n="navStart">Getting Started</span><span>▾</span></div>
      <div class="nav-items">
        <button class="nav-item active" data-view="overview" onclick="showView('overview')"><span class="label" data-i18n="navOverview">Overview &amp; Artifacts</span></button>
{rest_nav}      </div>
    </div>

    <div class="nav-group">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span data-i18n="navGuide">Language Guide (Basics)</span><span>▾</span></div>
      <div class="nav-items">
        <button class="nav-item" data-view="guide-basics" onclick="showView('guide-basics')"><span class="label" data-i18n="gBasics">1. Types &amp; Variables</span></button>
        <button class="nav-item" data-view="guide-control" onclick="showView('guide-control')"><span class="label" data-i18n="gControl">2. Control Flow (if / while)</span></button>
        <button class="nav-item" data-view="guide-functions" onclick="showView('guide-functions')"><span class="label" data-i18n="gFn">3. Functions, Pipelines &amp; Contracts</span></button>
        <button class="nav-item" data-view="guide-types" onclick="showView('guide-types')"><span class="label" data-i18n="gTypes">4. Structs, ADTs &amp; match</span></button>
        <button class="nav-item" data-view="guide-linearity" onclick="showView('guide-linearity')"><span class="label" data-i18n="gLin">5. Interfaces, Perceus &amp; Caps</span></button>
        <button class="nav-item" data-view="guide-testing" onclick="showView('guide-testing')"><span class="label" data-i18n="gTest">6. Native Tests &amp; Tooling</span></button>
        <button class="nav-item" data-view="guide-errors" onclick="showView('guide-errors')"><span class="label" data-i18n="gErrors">7. Error Handling (Don't Panic)</span></button>
        <button class="nav-item" data-view="guide-validation" onclick="showView('guide-validation')"><span class="label" data-i18n="gVal">8. Declarative Validation (i18n)</span></button>
        <button class="nav-item" data-view="guide-auth" onclick="showView('guide-auth')"><span class="label" data-i18n="gAuth">9. Auth, RBAC &amp; Stateless Lifecycle</span></button>
        <button class="nav-item" data-view="guide-concurrency" onclick="showView('guide-concurrency')"><span class="label" data-i18n="gConc">10. Multithreading &amp; Backpressure</span></button>
      </div>
    </div>
"##,
        version = version,
        rest_nav = if endpoints.is_empty() {
            String::new()
        } else {
            format!(
                "        <button class=\"nav-item\" data-view=\"rest-api\" onclick=\"showView('rest-api')\"><span class=\"label\">REST OpenAPI 3.1</span><span class=\"count-pill\">{}</span></button>\n",
                endpoints.len()
            )
        }
    ));

    // Group stdlib categories into 6 Functional Domain nav groups
    let mut current_domain: Option<&str> = None;
    for (idx, cat) in categories.iter().enumerate() {
        if current_domain != Some(cat.domain) {
            if current_domain.is_some() {
                html.push_str("      </div>\n    </div>\n");
            }
            let dom_total: usize = categories
                .iter()
                .filter(|c| c.domain == cat.domain)
                .map(|c| c.functions.len())
                .sum();
            html.push_str(&format!(
                "    <div class=\"nav-group\">\n      <div class=\"nav-group-hdr\" onclick=\"this.parentElement.classList.toggle('collapsed')\"><span>{} ({})</span><span>▾</span></div>\n      <div class=\"nav-items\">\n",
                esc_html(cat.domain),
                dom_total
            ));
            current_domain = Some(cat.domain);
        }
        let id = slugify("cat", idx);
        html.push_str(&format!(
            "        <button class=\"nav-item\" data-view=\"{id}\" onclick=\"showView('{id}')\"><span class=\"label\" title=\"{title}\">{title}</span><span class=\"count-pill\">{cnt}</span></button>\n",
            id = id,
            title = esc_html(cat.title),
            cnt = cat.functions.len()
        ));
    }
    if current_domain.is_some() {
        html.push_str("      </div>\n    </div>\n");
    }

    html.push_str(&format!(
        r##"    <div class="nav-group collapsed">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span>Modules &amp; Contracts ({mod_count})</span><span>▾</span></div>
      <div class="nav-items">
"##,
        mod_count = manifests.len()
    ));

    for (idx, m) in manifests.iter().enumerate() {
        let id = slugify("mod", idx);
        let short_name = m
            .file
            .strip_prefix("std/")
            .or_else(|| m.file.strip_prefix("tests/fixtures/"))
            .unwrap_or(&m.file);
        html.push_str(&format!(
            "        <button class=\"nav-item\" data-view=\"{id}\" onclick=\"showView('{id}')\"><span class=\"label\" title=\"{full}\">{short}</span></button>\n",
            id = id,
            full = esc_html(&m.file),
            short = esc_html(short_name)
        ));
    }

    html.push_str(
        r##"      </div>
    </div>

    <div class="nav-group">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span>AI &amp; Machine Artifacts</span><span>▾</span></div>
      <div class="nav-items">
        <a class="nav-ext" href="openapi.json">openapi.json (OpenAPI 3.1)</a>
        <a class="nav-ext" href="llms.txt">llms.txt (Agent Index)</a>
        <a class="nav-ext" href="llms-full.txt">llms-full.txt (Full Context)</a>
        <a class="nav-ext" href="llm_training_examples.jsonl">llm_training_examples.jsonl</a>
        <a class="nav-ext" href="stdlib_reference.md">stdlib_reference.md</a>
        <a class="nav-ext" href="modules_reference.md">modules_reference.md</a>
        <a class="nav-ext" href="rustdoc/nokymac/index.html">Compiler Rustdoc (Internal)</a>
      </div>
    </div>
  </aside>

  <main class="main">
"##,
    );

    // 1. Overview Pane
    html.push_str(&format!(
        r##"    <section id="view-overview" class="view-pane active">
      <div class="hero">
        <img src="logo.jpeg" alt="Nokyma Logo" />
        <div>
          <h1>Nokyma (<code>nokymac</code> v{version} Technical Preview) — API &amp; Contract Reference</h1>
          <p><strong>Pre-Audit Technical Preview</strong> — Auto-generated from the AST, Perceus linear type-checker, and stdlib catalog. Contracts (<code>requires</code>/<code>ensures</code>/<code>where</code>) are checked at runtime; linear ownership (<code>unique</code>) and capability types are checked at compile time. Press <code>Ctrl+K</code> to search {prim_count} primitives, {mod_count} modules, and {ep_count} OpenAPI 3.1 endpoints.</p>
        </div>
      </div>

      <div class="stats">
        <div class="stat-card" onclick="showView('cat-0')"><div class="stat-num">{prim_count}</div><div class="stat-label">Stdlib Primitives ({cat_count} categories)</div></div>
        <div class="stat-card" onclick="showView('mod-0')"><div class="stat-num">{mod_count}</div><div class="stat-label">Audited .nk Modules</div></div>
        <div class="stat-card" onclick="showView('rest-api')"><div class="stat-num">{ep_count}</div><div class="stat-label">REST OpenAPI 3.1 Endpoints</div></div>
        <div class="stat-card" onclick="window.location.href='rustdoc/nokymac/index.html'"><div class="stat-num">12</div><div class="stat-label">Core Workspace Crates (Rustdoc)</div></div>
      </div>

      <div class="section-hdr">
        <h2>Downloads &amp; LLM-Ready Artifacts</h2>
        <p>Machine-readable specs and compiler-verified training corpora generated deterministically by <code>nokymac doc</code>.</p>
      </div>
      <div class="quick-grid">
        <a class="quick-card" href="#guide-basics" onclick="showView('guide-basics');return false;"><strong>Language Guide (Basics)</strong><span>Learn Int, Float, String, if/while, functions, structs, ADTs, match, Perceus &amp; tests.</span></a>
        <a class="quick-card" href="llms-full.txt"><strong>llms-full.txt</strong><span>Single-file context with grammar, Perceus rules &amp; all verified examples.</span></a>
        <a class="quick-card" href="llm_training_examples.jsonl"><strong>llm_training_examples.jsonl</strong><span>Compiler-verified JSONL dataset for SFT and RAG pipelines.</span></a>
        <a class="quick-card" href="openapi.json"><strong>openapi.json</strong><span>OpenAPI 3.1.0 specification with static schemas extracted from structs.</span></a>
        <a class="quick-card" href="rustdoc/nokymac/index.html"><strong>Compiler Rustdoc</strong><span>Internal Rust API documentation for nokymac and all 11 stdlib crates.</span></a>
        <a class="quick-card" href="https://github.com/nokyma-lang/nokyma-playground" target="_blank" rel="noopener"><strong>Nokyma Web Playground</strong><span>8-language interactive browser lab with capability sandbox &amp; PetShop Live.</span></a>
      </div>
    </section>
"##,
        version = version,
        prim_count = total_primitives,
        cat_count = categories.len(),
        mod_count = manifests.len(),
        ep_count = endpoints.len(),
    ));

    html.push_str(
        r##"
    <section id="view-guide-basics" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gBasicsTitle">1. Basic Data Types &amp; Variables</h2>
        <p data-i18n="gBasicsDesc">Nokyma uses immutable bindings by default (<code>let</code>), explicit mutability (<code>let mut</code>), no semicolons, and strict static typing (<code>Int</code>, <code>Float</code>, <code>String</code>, <code>Bool</code>, <code>Unit</code>, <code>List[T]</code>).</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Types and Variables">
        <pre>fn main() -> Int {
    let count: Int = 42
    let ratio: Float = 3.14
    let greeting: String = "Hello, Nokyma"
    let active: Bool = true

    // Mutable bindings require `mut`
    let mut total = count
    total = total + 8

    // Typed lists &amp; indexing
    let scores: List[Int] = [10, 20, 30]
    let first = scores[0]

    // Explicit scalar discard (`_` is forbidden on `unique` linear resources)
    let _ = to_string(ratio)
    print(greeting)
    return total + first
}</pre>
      </div>
    </section>

    <section id="view-guide-control" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gControlTitle">2. Control Flow (if / else, while, break, continue)</h2>
        <p data-i18n="gControlDesc">Boolean conditions use <code>and</code>, <code>or</code>, <code>not</code> and structured <code>if</code> / <code>while</code> blocks.</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Control Flow if while">
        <pre>fn classify(n: Int) -> String {
    if n &lt; 0 {
        return "negative"
    } else {
        if n == 0 {
            return "zero"
        }
    }
    return "positive"
}

fn sum_even_up_to(limit: Int) -> Int {
    let mut i = 0
    let mut acc = 0
    while i &lt;= limit {
        i = i + 1
        if i % 2 != 0 {
            continue
        }
        if i &gt; limit {
            break
        }
        acc = acc + i
    }
    return acc
}</pre>
      </div>
    </section>

    <section id="view-guide-functions" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gFnTitle">3. Functions, Pipelines (|&gt;) &amp; Contracts</h2>
        <p data-i18n="gFnDesc">Functions declare explicit parameter and return types, optional <code>requires</code>/<code>ensures</code> contracts, refined <code>where</code> types, and left-to-right <code>|&gt;</code> pipelines.</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Functions Pipelines Contracts">
        <pre>type Positive = Int where value &gt; 0

/// Applies a percentage discount while guaranteeing a positive total.
fn apply_discount(price: Positive, pct: Int) -> Int
    requires pct &gt;= 0 and pct &lt;= 50
    ensures result &gt; 0
{
    return price - (price * pct / 100)
}

fn double(x: Int) -> Int {
    return x * 2
}

fn main() -> Int {
    return 100 |&gt; apply_discount(20) |&gt; double
}</pre>
      </div>
    </section>

    <section id="view-guide-types" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gTypesTitle">4. Structs, Sum Types (ADTs) &amp; Exhaustive match</h2>
        <p data-i18n="gTypesDesc">Model domain states with named <code>struct</code> records and algebraic sum types checked for exhaustiveness at compile time.</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Structs ADTs match">
        <pre>struct Pet {
    id: String,
    name: String,
    price_cents: Int
}

type PaymentStatus = Pending | Paid(Int) | Failed(String)

fn describe(status: PaymentStatus) -> String {
    return match status {
        PaymentStatus::Pending =&gt; "awaiting payment",
        PaymentStatus::Paid(cents) =&gt; "paid " + to_string(cents) + " cents",
        PaymentStatus::Failed(reason) =&gt; "failed: " + reason
    }
}</pre>
      </div>
    </section>

    <section id="view-guide-linearity" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gLinTitle">5. Interfaces, Perceus Linear Memory &amp; Capabilities</h2>
        <p data-i18n="gLinDesc">Zero garbage collector and zero ambient authority: <code>unique</code> resources trigger deterministic RAII cleanup on early <code>return</code> (automatic PostgreSQL <code>ROLLBACK</code>, HTTP 500, or Queue requeue).</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Interfaces Perceus unique Capabilities">
        <pre>interface Pricing {
    fn quote(base: Int) -> Int
        requires base &gt; 0
        ensures result &gt;= base
}

struct StandardPricing {}

impl Pricing for StandardPricing {
    fn quote(base: Int) -> Int {
        return base + (base / 10)
    }
}

// Capabilities must be passed explicitly (no global hidden I/O)
fn read_config(fs: FsCap) -> String {
    return fs_read_text(fs, "default.json")
}</pre>
      </div>
    </section>

    <section id="view-guide-testing" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gTestTitle">6. First-Class Native Tests &amp; CLI Tooling</h2>
        <p data-i18n="gTestDesc">Write isolated <code>test "name" { ... }</code> blocks directly in <code>.nk</code> files and run them with <code>nokymac test</code>, format canonically with <code>nokymac fmt</code>, or connect your editor via <code>nokymac lsp</code>.</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Native Tests fmt lsp">
        <pre>test "exact ISO 4217 money &amp; deterministic clock" {
    let clk = clock_fixed(1770000000000)
    let iso = i18n_format_iso8601(clock_now_ms(clk), "UTC")
    assert(iso != "", "ISO timestamp must be non-empty")

    let eur = money_from_minor(1999, "EUR")
    assert(money_format("en-US", eur, "symbol") == "€19.99", "exact EUR")
}

// CLI commands:
// nokymac fmt --check .
// nokymac test --json --junit report.xml std
// nokymac lsp</pre>
      </div>
    </section>

    <section id="view-guide-errors" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gErrorsTitle">7. Error Handling — Coming from Java / TS / Python? Don't Panic</h2>
        <p data-i18n="gErrorsDesc">Nokyma intentionally omits <code>try/catch/throw</code>. Every recoverable error is an explicit value checked by the compiler, resource cleanup is automatic via Perceus <code>unique</code>, and <code>?</code> + <code>err_context</code> eliminates boilerplate.</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Don't Panic Error Handling Migration Table Java TypeScript Python">
        <table style="width:100%;border-collapse:collapse;font-size:0.86rem;margin-bottom:0.85rem;">
          <thead>
            <tr style="border-bottom:1px solid var(--border);text-align:left;">
              <th style="padding:0.45rem;">Java / TS / Python</th>
              <th style="padding:0.45rem;">Nokyma Idiomatic Equivalent</th>
              <th style="padding:0.45rem;">Guarantee</th>
            </tr>
          </thead>
          <tbody>
            <tr style="border-bottom:1px solid var(--border);"><td style="padding:0.45rem;"><code>try { ... } catch (e)</code></td><td style="padding:0.45rem;"><code>match f() { Ok(v) =&gt; ..., Err(e) =&gt; ... }</code></td><td style="padding:0.45rem;">Exhaustive compile-time check</td></tr>
            <tr style="border-bottom:1px solid var(--border);"><td style="padding:0.45rem;"><code>throws IOException</code> / rethrow</td><td style="padding:0.45rem;"><code>err_context(f(), "loading order")?</code></td><td style="padding:0.45rem;">Visible in signature, zero unwinding</td></tr>
            <tr style="border-bottom:1px solid var(--border);"><td style="padding:0.45rem;"><code>finally { tx.close(); }</code></td><td style="padding:0.45rem;">Automatic via <code>unique</code> Perceus Drop</td><td style="padding:0.45rem;">Guaranteed ROLLBACK / HTTP 500</td></tr>
            <tr style="border-bottom:1px solid var(--border);"><td style="padding:0.45rem;"><code>IllegalArgumentException</code></td><td style="padding:0.45rem;"><code>where</code> + <code>val_check</code> (HTTP 400 JSON)</td><td style="padding:0.45rem;">Accumulates all field errors (i18n)</td></tr>
            <tr><td style="padding:0.45rem;"><code>AssertionError</code> (bug)</td><td style="padding:0.45rem;"><code>requires</code> / <code>ensures</code> / <code>assert</code></td><td style="padding:0.45rem;">Fail-fast with exit code 2</td></tr>
          </tbody>
        </table>
        <pre>fn parse_port(raw_json: String) -> JsonParseResult {
    // `?` + `err_context` unwraps JsonOk(doc) or returns enriched JsonInvalid immediately
    let doc = err_context(json_parse(raw_json), "reading server config")?
    return JsonParseResult::JsonOk(doc)
}</pre>
      </div>
    </section>

    <section id="view-guide-validation" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gValTitle">8. Declarative Validation (Zero-Reflection &amp; 8-Language i18n)</h2>
        <p data-i18n="gValDesc">Replace runtime-reflection validators (like Hibernate Validator) with compile-time <code>where</code> constraints on <code>struct</code> fields (auto-exported to OpenAPI 3.1) and accumulating 8-language <code>ValidationResult</code> responses.</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="Declarative Validation Hibernate Validator i18n where struct">
        <pre>struct CreatePetRequest {
    name: String where value.length &gt;= 2 and value.length &lt;= 80,
    owner_email: String where str_is_email(value),
    price_cents: Int where value &gt; 0
}

// Accumulate ALL field errors at once and render localized JSON for HTTP 400:
// let v = val_new()
//     |&gt; val_check("owner_email", str_is_email(email), "INVALID_EMAIL")
//     |&gt; val_check("price_cents", price &gt; 0, "MIN_VALUE")
// if not val_is_ok(v) {
//     return val_errors_json_i18n(v, lang) // Localized in en, es, fr, de, pt, it, ja, zh!
// }</pre>
      </div>
    </section>

    <section id="view-guide-auth" class="view-pane">
      <div class="section-hdr">
        <h2 data-i18n="gAuthTitle">9. Enterprise AuthN/AuthZ &amp; Stateless-First Lifecycle</h2>
        <p data-i18n="gAuthDesc">Zero <code>ThreadLocal</code> security contexts and zero sticky RAM sessions: pass immutable <code>AppContext</code> (Application scope), explicit <code>RequestContext</code> + Perceus <code>unique</code> resources (Request scope), and verified <code>AuthPrincipal</code> (JWT HS256/EdDSA + RBAC).</p>
      </div>
      <div class="card searchable-item" data-kind="Language Guide" data-title="AuthN AuthZ JWT RBAC PBKDF2 RequestContext AppContext Stateless Session">
        <pre>import "std/auth"
import "std/context"

// Protected handler: impossible to call without a verified AuthPrincipal
fn delete_order(ctx: RequestContext, principal: AuthPrincipal, id: String) -> String {
    if not auth_has_role(principal, "ADMIN") {
        return auth_error_json_i18n(403, "FORBIDDEN", ctx.lang)
    }
    let _ = req_log(ctx, "info", "order deleted", map_set(map_new(), "id", id))
    return "{\"deleted\":true}"
}</pre>
      </div>
    </section>
"##,
    );

    // 2. Search Results Pane (populated dynamically by JS)
    html.push_str(
        r##"    <section id="view-search" class="view-pane">
      <div class="section-hdr">
        <h2 id="searchTitle">Search Results</h2>
        <p id="searchSubtitle">Matching primitives, modules, and REST endpoints.</p>
      </div>
      <div id="searchResults"></div>
    </section>
"##,
    );

    // 3. REST OpenAPI 3.1 Pane
    html.push_str(
        r##"    <section id="view-guide-concurrency" class="view-pane">
      <div class="section-hdr">
        <h2>10. Multithreading, Channels &amp; Backpressure</h2>
        <p>Structured Share-Nothing concurrency with <code>sync</code>, <code>spawn</code>, bounded channels (<code>channel_bounded</code>) and timeouts (<code>recv_timeout_or</code>) — running on real OS threads in both the VM and Native AOT C11 (POSIX <code>pthreads</code>).</p>
      </div>
      <div class="card">
        <h3>Fan-Out / Fan-In Worker Pool with Bounded Backpressure</h3>
        <p>Nokyma forbids sharing mutable references across threads at compile time (no <code>Mutex</code> deadlocks, no data races). Tasks communicate exclusively via typed <code>Channel[T]</code> and are automatically joined at the end of every <code>sync &#123; ... &#125;</code> block.</p>
        <pre><code>task square_worker(jobs: Channel[Int], results: Channel[Int]) {
    let mut running = true
    while running {
        let item = recv(jobs)
        if item &lt; 0 {
            running = false
        } else {
            send(results, item * item)
        }
    }
}

fn parallel_sum(inputs: List[Int]) -> Int {
    let jobs: Channel[Int] = channel_bounded(4)
    let results: Channel[Int] = channel_bounded(4)
    let mut total = 0
    sync {
        spawn square_worker(jobs, results)
        spawn square_worker(jobs, results)
        let mut i = 0
        while i &lt; inputs.length { send(jobs, inputs[i]); i = i + 1 }
        send(jobs, -1)
        send(jobs, -1)
        let mut r = 0
        while r &lt; inputs.length { total = total + recv(results); r = r + 1 }
    }
    return total
}</code></pre>
      </div>
      <div class="card">
        <h3>Non-Blocking Deadlines with <code>recv_timeout_or</code></h3>
        <pre><code>let ch: Channel[Int] = channel_bounded(2)
let val = recv_timeout_or(ch, 50, -1)  // waits up to 50ms, returns -1 on timeout</code></pre>
      </div>
    </section>
    <section id="view-rest-api" class="view-pane">
      <div class="section-hdr">
        <h2>REST OpenAPI 3.1 Endpoints</h2>
        <p>Auto-discovered HTTP/1.1 routes with static <code>http_json</code> schemas. Download full spec: <a href="openapi.json"><code>openapi.json</code></a>.</p>
      </div>
"##,
    );
    for ep in endpoints {
        let auth_badge = if ep.requires_auth {
            "<span class=\"badge badge-cap\">X-Nokyma-Token HMAC</span>"
        } else {
            "<span class=\"badge badge-pure\">Public (CQRS Read / Health)</span>"
        };
        let codes: Vec<String> = ep.status_codes.iter().map(|c| c.to_string()).collect();
        html.push_str(&format!(
            "      <div class=\"card searchable-item\" data-kind=\"REST Endpoint\" data-title=\"{method} {path}\">\n        <span class=\"badge badge-method\">{method}</span> <code>{path}</code> {auth}\n        <div style=\"color:var(--muted);font-size:0.83rem;margin-top:0.35rem;\">Handler: <code>{handler}</code> in <code>{src}</code> · HTTP status codes: <code>[{codes}]</code></div>\n      </div>\n",
            method = esc_html(&ep.method),
            path = esc_html(&ep.path),
            auth = auth_badge,
            handler = esc_html(&ep.handler_fn),
            src = esc_html(&ep.source_file),
            codes = codes.join(", ")
        ));
    }
    html.push_str("    </section>\n");

    // 4. Stdlib Category Panes (one clean focused pane per category!)
    for (idx, cat) in categories.iter().enumerate() {
        let id = slugify("cat", idx);
        html.push_str(&format!(
            "    <section id=\"view-{id}\" class=\"view-pane\">\n      <div class=\"section-hdr\">\n        <h2>{title} <span class=\"count-pill\">{cnt}</span></h2>\n        <p>{desc}</p>\n      </div>\n",
            id = id,
            title = esc_html(cat.title),
            cnt = cat.functions.len(),
            desc = esc_html(cat.description)
        ));
        for f in &cat.functions {
            let ex_block = if f.example.is_empty() {
                String::new()
            } else {
                format!(
                    "<details><summary>Verified .nk example</summary><pre>{}</pre></details>",
                    esc_html(f.example)
                )
            };
            html.push_str(&format!(
                "      <div class=\"fn-card searchable-item\" data-kind=\"Stdlib · {cat_title}\" data-title=\"{sig}\">\n        <div class=\"fn-sig-row\"><span class=\"fn-sig\">{sig}</span><button class=\"copy-btn\" onclick=\"copyText(this)\" data-copy=\"{sig}\">Copy</button></div>\n        <div class=\"fn-desc\">{summary}</div>\n        <div class=\"fn-note\">{note}</div>\n        {ex}\n      </div>\n",
                cat_title = esc_html(cat.title),
                sig = esc_html(&f.signature),
                summary = esc_html(f.summary),
                note = esc_html(f.linear_note),
                ex = ex_block
            ));
        }
        html.push_str("    </section>\n");
    }

    // 5. Module Contract Panes (one clean focused pane per module!)
    for (idx, m) in manifests.iter().enumerate() {
        let id = slugify("mod", idx);
        let badge = if m.pure_computation {
            "<span class=\"badge badge-pure\">PURE_COMPUTATION</span>".to_string()
        } else {
            format!(
                "<span class=\"badge badge-cap\">CAPABILITY_GATED: req=[{}] mint=[{}]</span>",
                esc_html(&m.capabilities_required.join(", ")),
                esc_html(&m.capabilities_minted.join(", "))
            )
        };
        html.push_str(&format!(
            "    <section id=\"view-{id}\" class=\"view-pane\">\n      <div class=\"section-hdr\">\n        <h2><code>{file}</code></h2>\n        <p>{badge}</p>\n      </div>\n      <div class=\"card searchable-item\" data-kind=\"Module\" data-title=\"{file}\">\n        <pre>{body}</pre>\n      </div>\n    </section>\n",
            id = id,
            file = esc_html(&m.file),
            badge = badge,
            body = esc_html(&m.to_compact_text_with_docs())
        ));
    }

    html.push_str(
        r##"  </main>
</div>

<script>
  let lastView = 'overview';

  function showView(id) {
    const target = document.getElementById('view-' + id);
    if (!target) return;
    if (id !== 'search') lastView = id;
    document.querySelectorAll('.view-pane').forEach(p => p.classList.remove('active'));
    target.classList.add('active');
    document.querySelectorAll('.nav-item').forEach(b => {
      b.classList.toggle('active', b.getAttribute('data-view') === id);
    });
    const sb = document.getElementById('sidebar');
    if (sb) sb.classList.remove('open');
    window.scrollTo({ top: 0, behavior: 'instant' });
    if (id !== 'search') {
      try { history.replaceState(null, '', '#' + id); } catch (_) {}
    }
  }

  function copyText(btn) {
    const txt = btn.getAttribute('data-copy') || '';
    if (navigator.clipboard) {
      navigator.clipboard.writeText(txt).then(() => {
        const orig = btn.textContent;
        btn.textContent = 'Copied!';
        setTimeout(() => { btn.textContent = orig; }, 1100);
      });
    }
  }

  // Global instant search
  const searchInput = document.getElementById('globalSearch');
  const searchResults = document.getElementById('searchResults');
  const searchTitle = document.getElementById('searchTitle');
  const searchSubtitle = document.getElementById('searchSubtitle');

  const allItems = Array.from(document.querySelectorAll('.searchable-item')).map(el => ({
    kind: el.getAttribute('data-kind') || '',
    title: el.getAttribute('data-title') || '',
    text: el.textContent.toLowerCase(),
    html: el.outerHTML
  }));

  searchInput.addEventListener('input', () => {
    const q = searchInput.value.trim().toLowerCase();
    if (!q) {
      showView(lastView);
      return;
    }
    const terms = q.split(/\s+/).filter(Boolean);
    const matches = allItems.filter(it => terms.every(t => it.text.includes(t)));
    searchTitle.textContent = `Search: "${searchInput.value.trim()}"`;
    searchSubtitle.textContent = `${matches.length} matching item(s) across stdlib, modules, and REST endpoints.`;
    searchResults.innerHTML = matches.length
      ? matches.slice(0, 80).map(m => `<div style="margin-bottom:0.25rem;font-size:0.74rem;color:var(--muted);font-weight:700;text-transform:uppercase;">${m.kind}</div>${m.html}`).join('')
      : '<div class="card">No matches found. Try searching for <code>pg_begin</code>, <code>money_</code>, <code>ClockCap</code>, <code>/pets</code>, or <code>PURE_COMPUTATION</code>.</div>';
    showView('search');
  });

  // Keyboard shortcuts: Ctrl+K or / focuses search; Escape clears
  document.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      searchInput.focus();
      searchInput.select();
    } else if (e.key === '/' && document.activeElement !== searchInput) {
      e.preventDefault();
      searchInput.focus();
    } else if (e.key === 'Escape' && document.activeElement === searchInput) {
      searchInput.value = '';
      searchInput.blur();
      showView(lastView);
    }
  });

  // Theme toggle
  const themeBtn = document.getElementById('themeToggle');
  themeBtn.addEventListener('click', () => {
    const cur = document.documentElement.getAttribute('data-theme') || 'dark';
    const next = cur === 'dark' ? 'light' : 'dark';
    document.documentElement.setAttribute('data-theme', next);
    try { localStorage.setItem('nokyma_doc_theme', next); } catch (_) {}
  });
  try {
    const saved = localStorage.getItem('nokyma_doc_theme');
    if (saved) document.documentElement.setAttribute('data-theme', saved);
  } catch (_) {}

  // Mobile sidebar toggle
  document.getElementById('menuToggle').addEventListener('click', () => {
    document.getElementById('sidebar').classList.toggle('open');
  });

  // EN / ES UI & Language Guide switcher
  const I18N = {
    en: {
      navStart: 'Getting Started', navOverview: 'Overview & Artifacts', navGuide: 'Language Guide (Basics)',
      gBasics: '1. Types & Variables', gControl: '2. Control Flow (if / while)', gFn: '3. Functions, Pipelines & Contracts',
      gTypes: '4. Structs, ADTs & match', gLin: '5. Interfaces, Perceus & Caps', gTest: '6. Native Tests & Tooling',
      gErrors: '7. Error Handling (Don\'t Panic)', gVal: '8. Declarative Validation (i18n)', gAuth: '9. Auth, RBAC & Stateless Lifecycle',
      gBasicsTitle: '1. Basic Data Types & Variables', gControlTitle: '2. Control Flow (if / else, while, break, continue)',
      gFnTitle: '3. Functions, Pipelines (|>) & Contracts', gTypesTitle: '4. Structs, Sum Types (ADTs) & Exhaustive match',
      gLinTitle: '5. Interfaces, Perceus Linear Memory & Capabilities', gTestTitle: '6. First-Class Native Tests & CLI Tooling',
      gErrorsTitle: '7. Error Handling — Coming from Java / TS / Python? Don\'t Panic',
      gErrorsDesc: 'Nokyma intentionally omits try/catch/throw. Every recoverable error is an explicit value checked by the compiler, resource cleanup is automatic via Perceus unique, and ? + err_context eliminates boilerplate.',
      gValTitle: '8. Declarative Validation (Zero-Reflection & 8-Language i18n)',
      gValDesc: 'Replace runtime-reflection validators (like Hibernate Validator) with compile-time where constraints on struct fields and accumulating 8-language ValidationResult responses.',
      gAuthTitle: '9. Enterprise AuthN/AuthZ & Stateless-First Lifecycle',
      gAuthDesc: 'Zero ThreadLocal security contexts and zero sticky RAM sessions: pass AppContext, explicit RequestContext + Perceus unique resources, and verified AuthPrincipal (JWT HS256/EdDSA + RBAC).'
    },
    es: {
      navStart: 'Primeros Pasos', navOverview: 'Resumen y Artefactos', navGuide: 'Guía del Lenguaje (Básicos)',
      gBasics: '1. Tipos y Variables', gControl: '2. Control de Flujo (if / while)', gFn: '3. Funciones, Pipelines y Contratos',
      gTypes: '4. Structs, ADTs y match', gLin: '5. Interfaces, Perceus y Caps', gTest: '6. Tests Nativos y Herramientas',
      gErrors: '7. Manejo de Errores (Sin Pánico)', gVal: '8. Validación Declarativa (i18n)', gAuth: '9. Auth, RBAC y Ciclo Stateless',
      gBasicsTitle: '1. Tipos de Datos Básicos y Variables', gControlTitle: '2. Control de Flujo (if / else, while, break, continue)',
      gFnTitle: '3. Funciones, Pipelines (|>) y Contratos', gTypesTitle: '4. Structs, Tipos Suma (ADTs) y match Exhaustivo',
      gLinTitle: '5. Interfaces, Memoria Lineal Perceus y Capacidades', gTestTitle: '6. Tests Nativos de Primera Clase y CLI',
      gErrorsTitle: '7. Manejo de Errores — ¿Vienes de Java / TS / Python? Que no cunda el pánico',
      gErrorsDesc: 'Nokyma omite deliberadamente try/catch/throw. Todo fallo recuperable es un valor explícito verificado en compilación, la limpieza es automática con Perceus unique y ? + err_context elimina el boilerplate.',
      gValTitle: '8. Validación Declarativa (Sin Reflexión e i18n en 8 Idiomas)',
      gValDesc: 'Sustituye validadores por reflexión (como Hibernate Validator) por cláusulas where en campos de struct (exportadas a OpenAPI 3.1) y respuestas ValidationResult localizadas en 8 idiomas.',
      gAuthTitle: '9. AuthN/AuthZ Empresarial y Ciclo de Vida Stateless-First',
      gAuthDesc: 'Cero ThreadLocal y cero sesiones en RAM: pasa AppContext, RequestContext + recursos lineales Perceus y AuthPrincipal verificado (JWT HS256/EdDSA + RBAC).'
    }
  };
  const langSelect = document.getElementById('langSelect');
  function applyLang(l) {
    const dict = I18N[l] || I18N.en;
    document.documentElement.lang = l;
    document.querySelectorAll('[data-i18n]').forEach(el => {
      const k = el.getAttribute('data-i18n');
      if (dict[k]) el.textContent = dict[k];
    });
    try { localStorage.setItem('nokyma_doc_lang', l); } catch (_) {}
  }
  langSelect.addEventListener('change', () => applyLang(langSelect.value));
  try {
    const savedLang = localStorage.getItem('nokyma_doc_lang');
    if (savedLang && I18N[savedLang]) { langSelect.value = savedLang; applyLang(savedLang); }
  } catch (_) {}

  // Multi-version documentation switcher (reads versions.json from site root)
  (function initVersionSwitcher() {
    const sel = document.getElementById('versionSelect');
    if (!sel) return;
    const currentVer = sel.value;
    const path = location.pathname;
    const inSubdir = /\/(v\d+\.\d+\.\d+|latest)\/?/.test(path);
    const rootBase = inSubdir ? path.replace(/\/(v\d+\.\d+\.\d+|latest)\/.*$/, '/') : path.replace(/\/[^/]*$/, '/');
    const jsonUrl = rootBase + 'versions.json';
    fetch(jsonUrl).then(r => r.ok ? r.json() : null).then(data => {
      if (!data || !Array.isArray(data.versions) || !data.versions.length) return;
      sel.innerHTML = '';
      data.versions.forEach(v => {
        const opt = document.createElement('option');
        opt.value = v;
        opt.textContent = (v === data.latest) ? (v + ' (latest)') : v;
        if (v === currentVer) opt.selected = true;
        sel.appendChild(opt);
      });
      sel.addEventListener('change', () => {
        const targetVer = sel.value;
        const hash = location.hash || '';
        location.href = rootBase + targetVer + '/' + hash;
      });
    }).catch(() => {});
  })();

  // Restore hash route on load
  if (location.hash && location.hash.length > 1) {
    const target = location.hash.slice(1);
    if (document.getElementById('view-' + target)) showView(target);
  }
</script>
</body>
</html>
"##,
    );

    html
}
