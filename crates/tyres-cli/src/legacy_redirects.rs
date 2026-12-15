use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::Regex;
use walkdir::WalkDir;

pub const LEGACY_BASE: &str = "/Tyres/";
pub const TARGET: &str = "https://f1-stories.gr/tyres/";

static RE_NOINDEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<meta\b[^>]*name=["']robots["'][^>]*content=["'][^"']*noindex"#).unwrap()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub route: String,
    pub noindex: bool,
}

fn attr(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

fn text(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;")
}

fn rel_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in WalkDir::new(dir).into_iter().filter_map(Result::ok) {
        if entry.file_type().is_file()
            && let Ok(rel) = entry.path().strip_prefix(dir)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    out.sort();
    out
}

pub fn routes(dir: &Path) -> Result<Vec<Route>> {
    let mut found = Vec::new();
    for rel in rel_files(dir) {
        if rel == "index.html" || rel.ends_with("/index.html") {
            let route = rel.strip_suffix("index.html").unwrap().to_string();
            let html = fs::read_to_string(dir.join(&rel))?;
            found.push(Route {
                route,
                noindex: RE_NOINDEX.is_match(&html),
            });
        }
    }
    found.sort_by(|a, b| a.route.cmp(&b.route));
    Ok(found)
}

fn navigate(expr: &str) -> String {
    let target_js = serde_json::to_string(TARGET).unwrap();
    format!(
        r#"<script>(function(){{var d={expr};if(d.indexOf({target_js})!==0)d={target_js};location.replace(d);document.addEventListener("DOMContentLoaded",function(){{var a=document.getElementById("destination");a.href=d;a.textContent=d;}});}})();</script>"#
    )
}

fn page(target: &str, noindex: bool, script: &str, message: &str) -> String {
    let noindex_meta = if noindex {
        "\n<meta name=\"robots\" content=\"noindex\">"
    } else {
        ""
    };
    format!(
        "<!doctype html>\n<html lang=\"el\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>Μεταφέρθηκε στο F1 Stories</title>\n<link rel=\"canonical\" href=\"{}\">{noindex_meta}\n{script}\n<noscript><meta http-equiv=\"refresh\" content=\"0;url={}\"></noscript>\n</head>\n<body>\n<p>{}</p>\n<p><a id=\"destination\" href=\"{}\">{}</a></p>\n</body>\n</html>\n",
        attr(target),
        attr(target),
        text(message),
        attr(target),
        text(target),
    )
}

pub fn page_for(r: &Route) -> String {
    let target = format!("{TARGET}{}", r.route);
    let target_js = serde_json::to_string(&target).unwrap();
    page(
        &target,
        r.noindex,
        &navigate(&format!("{target_js}+location.search+location.hash")),
        "Αυτή η σελίδα μεταφέρθηκε στο F1 Stories:",
    )
}

pub fn not_found_page(known: &[Route]) -> String {
    let lowered: Vec<String> = known.iter().map(|r| r.route.to_lowercase()).collect();
    let lookup = serde_json::to_string(&lowered).unwrap();
    let base_js = serde_json::to_string(&LEGACY_BASE.to_lowercase()).unwrap();
    let target_js = serde_json::to_string(TARGET).unwrap();
    let expr = format!(
        r#"(function(){{var p=location.pathname.toLowerCase(),b={base_js},r=p.indexOf(b)===0?p.slice(b.length):"",k={lookup};if(r&&r.slice(-1)!=="/"&&k.indexOf(r+"/")!==-1)r+="/";return {target_js}+(k.indexOf(r)!==-1?r:"")+location.search+location.hash;}})()"#
    );
    page(
        TARGET,
        true,
        &navigate(&expr),
        "Αυτή η εφαρμογή μεταφέρθηκε στο F1 Stories:",
    )
}

pub fn write_site(build: &Path, out: &Path) -> Result<(usize, usize)> {
    let known = routes(build)?;
    if !known.iter().any(|r| r.route.is_empty()) {
        bail!(
            "{}: no landing page; build for f1-stories.gr first",
            build.display()
        );
    }
    if out.exists() {
        fs::remove_dir_all(out)?;
    }
    fs::create_dir_all(out)?;
    for rel in rel_files(build) {
        if rel.ends_with(".html") || rel.ends_with(".map") {
            continue;
        }
        let dst = out.join(&rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(build.join(&rel), dst)?;
    }
    for entry in &known {
        let dir = out.join(&entry.route);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("index.html"), page_for(entry))?;
    }
    fs::write(out.join("404.html"), not_found_page(&known))?;
    fs::write(out.join(".nojekyll"), "")?;
    let file_count = rel_files(out).len();
    Ok((known.len(), file_count))
}
