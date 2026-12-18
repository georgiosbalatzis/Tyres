use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::Sha256;
use tyres_core::domain::format::{characteristics_for, fixed, signed_deg};
use tyres_core::domain::schema::{
    Characteristics, CircuitInfo, Compound, DataStatus, Manifest, Provenance, ProvenanceGroup,
    ProvenanceMethod, RaceInfo, RaceRecord, SCHEMA_VERSION, SetupInfo, SourceInfo, TrackShape,
    TrackSource, ValidationInfo, parse_manifest, parse_race_record, parse_track_shape,
    validate_track_shape,
};
use tyres_core::domain::url_state::{
    EMBED_LANGS, IMAGE_PANELS, PANEL_IMAGE_MARGIN, PANEL_IMAGE_SCALE, PANEL_IMAGE_WIDTH,
    embed_image_path, embed_path, season_embed_path, season_image_path,
};
use tyres_core::domain::weekend::{
    SessionId, WeatherDay, WeatherKind, Weekend, WeekendSession, WeekendWeather, local_date,
    parse_weekend, weekend_problems,
};
use tyres_core::ui::html::escape_html;
use tyres_core::ui::og_card::{CardFonts, og_card_html};
use tyres_core::ui::strings::STRINGS_EL;
use url::Url;

use crate::data_build::{BuildDataOptions, build_data, json_files};
use crate::merge::merge_record;

const USER_AGENT: &str = "F1Stories-Tyres/1.0 (+https://f1-stories.gr)";
const PIRELLI_ALLOWED_HOSTS: [&str; 3] = [
    "press.pirelli.com",
    "www.pirelli.com",
    "content.presspage.com",
];

static RE_SITEMAP_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<url>(.*?)</url>").unwrap());
static RE_LOC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<loc>([^<]+)</loc>").unwrap());
static RE_LASTMOD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<lastmod>([^<]+)</lastmod>").unwrap());
static RE_PIRELLI_EN_ARTICLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https://press\.pirelli\.com/[a-z0-9-]+/$").unwrap());
static RE_JSONLD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<script[^>]+type=["']application/ld\+json["'][^>]*>(.*?)</script>"#).unwrap()
});
static RE_PREVIEW_FILENAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(\d{1,2})-([a-z]{2,3})(\d{2})-preview(?:-en)?\.(?:jpe?g|png)$").unwrap()
});
static RE_SEASON_GP_KW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})\s+(.+Grand Prix)$").unwrap());
static RE_MEDIA_ANCHOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<a\b[^>]*data-filename=["']([^"']+)["'][^>]*data-sourcepath=["'](https://content\.presspage\.com/[^"']+)["']"#).unwrap()
});
static RE_MEDIA_ANCHOR_REV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<a\b[^>]*data-sourcepath=["'](https://content\.presspage\.com/[^"']+)["'][^>]*data-filename=["']([^"']+)["']"#).unwrap()
});
static RE_COMPOUND_TRIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bC(\d{1,2})\s*(?:,|/|and|–|-|\s+as\s+Hard[,\s]+)\s*C(\d{1,2})\s*(?:,|/|and|–|-|\s+as\s+Medium[,\s]+)\s*(?:and\s+)?C(\d{1,2})\b").unwrap()
});
static RE_LENGTH_KM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([1-9]\.\d{3})\s*(?:km|kilometres?|kilometers?)\b").unwrap());
static RE_HTML_TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]+>").unwrap());

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CircuitsRef {
    circuits: Vec<CircuitRefEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CircuitRefEntry {
    track_id: String,
    name: String,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    event_code: Option<String>,
    #[serde(default)]
    country_code: Option<String>,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    upstream_id: Option<String>,
    #[serde(default)]
    aliases: Vec<String>,
}

fn http_client(timeout_secs: u64) -> Result<Client> {
    let ua = std::env::var("PIRELLI_USER_AGENT").unwrap_or_else(|_| USER_AGENT.to_string());
    Ok(Client::builder()
        .user_agent(ua)
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

async fn polite_pirelli_get(
    client: &Client,
    cache_dir: &Path,
    url_str: &str,
    delay_ms: u64,
) -> Result<String> {
    fs::create_dir_all(cache_dir)?;
    let key = hex::encode(Sha1::digest(url_str.as_bytes()));
    let meta_path = cache_dir.join(format!("{key}.json"));
    let body_path = cache_dir.join(format!("{key}.body"));

    let mut cached_etag: Option<String> = None;
    let mut cached_lm: Option<String> = None;
    if meta_path.exists()
        && let Ok(raw) = fs::read_to_string(&meta_path)
        && let Ok(v) = serde_json::from_str::<Value>(&raw)
    {
        cached_etag = v.get("etag").and_then(Value::as_str).map(ToOwned::to_owned);
        cached_lm = v
            .get("lastModified")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
    }

    let mut current_url = url_str.to_string();
    for attempt in 0..3u32 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms * (1 << attempt))).await;
        }
        let mut hops = 0;
        loop {
            let parsed = Url::parse(&current_url)?;
            if parsed.scheme() != "https"
                || !parsed
                    .host_str()
                    .map(|h| PIRELLI_ALLOWED_HOSTS.contains(&h))
                    .unwrap_or(false)
            {
                bail!("Disallowed host or scheme: {current_url}");
            }
            let mut req = client.get(&current_url);
            if let Some(et) = &cached_etag {
                req = req.header("If-None-Match", et);
            }
            if let Some(lm) = &cached_lm {
                req = req.header("If-Modified-Since", lm);
            }
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) if attempt < 2 => {
                    eprintln!("warn  fetch retry {current_url}: {e}");
                    break;
                }
                Err(e) => return Err(e.into()),
            };
            let status = resp.status();
            if status.is_redirection() {
                hops += 1;
                if hops > 5 {
                    bail!("Too many redirects: {current_url}");
                }
                let loc = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| anyhow::anyhow!("Redirect without location"))?;
                current_url = parsed.join(loc)?.to_string();
                continue;
            }
            if status.as_u16() == 304 && body_path.exists() {
                return Ok(fs::read_to_string(&body_path)?);
            }
            if status.as_u16() == 429 || status.is_server_error() {
                if attempt < 2 {
                    break;
                }
                bail!("HTTP {} for {current_url}", status);
            }
            if !status.is_success() {
                bail!("HTTP {} for {current_url}", status);
            }
            let etag = resp
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(ToOwned::to_owned);
            let lm = resp
                .headers()
                .get("last-modified")
                .and_then(|v| v.to_str().ok())
                .map(ToOwned::to_owned);
            let bytes = resp.bytes().await?;
            if bytes.len() > 25 * 1024 * 1024 {
                bail!("Response too large (>25MB): {current_url}");
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let _ = fs::write(&body_path, &text);
            let _ = fs::write(
                &meta_path,
                serde_json::to_string(&json!({ "etag": etag, "lastModified": lm }))?,
            );
            return Ok(text);
        }
    }
    bail!("Failed after retries: {url_str}")
}

