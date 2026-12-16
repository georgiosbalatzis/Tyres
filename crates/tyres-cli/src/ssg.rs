use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Utc};
use regex::Regex;
use sha2::{Digest, Sha256};
use tyres_core::domain::schema::{
    Manifest, RaceRecord, TrackShape, parse_manifest, parse_race_record, parse_track_shape,
};
use tyres_core::domain::url_state::{
    EMBED_LANGS, EMBED_PANELS, EmbedPanel, embed_path, race_path, season_embed_path,
};
use tyres_core::domain::weekend::{Weekend, parse_weekend};
use tyres_core::ui::embed::{EmbedContext, SeasonEmbedContext, render_embed, render_season_embed};
use tyres_core::ui::page::{PageContext, render_page};
use walkdir::WalkDir;

use crate::data_build::{BuildDataOptions, build_data};

static RE_CSS_IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"@import\s+["'](\./[^"']+)["']\s*;"#).unwrap());
static RE_FONT_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"url\(["']?\.\./assets/fonts/([^"')]+\.woff2)["']?\)"#).unwrap());

const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'none'";
const EMBED_CSP: &str = "default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'none'";

const SAME_ORIGIN_LINKS: [(&str, &str); 4] = [
    (r#"href="https://f1-stories.gr/"#, r#"href="/"#),
    (
        r#"href="https://georgiosbalatzis.github.io/f1-telemetry-dashboard/""#,
        r#"href="/telemetry/""#,
    ),
    (
        r#"href="https://georgiosbalatzis.github.io/ghostcar/""#,
        r#"href="/ghostcar/""#,
    ),
    (
        r#"href="https://georgiosbalatzis.github.io/BetCastVisualisation/""#,
        r#"href="/betcast/""#,
    ),
];

pub struct BuildSiteOptions {
    pub root: PathBuf,
    pub out_dir: PathBuf,
    pub base: String,
    pub site_url: String,
    pub same_origin: bool,
    pub skip_wasm: bool,
    pub dev_wasm: bool,
}

fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(&digest[..4])
}

fn normalize_base(raw: &str) -> String {
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("{trimmed}/")
    }
}

