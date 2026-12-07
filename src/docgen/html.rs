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
      --bg: #121318;
      --sidebar: #171921;
      --panel: #1c1f29;
      --panel-hover: #232736;
      --code-bg: #0c0d12;
      --text: #eef0f6;
      --muted: #98a0b3;
      --accent: #d9232e;
      --accent-soft: rgba(217, 35, 46, 0.16);
      --ok: #2dd4bf;
      --ok-soft: rgba(45, 212, 191, 0.14);
      --warn: #f59e0b;
      --warn-soft: rgba(245, 158, 11, 0.16);
      --info: #60a5fa;
      --info-soft: rgba(96, 165, 250, 0.16);
      --border: #2a2e3d;
      --topbar-h: 58px;
      --sidebar-w: 290px;
    }}
    [data-theme="light"] {{
      --bg: #f8f9fc;
      --sidebar: #ffffff;
      --panel: #ffffff;
      --panel-hover: #f1f4f9;
      --code-bg: #f3f5f9;
      --text: #141722;
      --muted: #5a6378;
      --accent: #c81e28;
      --accent-soft: rgba(200, 30, 40, 0.10);
      --ok: #0d9488;
      --ok-soft: rgba(13, 148, 136, 0.12);
      --warn: #b45309;
      --warn-soft: rgba(180, 83, 9, 0.12);
      --info: #2563eb;
      --info-soft: rgba(37, 99, 235, 0.12);
      --border: #dfe4ee;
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
  <span class="ver-pill">v{version}</span>
  <div class="search-wrap">
    <input id="globalSearch" class="search-input" type="search" placeholder="Search primitives, modules, REST endpoints, capabilities..." autocomplete="off" />
    <span class="kbd-hint">Ctrl+K</span>
  </div>
  <div class="topbar-actions">
    <button class="icon-btn" id="themeToggle" title="Toggle light/dark theme">☀ / ☾</button>
    <a class="icon-btn" href="rustdoc/nokymac/index.html">Rustdoc</a>
    <a class="icon-btn" href="https://github.com/nokyma-lang/nokyma" target="_blank" rel="noopener">GitHub</a>
  </div>
</header>

<div class="shell">
  <aside class="sidebar" id="sidebar">
    <div class="nav-group">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span>Getting Started</span><span>▾</span></div>
      <div class="nav-items">
        <button class="nav-item active" data-view="overview" onclick="showView('overview')"><span class="label">Overview &amp; Artifacts</span></button>
        <button class="nav-item" data-view="rest-api" onclick="showView('rest-api')"><span class="label">REST OpenAPI 3.1</span><span class="count-pill">{ep_count}</span></button>
      </div>
    </div>

    <div class="nav-group">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span>Stdlib Reference ({prim_count})</span><span>▾</span></div>
      <div class="nav-items">
"##,
        version = version,
        ep_count = endpoints.len(),
        prim_count = total_primitives
    ));

    for (idx, cat) in categories.iter().enumerate() {
        let id = slugify("cat", idx);
        html.push_str(&format!(
            "        <button class=\"nav-item\" data-view=\"{id}\" onclick=\"showView('{id}')\"><span class=\"label\" title=\"{title}\">{title}</span><span class=\"count-pill\">{cnt}</span></button>\n",
            id = id,
            title = esc_html(cat.title),
            cnt = cat.functions.len()
        ));
    }

    html.push_str(&format!(
        r##"      </div>
    </div>

    <div class="nav-group collapsed">
      <div class="nav-group-hdr" onclick="this.parentElement.classList.toggle('collapsed')"><span>Modules &amp; Contracts ({mod_count})</span><span>▾</span></div>
      <div class="nav-items">
"##,
        mod_count = manifests.len()
    ));

    for (idx, m) in manifests.iter().enumerate() {
        let id = slugify("mod", idx);
        let short_name = m.file.strip_prefix("demo/").unwrap_or(&m.file);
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
          <h1>Nokyma (<code>nokymac</code> v{version}) — API &amp; Contract Reference</h1>
          <p>Auto-generated directly from the AST, Perceus linear type-checker, and stdlib catalog. Use the left sidebar to browse by category or press <code>Ctrl+K</code> to search all {prim_count} primitives, {mod_count} modules, and {ep_count} REST OpenAPI 3.1 endpoints.</p>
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
        <a class="quick-card" href="llms-full.txt"><strong>llms-full.txt</strong><span>Single-file context with grammar, Perceus rules &amp; all verified examples.</span></a>
        <a class="quick-card" href="llm_training_examples.jsonl"><strong>llm_training_examples.jsonl</strong><span>Compiler-verified JSONL dataset for SFT and RAG pipelines.</span></a>
        <a class="quick-card" href="openapi.json"><strong>openapi.json</strong><span>OpenAPI 3.1.0 specification with static schemas extracted from structs.</span></a>
        <a class="quick-card" href="rustdoc/nokymac/index.html"><strong>Compiler Rustdoc</strong><span>Internal Rust API documentation for nokymac and all 11 stdlib crates.</span></a>
        <a class="quick-card" href="https://github.com/nokyma-lang/nokyma-playground" target="_blank" rel="noopener"><strong>Nokyma Web Playground</strong><span>8-language interactive browser lab with capability sandbox &amp; PetShop Live.</span></a>
        <a class="quick-card" href="https://github.com/nokyma-lang/nokyma-examples" target="_blank" rel="noopener"><strong>Official Examples</strong><span>PetShop CQRS (PostgreSQL + MongoDB), Ed25519 signed packages &amp; AOT benchmarks.</span></a>
      </div>
    </section>
"##,
        version = version,
        prim_count = total_primitives,
        cat_count = categories.len(),
        mod_count = manifests.len(),
        ep_count = endpoints.len(),
    ));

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
        r##"    <section id="view-rest-api" class="view-pane">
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