/* ------------------------------------------------------------------ data:update */

const PIRELLI_INDEX_NOTE: &str =
    "URLs already classified by tyres-cli data-update; delete an entry to force a re-check.";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PirelliIndex {
    #[serde(default = "default_index_note")]
    note: String,
    #[serde(default)]
    entries: BTreeMap<String, IndexEntry>,
}

fn default_index_note() -> String {
    PIRELLI_INDEX_NOTE.to_string()
}

impl Default for PirelliIndex {
    fn default() -> Self {
        Self {
            note: default_index_note(),
            entries: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IndexEntry {
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lastmod: Option<String>,
    #[serde(rename = "checkedAt", default, skip_serializing_if = "Option::is_none")]
    checked_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub async fn update_pirelli(
    root: &Path,
    since: Option<String>,
    max: usize,
    single_url: Option<String>,
    dry_run: bool,
) -> Result<()> {
    let since = since.unwrap_or_else(|| format!("{}-01-01", Utc::now().format("%Y")));
    let circuits_ref: CircuitsRef = serde_json::from_str(&fs::read_to_string(
        root.join("data/reference/circuits.json"),
    )?)?;
    let index_path = root.join("data/sources/pirelli-index.json");
    let mut index: PirelliIndex = if index_path.exists() {
        serde_json::from_str(&fs::read_to_string(&index_path)?)
            .with_context(|| format!("parsing {}", index_path.display()))?
    } else {
        PirelliIndex::default()
    };

    let client = http_client(20)?;
    let cache_dir = root.join(".cache/pirelli");

    let candidates: Vec<(String, Option<String>)> = if let Some(u) = single_url {
        vec![(u, None)]
    } else {
        let sitemap = match polite_pirelli_get(
            &client,
            &cache_dir,
            "https://press.pirelli.com/sitemap.xml",
            5000,
        )
        .await
        {
            Ok(xml) => xml,
            Err(e) => {
                eprintln!("warn  Pirelli sitemap unavailable: {e}");
                return Ok(());
            }
        };
        let mut items: Vec<(String, String)> = Vec::new();
        for cap in RE_SITEMAP_URL.captures_iter(&sitemap) {
            let block = &cap[1];
            let Some(loc) = RE_LOC.captures(block).map(|c| c[1].to_string()) else {
                continue;
            };
            let lastmod = RE_LASTMOD
                .captures(block)
                .map(|c| c[1].to_string())
                .unwrap_or_default();
            if !RE_PIRELLI_EN_ARTICLE.is_match(&loc) {
                continue;
            }
            if loc.contains("/it-") || loc.contains("media-library") || loc.contains("archive") {
                continue;
            }
            if !lastmod.is_empty() && lastmod.as_str() < since.as_str() {
                continue;
            }
            if let Some(prev) = index.entries.get(&loc) {
                if prev.kind == "other" {
                    continue;
                }
                if prev.kind == "preview" && prev.lastmod.as_deref() == Some(lastmod.as_str()) {
                    continue;
                }
            }
            items.push((loc, lastmod));
        }
        items.sort_by(|a, b| b.1.cmp(&a.1));
        items.truncate(max);
        items.into_iter().map(|(u, lm)| (u, Some(lm))).collect()
    };

    let mut errors: Vec<String> = Vec::new();
    let mut written = 0usize;
    let retrieved_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);

    for (i, (url, lastmod)) in candidates.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        let html = match polite_pirelli_get(&client, &cache_dir, url, 5000).await {
            Ok(h) => h,
            Err(e) => {
                let msg = format!("{url}: {e}");
                errors.push(msg.clone());
                index.entries.insert(
                    url.clone(),
                    IndexEntry {
                        kind: "error".into(),
                        lastmod: lastmod.clone(),
                        checked_at: Some(retrieved_at.clone()),
                        id: None,
                        error: Some(e.to_string()),
                    },
                );
                continue;
            }
        };

        if let Some(rec) = parse_pirelli_preview(url, &html, &circuits_ref.circuits, &retrieved_at)
        {
            let target = root
                .join("data/generated")
                .join(rec.season.to_string())
                .join(format!("{}.json", rec.id));
            let changed = !target.exists() || {
                let old: Value = fs::read_to_string(&target)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(Value::Null);
                let mut new_val = serde_json::to_value(&rec)?;
                let mut old_clean = old;
                strip_retrieved_at(&mut new_val);
                strip_retrieved_at(&mut old_clean);
                new_val != old_clean
            };
            if changed && !dry_run {
                if let Some(p) = target.parent() {
                    fs::create_dir_all(p)?;
                }
                fs::write(
                    &target,
                    format!("{}\n", serde_json::to_string_pretty(&rec)?),
                )?;
                written += 1;
            }
            index.entries.insert(
                url.clone(),
                IndexEntry {
                    kind: "preview".into(),
                    lastmod: lastmod.clone(),
                    checked_at: Some(retrieved_at.clone()),
                    id: Some(rec.id),
                    error: None,
                },
            );
        } else {
            index.entries.insert(
                url.clone(),
                IndexEntry {
                    kind: "other".into(),
                    lastmod: lastmod.clone(),
                    checked_at: Some(retrieved_at.clone()),
                    id: None,
                    error: None,
                },
            );
        }
    }

    if !dry_run {
        if let Some(p) = index_path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(
            &index_path,
            format!("{}\n", serde_json::to_string_pretty(&index)?),
        )?;
    }

    // Write review-report.md
    let overrides = json_files(&root.join("data/overrides"));
    let generated = json_files(&root.join("data/generated"));
    let mut needs_review = Vec::new();
    for id in generated.keys() {
        let verified = overrides
            .get(id)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| {
                v.pointer("/validation/status")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            })
            .as_deref()
            == Some("verified");
        if !verified {
            needs_review.push(id.clone());
        }
    }
    let report = if needs_review.is_empty() && errors.is_empty() {
        String::new()
    } else {
        let mut s = String::from("# Pirelli data review report\n\n");
        if !needs_review.is_empty() {
            s.push_str("## Races awaiting verification\n");
            for id in &needs_review {
                s.push_str(&format!("- `{id}`\n"));
            }
            s.push('\n');
        }
        if !errors.is_empty() {
            s.push_str("## Errors\n");
            for e in &errors {
                s.push_str(&format!("- {e}\n"));
            }
        }
        s
    };
    fs::write(root.join("review-report.md"), report)?;
    println!(
        "pirelli: checked {} candidate(s), wrote {written} generated record(s), {} awaiting review",
        candidates.len(),
        needs_review.len()
    );
    Ok(())
}

fn strip_retrieved_at(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.remove("retrievedAt");
            for val in map.values_mut() {
                strip_retrieved_at(val);
            }
        }
        Value::Array(arr) => {
            for val in arr {
                strip_retrieved_at(val);
            }
        }
        _ => {}
    }
}