fn apply_shell_links(html: &str, same_origin: bool) -> String {
    if !same_origin {
        return html.to_string();
    }
    let mut out = html.to_string();
    for (from, to) in SAME_ORIGIN_LINKS {
        out = out.replace(from, to);
    }
    out
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    if !src.exists() {
        return Ok(());
    }
    for entry in WalkDir::new(src).into_iter().filter_map(Result::ok) {
        let rel = entry.path().strip_prefix(src)?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn strip_css_comments(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            let ch = css[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if b == b'\\' && i < bytes.len() {
                let esc = css[i..].chars().next().unwrap();
                out.push(esc);
                i += esc.len_utf8();
            } else if b == q {
                quote = None;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn inline_css(styles_dir: &Path, entry: &str, visited: &mut Vec<String>) -> Result<String> {
    if visited.iter().any(|v| v == entry) {
        return Ok(String::new());
    }
    visited.push(entry.to_string());
    let raw = fs::read_to_string(styles_dir.join(entry))
        .with_context(|| format!("reading stylesheet {entry}"))?;
    let content = strip_css_comments(&raw);
    let mut out = String::with_capacity(content.len());
    let mut last = 0;
    for cap in RE_CSS_IMPORT.captures_iter(&content) {
        let m = cap.get(0).unwrap();
        out.push_str(&content[last..m.start()]);
        let imported = cap[1].trim_start_matches("./");
        out.push_str(&inline_css(styles_dir, imported, visited)?);
        out.push('\n');
        last = m.end();
    }
    out.push_str(&content[last..]);
    Ok(out)
}

fn build_wasm_pkg(crate_dir: &Path, pkg_dir: &Path, dev: bool) -> Result<()> {
    if pkg_dir.exists() {
        fs::remove_dir_all(pkg_dir)?;
    }
    let mut cmd = Command::new("wasm-pack");
    if let Ok(home) = std::env::var("HOME") {
        let cargo_bin = PathBuf::from(&home).join(".cargo/bin");
        if cargo_bin.exists() {
            let cur_path = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{}:{cur_path}", cargo_bin.display()));
        }
    }
    cmd.arg("build")
        .arg(crate_dir)
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(pkg_dir);
    if dev {
        cmd.arg("--dev");
    } else {
        cmd.arg("--release");
    }
    let status = cmd
        .status()
        .with_context(|| format!("running wasm-pack for {}", crate_dir.display()))?;
    if !status.success() {
        bail!("wasm-pack failed for {}", crate_dir.display());
    }
    Ok(())
}

fn copy_wasm_asset(pkg_dir: &Path, stem: &str, assets_dir: &Path) -> Result<(String, String)> {
    let wasm_src = pkg_dir.join(format!("{stem}_bg.wasm"));
    let js_src = pkg_dir.join(format!("{stem}.js"));
    let wasm_bytes =
        fs::read(&wasm_src).with_context(|| format!("reading {}", wasm_src.display()))?;
    let wasm_hash = short_hash(&wasm_bytes);
    let wasm_name = format!("{stem}-{wasm_hash}.wasm");
    fs::write(assets_dir.join(&wasm_name), &wasm_bytes)?;

    let js_raw =
        fs::read_to_string(&js_src).with_context(|| format!("reading {}", js_src.display()))?;
    let js_rewritten = js_raw.replace(&format!("{stem}_bg.wasm"), &wasm_name);
    let js_hash = short_hash(js_rewritten.as_bytes());
    let js_name = format!("{stem}-{js_hash}.js");
    fs::write(assets_dir.join(&js_name), js_rewritten.as_bytes())?;
    let snippets_src = pkg_dir.join("snippets");
    if snippets_src.exists() {
        copy_dir_all(&snippets_src, &assets_dir.join("snippets"))?;
    }
    Ok((js_name, wasm_name))
}

fn load_json_opt<T>(
    path: &Path,
    parse: fn(serde_json::Value) -> Result<T, String>,
) -> Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path)?;
    let val: serde_json::Value = serde_json::from_str(&raw)?;
    if val.is_null() {
        return Ok(None);
    }
    parse(val)
        .map(Some)
        .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
}

pub fn build_site(opts: &BuildSiteOptions) -> Result<()> {
    let base = normalize_base(&opts.base);
    let site_url = normalize_base(&opts.site_url);
    let data_out = opts.root.join("public/data");

    // 1. Build validated data into public/data/
    let data_res = build_data(&BuildDataOptions {
        root: opts.root.clone(),
        out_dir: data_out.clone(),
        allow_fixtures: false,
        write: true,
    })?;
    for w in &data_res.warnings {
        eprintln!("warn  {w}");
    }
    for p in &data_res.problems {
        eprintln!("error {p}");
    }
    println!(
        "data: {} race(s) published, latest = {}, {} excluded/problem(s)",
        data_res.records.len(),
        data_res.manifest.latest.as_deref().unwrap_or("none"),
        data_res.problems.len()
    );

    // 2. Clean out_dir & copy public/
    if opts.out_dir.exists() {
        fs::remove_dir_all(&opts.out_dir)?;
    }
    let assets_dir = opts.out_dir.join("assets");
    fs::create_dir_all(&assets_dir)?;
    copy_dir_all(&opts.root.join("public"), &opts.out_dir)?;

    // 3. Hash and copy fonts into dist/assets/
    let fonts_dir = opts.root.join("src/assets/fonts");
    let mut font_map: HashMap<String, String> = HashMap::new();
    for entry in fs::read_dir(&fonts_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("woff2") {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let bytes = fs::read(&path)?;
            let hashed = format!("{stem}-{}.woff2", short_hash(&bytes));
            fs::write(assets_dir.join(&hashed), &bytes)?;
            font_map.insert(name, hashed);
        }
    }

    // 4. Bundle and hash CSS (main & embed)
    let styles_dir = opts.root.join("src/styles");
    let rewrite_fonts = |css: &str| -> String {
        RE_FONT_URL
            .replace_all(css, |cap: &regex::Captures| {
                let orig = &cap[1];
                let mapped = font_map.get(orig).map(String::as_str).unwrap_or(orig);
                format!("url(\"{base}assets/{mapped}\")")
            })
            .into_owned()
    };

    let mut main_visited = Vec::new();
    let main_css_raw = format!(
        "{}\n{}\n{}",
        inline_css(&styles_dir, "tokens.css", &mut main_visited)?,
        inline_css(&styles_dir, "shell.css", &mut main_visited)?,
        inline_css(&styles_dir, "app.css", &mut main_visited)?,
    );
    let main_css = rewrite_fonts(&main_css_raw);
    let main_css_name = format!("main-{}.css", short_hash(main_css.as_bytes()));
    fs::write(assets_dir.join(&main_css_name), main_css.as_bytes())?;

    let mut embed_visited = Vec::new();
    let embed_css_raw = inline_css(&styles_dir, "embed.css", &mut embed_visited)?;
    let embed_css = rewrite_fonts(&embed_css_raw);
    let embed_css_name = format!("embed-{}.css", short_hash(embed_css.as_bytes()));
    fs::write(assets_dir.join(&embed_css_name), embed_css.as_bytes())?;

    // 5. Build WASM crates (tyres-web & tyres-viewer) and emit hashed ES bootloaders
    let pkg_root = opts.root.join("pkg");
    let (app_entry_name, embed3d_entry_name) = if opts.skip_wasm {
        (String::new(), String::new())
    } else {
        build_wasm_pkg(
            &opts.root.join("crates/tyres-web"),
            &pkg_root.join("tyres-web"),
            opts.dev_wasm,
        )?;
        build_wasm_pkg(
            &opts.root.join("crates/tyres-viewer"),
            &pkg_root.join("tyres-viewer"),
            opts.dev_wasm,
        )?;

        let (web_js, _web_wasm) =
            copy_wasm_asset(&pkg_root.join("tyres-web"), "tyres_web", &assets_dir)?;
        let (viewer_js, _viewer_wasm) =
            copy_wasm_asset(&pkg_root.join("tyres-viewer"), "tyres_viewer", &assets_dir)?;

        // Lazy viewer wrapper named `viewer-<hash>.js` so lazy-loading checks match cleanly.
        let viewer_loader = format!(
            "import init, {{ create_viewer }} from './{viewer_js}';\nlet ready;\nexport async function createViewer(host, configJson, onPick, onReady, onFailure) {{\n  ready ??= init();\n  await ready;\n  return create_viewer(host, configJson, onPick, onReady, onFailure);\n}}\n"
        );
        let viewer_loader_name = format!("viewer-{}.js", short_hash(viewer_loader.as_bytes()));
        fs::write(
            assets_dir.join(&viewer_loader_name),
            viewer_loader.as_bytes(),
        )?;

        let base_js = serde_json::to_string(&base)?;
        let viewer_url_js = serde_json::to_string(&format!("{base}assets/{viewer_loader_name}"))?;

        let app_loader = format!(
            "import init, {{ start_app }} from './{web_js}';\ninit().then(() => start_app({base_js}, {viewer_url_js})).catch((err) => console.error('TYRES failed to start:', err));\n"
        );
        let app_loader_name = format!("app-{}.js", short_hash(app_loader.as_bytes()));
        fs::write(assets_dir.join(&app_loader_name), app_loader.as_bytes())?;

        let embed3d_loader = format!(
            "import init, {{ start_embed_3d }} from './{web_js}';\ninit().then(() => start_embed_3d({base_js}, {viewer_url_js})).catch((err) => console.error('TYRES 3D embed failed to start:', err));\n"
        );
        let embed3d_loader_name = format!("embed3d-{}.js", short_hash(embed3d_loader.as_bytes()));
        fs::write(
            assets_dir.join(&embed3d_loader_name),
            embed3d_loader.as_bytes(),
        )?;

        (app_loader_name, embed3d_loader_name)
    };

    // 6. Prepare HTML templates
    let preload_fonts = [
        "ibm-plex-sans-400-600.woff2",
        "ibm-plex-sans-400-600-greek.woff2",
        "barlow-condensed-700.woff2",
    ];
    let preload_tags: String = preload_fonts
        .iter()
        .filter_map(|f| font_map.get(*f))
        .map(|hashed| {
            format!(
                "\n    <link rel=\"preload\" href=\"{base}assets/{hashed}\" as=\"font\" type=\"font/woff2\" crossorigin />"
            )
        })
        .collect();

    let raw_index = fs::read_to_string(opts.root.join("index.html"))?;
    let index_tpl = apply_shell_links(&raw_index, opts.same_origin)
        .replace("%BASE_URL%", &base)
        .replace(
            "<head>",
            &format!(
                "<head>\n    <meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\" />{preload_tags}\n    <link rel=\"stylesheet\" href=\"{base}assets/{main_css_name}\" />"
            ),
        )
        .replace(
            r#"<script type="module" src="/src/main.ts"></script>"#,
            &if app_entry_name.is_empty() {
                String::new()
            } else {
                format!(r#"<script type="module" src="{base}assets/{app_entry_name}"></script>"#)
            },
        );

    let raw_embed = fs::read_to_string(opts.root.join("embed.html"))?;
    let embed_tpl = apply_shell_links(&raw_embed, opts.same_origin)
        .replace("%BASE_URL%", &base)
        .replace(
            "<head>",
            &format!("<head>\n    <meta http-equiv=\"Content-Security-Policy\" content=\"{EMBED_CSP}\" />"),
        )
        .replace(
            r#"<link rel="stylesheet" href="/src/styles/embed.css" />"#,
            &format!(r#"<link rel="stylesheet" href="{base}assets/{embed_css_name}" />"#),
        );

    let raw_embed3d = fs::read_to_string(opts.root.join("embed-3d.html"))?;
    let embed3d_tpl = apply_shell_links(&raw_embed3d, opts.same_origin)
        .replace("%BASE_URL%", &base)
        .replace(
            "<head>",
            &format!(
                "<head>\n    <meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\" />"
            ),
        )
        .replace(
            r#"<link rel="stylesheet" href="/src/styles/embed.css" />"#,
            &format!(r#"<link rel="stylesheet" href="{base}assets/{embed_css_name}" />"#),
        )
        .replace(
            r#"<script type="module" src="/src/embed3d.ts"></script>"#,
            &if embed3d_entry_name.is_empty() {
                String::new()
            } else {
                format!(
                    r#"<script type="module" src="{base}assets/{embed3d_entry_name}"></script>"#
                )
            },
        );

    // 7. Load dataset from public/data/ and prerender all pages + embeds
    let manifest: Manifest = load_json_opt(&data_out.join("manifest.json"), parse_manifest)?
        .ok_or_else(|| anyhow::anyhow!("public/data/manifest.json missing"))?;
    let mut records_map: HashMap<String, RaceRecord> = HashMap::new();
    let mut tracks_map: HashMap<String, TrackShape> = HashMap::new();
    let mut weekends_map: HashMap<String, Weekend> = HashMap::new();

    for y in &manifest.years {
        for r in &y.races {
            let rec = load_json_opt(
                &data_out.join("races").join(format!("{}.json", r.id)),
                parse_race_record,
            )?
            .ok_or_else(|| anyhow::anyhow!("race {} missing", r.id))?;
            if let Some(tid) = &rec.circuit.track_id
                && !tracks_map.contains_key(tid)
                && let Some(tr) = load_json_opt(
                    &data_out.join("tracks").join(format!("{tid}.json")),
                    parse_track_shape,
                )?
            {
                tracks_map.insert(tid.clone(), tr);
            }
            if let Some(w) = load_json_opt(
                &data_out.join("weekends").join(format!("{}.json", r.id)),
                parse_weekend,
            )? {
                weekends_map.insert(r.id.clone(), w);
            }
            records_map.insert(r.id.clone(), rec);
        }
    }

    let now = Utc::now();
    let now_ms = now.timestamp_millis();
    let current_year = now.year();
    let latest_id = manifest
        .latest
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("manifest has no latest race"))?;
    let latest_rec = records_map
        .get(latest_id)
        .ok_or_else(|| anyhow::anyhow!("latest race {latest_id} missing"))?;
    let latest_track = latest_rec
        .circuit
        .track_id
        .as_deref()
        .and_then(|id| tracks_map.get(id));
    let latest_weekend = weekends_map.get(latest_id);

    // index.html
    fs::write(
        opts.out_dir.join("index.html"),
        render_page(
            &index_tpl,
            &PageContext {
                manifest: &manifest,
                record: latest_rec,
                track: latest_track,
                weekend: latest_weekend,
                base: &base,
                site_url: &site_url,
                path: "",
                not_found: false,
                current_year,
                now_ms,
            },
        ),
    )?;

    // 404.html
    fs::write(
        opts.out_dir.join("404.html"),
        render_page(
            &index_tpl,
            &PageContext {
                manifest: &manifest,
                record: latest_rec,
                track: latest_track,
                weekend: latest_weekend,
                base: &base,
                site_url: &site_url,
                path: "",
                not_found: true,
                current_year,
                now_ms,
            },
        ),
    )?;

    // Per-race pages + article embeds
    let mut race_pages = 0usize;
    let mut embed_pages = 0usize;
    for y in &manifest.years {
        for summary in &y.races {
            let rec = &records_map[&summary.id];
            let tr = rec
                .circuit
                .track_id
                .as_deref()
                .and_then(|id| tracks_map.get(id));
            let wkd = weekends_map.get(&summary.id);
            let rel = race_path("", rec.season, &rec.slug);
            let dir = opts.out_dir.join(&rel);
            fs::create_dir_all(&dir)?;
            fs::write(
                dir.join("index.html"),
                render_page(
                    &index_tpl,
                    &PageContext {
                        manifest: &manifest,
                        record: rec,
                        track: tr,
                        weekend: wkd,
                        base: &base,
                        site_url: &site_url,
                        path: &rel,
                        not_found: false,
                        current_year,
                        now_ms,
                    },
                ),
            )?;
            race_pages += 1;

            for lang in EMBED_LANGS {
                for panel in EMBED_PANELS {
                    let tpl = if panel == EmbedPanel::ThreeD {
                        &embed3d_tpl
                    } else {
                        &embed_tpl
                    };
                    let erel = embed_path("", lang, rec.season, &rec.slug, panel);
                    let edir = opts.out_dir.join(&erel);
                    fs::create_dir_all(&edir)?;
                    fs::write(
                        edir.join("index.html"),
                        render_embed(
                            tpl,
                            &EmbedContext {
                                record: rec,
                                track: tr,
                                weekend: wkd,
                                panel,
                                lang,
                                base: &base,
                                site_url: &site_url,
                                now_ms,
                            },
                        ),
                    )?;
                    embed_pages += 1;
                }
            }
        }

        // Season embeds
        for lang in EMBED_LANGS {
            let srel = season_embed_path("", lang, y.year);
            let sdir = opts.out_dir.join(&srel);
            fs::create_dir_all(&sdir)?;
            fs::write(
                sdir.join("index.html"),
                render_season_embed(
                    &embed_tpl,
                    &SeasonEmbedContext {
                        season: y.year,
                        races: &y.races,
                        lang,
                        base: &base,
                        site_url: &site_url,
                    },
                ),
            )?;
            embed_pages += 1;
        }
    }

    println!(
        "build: {race_pages} race page(s), {embed_pages} embed(s) → {}/",
        opts.out_dir.display()
    );
    Ok(())
}