fn parse_pirelli_preview(
    url: &str,
    html: &str,
    circuits: &[CircuitRefEntry],
    retrieved_at: &str,
) -> Option<RaceRecord> {
    let mut article_title = None;
    let mut published_at = None;
    let mut has_f1 = false;
    let mut season_gp: Option<(i32, String)> = None;

    for cap in RE_JSONLD.captures_iter(html) {
        let Ok(val) = serde_json::from_str::<Value>(&cap[1]) else {
            continue;
        };
        let nodes: Vec<&Value> = if let Some(arr) = val.as_array() {
            arr.iter().collect()
        } else {
            vec![&val]
        };
        for node in nodes {
            if let Some(h) = node.get("headline").and_then(Value::as_str) {
                article_title = Some(h.to_string());
            }
            if let Some(d) = node.get("datePublished").and_then(Value::as_str) {
                published_at = Some(d.to_string());
            }
            if let Some(kws) = node.get("keywords") {
                let list: Vec<String> = match kws {
                    Value::String(s) => s.split(',').map(|x| x.trim().to_string()).collect(),
                    Value::Array(a) => a
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|x| x.trim().to_string())
                        .collect(),
                    _ => vec![],
                };
                for kw in list {
                    if kw.eq_ignore_ascii_case("formula 1") {
                        has_f1 = true;
                    }
                    if let Some(c) = RE_SEASON_GP_KW.captures(&kw)
                        && let Ok(yr) = c[1].parse::<i32>()
                    {
                        season_gp = Some((yr, c[2].to_string()));
                    }
                }
            }
        }
    }

    if !has_f1 {
        return None;
    }
    let (season, race_name) = season_gp?;
    let yy = season % 100;

    let mut media_hit: Option<(i32, String, String)> = None;
    for cap in RE_MEDIA_ANCHOR.captures_iter(html) {
        if let Some(m) = RE_PREVIEW_FILENAME.captures(&cap[1])
            && m[3].parse::<i32>().ok() == Some(yy)
        {
            media_hit = Some((m[1].parse().ok()?, m[2].to_lowercase(), cap[2].to_string()));
            break;
        }
    }
    if media_hit.is_none() {
        for cap in RE_MEDIA_ANCHOR_REV.captures_iter(html) {
            if let Some(m) = RE_PREVIEW_FILENAME.captures(&cap[2])
                && m[3].parse::<i32>().ok() == Some(yy)
            {
                media_hit = Some((m[1].parse().ok()?, m[2].to_lowercase(), cap[1].to_string()));
                break;
            }
        }
    }
    let (round, event_code, preview_url) = media_hit?;

    let plain = RE_HTML_TAGS.replace_all(html, " ");
    let mut trios: HashSet<(u32, u32, u32)> = HashSet::new();
    for cap in RE_COMPOUND_TRIO.captures_iter(&plain) {
        if let (Ok(a), Ok(b), Ok(c)) = (cap[1].parse(), cap[2].parse(), cap[3].parse())
            && a < b
            && b < c
        {
            trios.insert((a, b, c));
        }
    }
    let compounds = if trios.len() == 1 {
        let (a, b, c) = trios.into_iter().next().unwrap();
        Some(vec![
            Compound {
                race_label: "hard".into(),
                compound: format!("C{a}"),
            },
            Compound {
                race_label: "medium".into(),
                compound: format!("C{b}"),
            },
            Compound {
                race_label: "soft".into(),
                compound: format!("C{c}"),
            },
        ])
    } else {
        None
    };

    let lengths: HashSet<String> = RE_LENGTH_KM
        .captures_iter(&plain)
        .map(|c| c[1].to_string())
        .collect();
    let length_km = if lengths.len() == 1 {
        lengths
            .into_iter()
            .next()
            .and_then(|s| s.parse::<f64>().ok())
    } else {
        None
    };

    let matched_circuit = circuits
        .iter()
        .find(|c| c.event_code.as_deref() == Some(event_code.as_str()))
        .or_else(|| {
            let lower = plain.to_lowercase();
            circuits.iter().find(|c| {
                lower.contains(&c.name.to_lowercase())
                    || c.aliases.iter().any(|a| lower.contains(&a.to_lowercase()))
            })
        });

    let id = format!("{season}-{event_code}");
    let slug = matched_circuit
        .map(|c| c.slug.clone().unwrap_or_else(|| c.track_id.clone()))
        .unwrap_or_else(|| event_code.clone());
    let mut provenance = BTreeMap::new();
    provenance.insert(
        ProvenanceGroup::Event,
        Provenance {
            method: ProvenanceMethod::ArticleJsonLd,
            source_url: url.to_string(),
            retrieved_at: retrieved_at.to_string(),
            note: None,
        },
    );
    if compounds.is_some() {
        provenance.insert(
            ProvenanceGroup::Compounds,
            Provenance {
                method: ProvenanceMethod::ArticleText,
                source_url: url.to_string(),
                retrieved_at: retrieved_at.to_string(),
                note: None,
            },
        );
    }

    Some(RaceRecord {
        schema_version: SCHEMA_VERSION,
        id,
        season,
        round: Some(round),
        slug,
        event_code: Some(event_code),
        race: RaceInfo {
            name: race_name,
            official_name: None,
            location: matched_circuit.and_then(|c| c.location.clone()),
            country_code: matched_circuit.and_then(|c| c.country_code.clone()),
            start_date: None,
            end_date: None,
        },
        circuit: CircuitInfo {
            track_id: matched_circuit.map(|c| c.track_id.clone()),
            name: matched_circuit.map(|c| c.name.clone()),
            length_km,
            laps: None,
            race_distance_km: None,
            lap_record: None,
            pit_stop_loss: None,
        },
        compounds,
        characteristics: Characteristics {
            traction: None,
            braking: None,
            tyre_stress: None,
            asphalt_abrasion: None,
            asphalt_grip: None,
            lateral: None,
            track_evolution: None,
            downforce: None,
        },
        setup: SetupInfo {
            minimum_starting_pressure_psi: None,
            expected_running_pressure_psi: None,
            camber_limit_deg: None,
        },
        source: SourceInfo {
            publisher: "Pirelli".into(),
            article_title: article_title.unwrap_or_else(|| url.to_string()),
            article_url: url.to_string(),
            published_at,
            preview_asset_url: Some(preview_url),
            retrieved_at: retrieved_at.to_string(),
        },
        provenance,
        validation: ValidationInfo {
            status: DataStatus::NeedsReview,
            notes: vec![
                "Discovered automatically; infographic values awaiting human confirmation.".into(),
            ],
        },
    })
}

/* ------------------------------------------------------------------ weekend:update */

pub async fn update_weekends(root: &Path) -> Result<()> {
    let built = build_data(&BuildDataOptions {
        root: root.to_path_buf(),
        out_dir: root.join("public/data"),
        allow_fixtures: false,
        write: false,
    })?;
    let venues: HashMap<String, [String; 2]> = serde_json::from_str(&fs::read_to_string(
        root.join("data/reference/weekend-venues.json"),
    )?)?;
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()?;
    let today = Utc::now().date_naive();
    let today_str = today.format("%Y-%m-%d").to_string();
    let max_forecast_str = (today + chrono::Duration::days(15))
        .format("%Y-%m-%d")
        .to_string();
    let weekends_dir = root.join("data/weekends");
    fs::create_dir_all(&weekends_dir)?;

    let mut updated = 0usize;
    for r in &built.records {
        let Some(tid) = r.circuit.track_id.as_deref() else {
            continue;
        };
        let Some([f1_slug, tz]) = venues.get(tid) else {
            continue;
        };
        let out_file = weekends_dir.join(format!("{}.json", r.id));
        let prior: Option<Weekend> = fs::read_to_string(&out_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .and_then(|v| parse_weekend(v).ok())
            .filter(|w| w.race_id == r.id && weekend_problems(w).is_empty());

        let sched_url = format!("https://www.formula1.com/en/racing/{}/{f1_slug}", r.season);
        let sessions = match client.get(&sched_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let html = resp.text().await.unwrap_or_default();
                parse_f1_sessions(&html, r.season)
            }
            Ok(resp) => {
                eprintln!("warn  weekend {}: schedule HTTP {}", r.id, resp.status());
                vec![]
            }
            Err(e) => {
                eprintln!("warn  weekend {}: schedule fetch failed: {e}", r.id);
                vec![]
            }
        };

        let (dates, final_sessions, sched_retrieved) = if !sessions.is_empty() {
            let mut dset: Vec<String> = sessions
                .iter()
                .filter_map(|s| local_date(&s.start, tz).ok())
                .collect();
            dset.sort();
            dset.dedup();
            if dset.len() == 3 {
                (
                    dset,
                    sessions,
                    Some(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)),
                )
            } else if let Some(p) = &prior {
                (
                    p.dates.clone(),
                    p.sessions.clone(),
                    p.schedule_retrieved_at.clone(),
                )
            } else {
                continue;
            }
        } else if let Some(p) = &prior {
            (
                p.dates.clone(),
                p.sessions.clone(),
                p.schedule_retrieved_at.clone(),
            )
        } else if let (Some(s), Some(e)) = (&r.race.start_date, &r.race.end_date) {
            if let (Ok(sd), Ok(ed)) = (
                NaiveDate::parse_from_str(s, "%Y-%m-%d"),
                NaiveDate::parse_from_str(e, "%Y-%m-%d"),
            ) && (ed - sd).num_days() == 2
            {
                let mid = (sd + chrono::Duration::days(1))
                    .format("%Y-%m-%d")
                    .to_string();
                (vec![s.clone(), mid, e.clone()], vec![], None)
            } else {
                continue;
            }
        } else {
            continue;
        };

        let mut weather = prior.as_ref().and_then(|p| p.weather.clone());
        if dates[0] <= max_forecast_str && dates[2] <= max_forecast_str {
            let track_path = root.join("data/tracks").join(format!("{tid}.json"));
            let upstream_id = fs::read_to_string(&track_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| {
                    v.pointer("/source/upstreamId")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                });
            if let Some(uid) = upstream_id
                && let Ok((lat, lon)) = fetch_track_centroid(&client, &uid).await
            {
                let archived = dates[2] < today_str;
                let host = if archived {
                    "https://historical-forecast-api.open-meteo.com/v1/forecast"
                } else {
                    "https://api.open-meteo.com/v1/forecast"
                };
                let url = format!(
                    "{host}?latitude={lat:.4}&longitude={lon:.4}&daily=weather_code,temperature_2m_max,temperature_2m_min,relative_humidity_2m_mean,precipitation_probability_max&timezone={}&start_date={}&end_date={}",
                    urlencoding(tz),
                    dates[0],
                    dates[2]
                );
                if let Ok(resp) = client.get(&url).send().await
                    && resp.status().is_success()
                    && let Ok(val) = resp.json::<Value>().await
                    && let Some(days) = parse_open_meteo(&val, &dates)
                {
                    weather = Some(WeekendWeather {
                        kind: if archived {
                            WeatherKind::ArchivedForecast
                        } else {
                            WeatherKind::Forecast
                        },
                        retrieved_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
                        latitude: (lat * 10000.0).round() / 10000.0,
                        longitude: (lon * 10000.0).round() / 10000.0,
                        source_url: "https://open-meteo.com/".into(),
                        days,
                    });
                }
            }
        }

        let w = Weekend {
            race_id: r.id.clone(),
            time_zone: tz.clone(),
            dates,
            sessions: final_sessions,
            schedule_url: sched_url,
            schedule_retrieved_at: sched_retrieved,
            weather,
        };
        if weekend_problems(&w).is_empty() {
            fs::write(
                &out_file,
                format!("{}\n", serde_json::to_string_pretty(&w)?),
            )?;
            updated += 1;
        }
    }
    println!("weekends: updated {updated} weekend snapshot(s)");
    Ok(())
}

fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn parse_f1_sessions(html: &str, season: i32) -> Vec<WeekendSession> {
    let mut out = Vec::new();
    for cap in RE_JSONLD.captures_iter(html) {
        let Ok(val) = serde_json::from_str::<Value>(&cap[1]) else {
            continue;
        };
        let Some(subs) = val.get("subEvent").and_then(Value::as_array) else {
            continue;
        };
        for ev in subs {
            let name = ev.get("name").and_then(Value::as_str).unwrap_or("");
            let start = ev.get("startDate").and_then(Value::as_str).unwrap_or("");
            if !start.starts_with(&format!("{season}-"))
                || DateTime::parse_from_rfc3339(start).is_err()
            {
                continue;
            }
            let lower = name.to_lowercase();
            let id = if lower.contains("practice 1") {
                Some(SessionId::Fp1)
            } else if lower.contains("practice 2") {
                Some(SessionId::Fp2)
            } else if lower.contains("practice 3") {
                Some(SessionId::Fp3)
            } else if lower.contains("sprint qualifying") || lower.contains("sprint shootout") {
                Some(SessionId::SprintQualifying)
            } else if lower.contains("sprint") {
                Some(SessionId::Sprint)
            } else if lower.contains("qualifying") {
                Some(SessionId::Qualifying)
            } else if lower.contains("race") {
                Some(SessionId::Race)
            } else {
                None
            };
            if let Some(sid) = id {
                out.push(WeekendSession {
                    id: sid,
                    start: start.to_string(),
                });
            }
        }
    }
    out
}

async fn fetch_track_centroid(client: &Client, upstream_id: &str) -> Result<(f64, f64)> {
    let url = format!(
        "https://raw.githubusercontent.com/bacinger/f1-circuits/master/circuits/{upstream_id}.geojson"
    );
    let val: Value = client.get(&url).send().await?.json().await?;
    let coords = extract_geojson_coords(&val)?;
    let (mut min_lon, mut max_lon) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_lat, mut max_lat) = (f64::INFINITY, f64::NEG_INFINITY);
    for (lon, lat) in coords {
        min_lon = min_lon.min(lon);
        max_lon = max_lon.max(lon);
        min_lat = min_lat.min(lat);
        max_lat = max_lat.max(lat);
    }
    Ok(((min_lat + max_lat) / 2.0, (min_lon + max_lon) / 2.0))
}

fn parse_open_meteo(val: &Value, dates: &[String]) -> Option<Vec<WeatherDay>> {
    let daily = val.get("daily")?;
    let times = daily.get("time")?.as_array()?;
    let codes = daily.get("weather_code")?.as_array()?;
    let highs = daily.get("temperature_2m_max")?.as_array()?;
    let lows = daily.get("temperature_2m_min")?.as_array()?;
    let hums = daily.get("relative_humidity_2m_mean")?.as_array()?;
    let rains = daily.get("precipitation_probability_max")?.as_array()?;
    if times.len() != 3 {
        return None;
    }
    let mut days = Vec::with_capacity(3);
    for i in 0..3 {
        let d = times[i].as_str()?;
        if d != dates[i] {
            return None;
        }
        days.push(WeatherDay {
            date: d.to_string(),
            code: codes.get(i).and_then(Value::as_i64).map(|x| x as i32),
            high_c: highs.get(i).and_then(Value::as_f64),
            low_c: lows.get(i).and_then(Value::as_f64),
            humidity_pct: hums.get(i).and_then(Value::as_f64),
            rain_chance_pct: rains.get(i).and_then(Value::as_f64),
        });
    }
    Some(days)
}

/* ------------------------------------------------------------------ track:import */

fn extract_geojson_coords(val: &Value) -> Result<Vec<(f64, f64)>> {
    let coords = val
        .pointer("/features/0/geometry/coordinates")
        .or_else(|| val.pointer("/geometry/coordinates"))
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("GeoJSON missing LineString coordinates"))?;
    let mut out = Vec::with_capacity(coords.len());
    for pt in coords {
        let arr = pt
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("Invalid coord"))?;
        let lon = arr.first().and_then(Value::as_f64).unwrap_or(0.0);
        let lat = arr.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        out.push((lon, lat));
    }
    Ok(out)
}

fn rdp(points: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        let a = points[start];
        let b = points[end];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let denom = (dx * dx + dy * dy).sqrt();
        let mut max_d = 0.0;
        let mut idx = start;
        for (i, p) in points.iter().enumerate().take(end).skip(start + 1) {
            let d = if denom < 1e-9 {
                ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt()
            } else {
                ((dy * p[0] - dx * p[1] + b[0] * a[1] - b[1] * a[0]).abs()) / denom
            };
            if d > max_d {
                max_d = d;
                idx = i;
            }
        }
        if max_d > tol {
            keep[idx] = true;
            stack.push((start, idx));
            stack.push((idx, end));
        }
    }
    points
        .iter()
        .enumerate()
        .filter(|(i, _)| keep[*i])
        .map(|(_, &p)| p)
        .collect()
}

pub async fn import_track(
    root: &Path,
    all: bool,
    upstream_id: Option<String>,
    track_id: Option<String>,
    name: Option<String>,
) -> Result<()> {
    let client = Client::builder()
        .user_agent("F1StoriesTyreIntel/1.0 (+https://github.com/georgiosbalatzis; build-time track import)")
        .timeout(Duration::from_secs(30))
        .build()?;
    let jobs: Vec<(String, String, String)> = if all {
        let cref: CircuitsRef = serde_json::from_str(&fs::read_to_string(
            root.join("data/reference/circuits.json"),
        )?)?;
        cref.circuits
            .into_iter()
            .filter_map(|c| Some((c.upstream_id?, c.track_id, c.name)))
            .collect()
    } else {
        vec![(
            upstream_id.ok_or_else(|| anyhow::anyhow!("missing upstream_id"))?,
            track_id.ok_or_else(|| anyhow::anyhow!("missing track_id"))?,
            name.ok_or_else(|| anyhow::anyhow!("missing circuit name"))?,
        )]
    };

    let out_dir = root.join("data/tracks");
    fs::create_dir_all(&out_dir)?;
    for (uid, tid, cname) in jobs {
        let url = format!(
            "https://raw.githubusercontent.com/bacinger/f1-circuits/master/circuits/{uid}.geojson"
        );
        let val: Value = client.get(&url).send().await?.json().await?;
        let raw = extract_geojson_coords(&val)?;
        let mean_lon = raw.iter().map(|p| p.0).sum::<f64>() / raw.len() as f64;
        let mean_lat = raw.iter().map(|p| p.1).sum::<f64>() / raw.len() as f64;
        let cos_lat = mean_lat.to_radians().cos();
        const R: f64 = 6_371_008.8;
        let mut projected: Vec<[f64; 2]> = raw
            .iter()
            .map(|&(lon, lat)| {
                [
                    (lon - mean_lon).to_radians() * R * cos_lat,
                    (lat - mean_lat).to_radians() * R,
                ]
            })
            .collect();
        if projected.len() > 2 {
            let first = projected[0];
            let last = *projected.last().unwrap();
            if ((first[0] - last[0]).powi(2) + (first[1] - last[1]).powi(2)).sqrt() < 1.0 {
                projected.pop();
            }
        }
        let simplified: Vec<[f64; 2]> = rdp(&projected, 1.5)
            .into_iter()
            .map(|[x, y]| [(x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0])
            .collect();
        let mut len_m = 0.0;
        for i in 0..simplified.len() {
            let a = simplified[i];
            let b = simplified[(i + 1) % simplified.len()];
            len_m += ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        }
        let shape = TrackShape {
            schema_version: SCHEMA_VERSION,
            id: tid.clone(),
            name: cname,
            points: simplified,
            length_m: (len_m * 10.0).round() / 10.0,
            sectors: None,
            source: TrackSource {
                name: "bacinger/f1-circuits".into(),
                url: "https://github.com/bacinger/f1-circuits".into(),
                license: "MIT".into(),
                upstream_id: uid,
                note: None,
            },
        };
        validate_track_shape(&shape).map_err(|e| anyhow::anyhow!(e))?;
        fs::write(
            out_dir.join(format!("{tid}.json")),
            format!("{}\n", serde_json::to_string_pretty(&shape)?),
        )?;
        println!(
            "track: imported {tid} ({} pts, {:.0} m)",
            shape.points.len(),
            shape.length_m
        );
    }
    Ok(())
}

/* ------------------------------------------------------------------ review & verify */

pub fn review_sheet(root: &Path) -> Result<()> {
    let generated = json_files(&root.join("data/generated"));
    let overrides = json_files(&root.join("data/overrides"));
    let mut ids: Vec<String> = generated.keys().chain(overrides.keys()).cloned().collect();
    ids.sort();
    ids.dedup();

    let mut cards = String::new();
    let mut count = 0;
    for id in ids {
        let g = generated
            .get(&id)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok());
        let o = overrides
            .get(&id)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok());
        let merged = merge_record(g.as_ref(), o.as_ref());
        let Ok(r) = parse_race_record(merged.value) else {
            continue;
        };
        if r.validation.status == DataStatus::Verified {
            continue;
        }
        count += 1;
        let ratings: String = characteristics_for(&r)
            .into_iter()
            .map(|k| {
                format!(
                    "<li>{}: {}</li>",
                    STRINGS_EL.rating(k),
                    r.characteristics
                        .get(k)
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "Not provided".into())
                )
            })
            .collect();
        let img = r
            .source
            .preview_asset_url
            .as_deref()
            .map(|u| {
                format!(
                    r#"<img src="{}" style="max-width:600px" />"#,
                    escape_html(u)
                )
            })
            .unwrap_or_default();
        cards.push_str(&format!(
            "<section><h2>{} — {} ({})</h2>{img}<p>Length: {} | Laps: {} | Camber: {} / {}</p><ul>{ratings}</ul></section><hr/>",
            escape_html(&r.id),
            escape_html(&r.race.name),
            r.validation.status.as_str(),
            fixed(r.circuit.length_km, 3, " km"),
            r.circuit.laps.map(|x| x.to_string()).unwrap_or_else(|| "Not provided".into()),
            signed_deg(r.setup.camber_limit_deg.as_ref().and_then(|x| x.front)),
            signed_deg(r.setup.camber_limit_deg.as_ref().and_then(|x| x.rear)),
        ));
    }
    let html = format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>TYRES Review Sheet</title></head><body><h1>Pending review ({count})</h1>{cards}</body></html>"
    );
    fs::write(root.join("review-sheet.html"), html)?;
    println!("review-sheet.html: {count} race(s) pending review");
    Ok(())
}

pub fn verify_race(root: &Path, id: &str, by: &str) -> Result<()> {
    let season = id
        .split('-')
        .next()
        .ok_or_else(|| anyhow::anyhow!("Invalid race id: {id}"))?;
    let path = root
        .join("data/overrides")
        .join(season)
        .join(format!("{id}.json"));
    let mut val: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let note = format!("Verified against Pirelli preview graphic by {by} on {today}.");
    let obj = val
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("Override must be JSON object"))?;
    let validation = obj
        .entry("validation")
        .or_insert_with(|| json!({ "status": "verified", "notes": [] }))
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("validation must be object"))?;
    validation.insert("status".into(), Value::String("verified".into()));
    let mut notes: Vec<String> = validation
        .get("notes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.to_lowercase().contains("awaiting human confirmation"))
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    notes.insert(0, note);
    validation.insert(
        "notes".into(),
        Value::Array(notes.into_iter().map(Value::String).collect()),
    );
    fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&val)?))?;
    println!("verified {id} → {}", path.display());
    Ok(())
}

/* ------------------------------------------------------------------ check-sources & site-check */

pub async fn check_sources(root: &Path) -> Result<()> {
    let mut urls: Vec<String> = Vec::new();
    for dir in ["data/generated", "data/overrides"] {
        for (_, path) in json_files(&root.join(dir)) {
            if let Ok(raw) = fs::read_to_string(&path)
                && let Ok(v) = serde_json::from_str::<Value>(&raw)
            {
                for ptr in ["/source/articleUrl", "/source/previewAssetUrl"] {
                    if let Some(u) = v.pointer(ptr).and_then(Value::as_str) {
                        urls.push(u.to_string());
                    }
                }
            }
        }
    }
    urls.sort();
    urls.dedup();
    let client = http_client(20)?;
    let mut failed = 0usize;
    for (i, u) in urls.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        match client.head(u).send().await {
            Ok(resp) if resp.status().as_u16() < 400 => println!("ok    {} {u}", resp.status()),
            Ok(resp) => {
                eprintln!("FAIL  {} {u}", resp.status());
                failed += 1;
            }
            Err(e) => {
                eprintln!("FAIL  {e} {u}");
                failed += 1;
            }
        }
    }
    if failed > 0 {
        bail!("{failed} source URL(s) failed");
    }
    Ok(())
}

pub async fn check_site(root: &Path) -> Result<()> {
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()?;
    let mut drifts = Vec::new();
    for name in ["f1s-header-light.webp", "f1s-header-dark.webp"] {
        let local_bytes = fs::read(root.join("public/brand").join(name))?;
        let remote_url = format!("https://f1-stories.gr/images/brand/{name}");
        let remote_bytes = client.get(&remote_url).send().await?.bytes().await?;
        let local_hash = hex::encode(Sha256::digest(&local_bytes));
        let remote_hash = hex::encode(Sha256::digest(&remote_bytes));
        if local_hash != remote_hash {
            drifts.push(format!("brand logo {name} differs from {remote_url}"));
        }
    }
    if !drifts.is_empty() {
        for d in &drifts {
            eprintln!("drift: {d}");
        }
        bail!("{} site drift issue(s) found", drifts.len());
    }
    println!("site:check: brand assets in sync with f1-stories.gr");
    Ok(())
}

/* ------------------------------------------------------------------ og image rendering */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderJob {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_path: Option<String>,
    out_file: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderBatch {
    out_dir: String,
    base: String,
    panel_width: u32,
    panel_margin: u32,
    panel_scale: u32,
    jobs: Vec<RenderJob>,
}

pub fn render_og_images(root: &Path, out_dir: &Path, base: &str) -> Result<()> {
    let data_dir = root.join("public/data");
    let manifest: Manifest = parse_manifest(serde_json::from_str(&fs::read_to_string(
        data_dir.join("manifest.json"),
    )?)?)
    .map_err(|e| anyhow::anyhow!(e))?;

    let b64_font = |file: &str| -> Result<String> {
        let bytes = fs::read(root.join("src/assets/fonts").join(file))?;
        Ok(format!(
            "data:font/woff2;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    };
    let text_f = b64_font("ibm-plex-sans-400-600.woff2")?;
    let greek_f = b64_font("ibm-plex-sans-400-600-greek.woff2")?;
    let brand_f = b64_font("barlow-condensed-700.woff2")?;
    let fonts = CardFonts {
        text: &text_f,
        text_greek: &greek_f,
        brand: &brand_f,
    };

    let mut jobs = Vec::new();
    let norm_base = {
        let t = base.trim_end_matches('/');
        if t.is_empty() {
            "/".into()
        } else {
            format!("{t}/")
        }
    };

    for y in &manifest.years {
        for summary in &y.races {
            let rec_path = data_dir.join("races").join(format!("{}.json", summary.id));
            let rec: RaceRecord =
                parse_race_record(serde_json::from_str(&fs::read_to_string(&rec_path)?)?)
                    .map_err(|e| anyhow::anyhow!(e))?;
            let tr: Option<TrackShape> = rec.circuit.track_id.as_deref().and_then(|tid| {
                let p = data_dir.join("tracks").join(format!("{tid}.json"));
                fs::read_to_string(p)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .and_then(|v| parse_track_shape(v).ok())
            });
            jobs.push(RenderJob {
                kind: "og",
                html: Some(og_card_html(Some(&rec), tr.as_ref(), &fonts)),
                page_path: None,
                out_file: out_dir
                    .join("og")
                    .join(rec.season.to_string())
                    .join(format!("{}.png", rec.slug))
                    .to_string_lossy()
                    .into_owned(),
            });
        }
    }
    jobs.push(RenderJob {
        kind: "og",
        html: Some(og_card_html(None, None, &fonts)),
        page_path: None,
        out_file: out_dir.join("og.png").to_string_lossy().into_owned(),
    });

    for y in &manifest.years {
        for lang in EMBED_LANGS {
            jobs.push(RenderJob {
                kind: "panel",
                html: None,
                page_path: Some(season_embed_path(&norm_base, lang, y.year)),
                out_file: out_dir
                    .join(season_image_path("", lang, y.year))
                    .to_string_lossy()
                    .into_owned(),
            });
            for race in &y.races {
                for panel in IMAGE_PANELS {
                    jobs.push(RenderJob {
                        kind: "panel",
                        html: None,
                        page_path: Some(embed_path(
                            &norm_base,
                            lang,
                            race.season,
                            &race.slug,
                            panel,
                        )),
                        out_file: out_dir
                            .join(embed_image_path("", lang, race.season, &race.slug, panel))
                            .to_string_lossy()
                            .into_owned(),
                    });
                }
            }
        }
    }

    let batch = RenderBatch {
        out_dir: out_dir.to_string_lossy().into_owned(),
        base: norm_base,
        panel_width: PANEL_IMAGE_WIDTH,
        panel_margin: PANEL_IMAGE_MARGIN,
        panel_scale: PANEL_IMAGE_SCALE,
        jobs,
    };
    let mut child = Command::new("node")
        .arg(root.join("scripts/render-pngs.mjs"))
        .stdin(Stdio::piped())
        .spawn()
        .context("spawning node scripts/render-pngs.mjs")?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&batch)?)?;
    let status = child.wait()?;
    if !status.success() {
        bail!("render-pngs.mjs exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn parses_pirelli_index_file() {
        let root = repo_root();
        let raw = fs::read_to_string(root.join("data/sources/pirelli-index.json")).unwrap();
        let idx: PirelliIndex = serde_json::from_str(&raw).unwrap();
        assert!(!idx.entries.is_empty());
    }

    #[test]
    fn parses_pirelli_html_fixtures() {
        let root = repo_root();
        let circuits_ref: CircuitsRef = serde_json::from_str(
            &fs::read_to_string(root.join("data/reference/circuits.json")).unwrap(),
        )
        .unwrap();
        let fixtures = root.join("tests/fixtures/pirelli");
        let retrieved = "2026-10-01T00:00:00Z";

        let bh26 = parse_pirelli_preview(
            "https://press.pirelli.com/bh26-preview/",
            &fs::read_to_string(fixtures.join("bh26-preview.html")).unwrap(),
            &circuits_ref.circuits,
            retrieved,
        )
        .expect("bh26-preview should parse");
        assert_eq!(bh26.id, "2026-bh");
        assert_eq!(bh26.season, 2026);
        assert!(bh26.compounds.is_some());

        let az26 = parse_pirelli_preview(
            "https://press.pirelli.com/az26-preview/",
            &fs::read_to_string(fixtures.join("az26-preview.html")).unwrap(),
            &circuits_ref.circuits,
            retrieved,
        )
        .expect("az26-preview should parse");
        assert_eq!(az26.id, "2026-az");
        assert_eq!(az26.season, 2026);

        let bh23 = parse_pirelli_preview(
            "https://press.pirelli.com/bh23-preview/",
            &fs::read_to_string(fixtures.join("bh23-preview.html")).unwrap(),
            &circuits_ref.circuits,
            retrieved,
        )
        .expect("bh23-preview should parse");
        assert_eq!(bh23.id, "2023-bh");

        let az26_race = parse_pirelli_preview(
            "https://press.pirelli.com/az26-race/",
            &fs::read_to_string(fixtures.join("az26-race.html")).unwrap(),
            &circuits_ref.circuits,
            retrieved,
        );
        assert!(az26_race.is_none(), "post-race report is not a preview");
    }
}
