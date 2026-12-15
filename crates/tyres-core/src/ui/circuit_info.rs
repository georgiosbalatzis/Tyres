use std::sync::LazyLock;

use serde::Deserialize;

use crate::domain::schema::{RaceRecord, TrackShape};
use crate::domain::url_state::EmbedLang;

use super::fallback_svg::circuit_svg;
use super::html::{escape_html, safe_url};
use super::strings::{Strings, fmt_num, region_name, strings};

#[derive(Debug, Deserialize)]
struct CircuitHistoryFile {
    circuits: Vec<CircuitHistoryEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CircuitHistoryEntry {
    track_id: String,
    first_grand_prix: i32,
    source_url: String,
}

static CIRCUIT_HISTORY: LazyLock<CircuitHistoryFile> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../data/reference/circuit-history.json"
    ))
    .expect("embedded circuit-history.json must be valid JSON")
});

fn icon_path(kind: &str) -> &'static str {
    match kind {
        "length" => "M5 19 3 16 10 4h7l3 3-5 7h4l2 3-3 3H6Z",
        "debut" => {
            "M7 3h10v7a5 5 0 0 1-10 0ZM7 5H3v3a4 4 0 0 0 4 4m10-7h4v3a4 4 0 0 1-4 4m-5 3v5m-4 1h8"
        }
        "record" => "M9 2h6m-3 0v3m6 1 2-2M12 9v5l3 2M21 14a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z",
        "laps" => "M4 22V3m0 1c6-4 10 4 16 0v12c-6 4-10-4-16 0m5-13v12m6-11v12M4 10c6-4 10 4 16 0",
        "distance" => {
            "M20 9c0 6-8 13-8 13S4 15 4 9a8 8 0 1 1 16 0ZM15 9a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z"
        }
        _ => "",
    }
}

fn fact(
    t: &Strings,
    icon: &str,
    label: &str,
    value: Option<&str>,
    unit: &str,
    note: Option<&str>,
) -> String {
    let missing_cls = if value.is_none() { " is-missing" } else { "" };
    let val_text = value.unwrap_or(t.not_provided);
    let unit_html = if value.is_some() && !unit.is_empty() {
        format!(
            r#"<span class="circuit-fact-unit">{}</span>"#,
            escape_html(unit)
        )
    } else {
        String::new()
    };
    let note_html = match note {
        Some(n) if !n.is_empty() => {
            format!(
                r#"<span class="circuit-fact-note">{}</span>"#,
                escape_html(n)
            )
        }
        _ => String::new(),
    };
    format!(
        r#"<div class="circuit-fact{missing_cls}" data-circuit-fact="{icon}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="{}" /></svg><div><dt>{}</dt><dd><span class="circuit-fact-value">{}</span>{unit_html}{note_html}</dd></div></div>"#,
        icon_path(icon),
        escape_html(label),
        escape_html(val_text)
    )
}

pub fn circuit_info(
    r: &RaceRecord,
    track: Option<&TrackShape>,
    base: &str,
    lang: EmbedLang,
) -> String {
    let t = strings(lang);
    let c = &r.circuit;
    let debut = c.track_id.as_deref().and_then(|tid| {
        CIRCUIT_HISTORY
            .circuits
            .iter()
            .find(|entry| entry.track_id == tid)
    });
    let flag_html = match r.race.country_code.as_deref() {
        Some(cc) if cc.len() == 2 && cc.chars().all(|ch| ch.is_ascii_uppercase()) => {
            let lower = cc.to_lowercase();
            let alt = region_name(lang, cc);
            format!(
                r#"<img class="circuit-flag" src="{}images/flags/{lower}.svg" width="80" height="60" alt="{}" />"#,
                escape_html(base),
                escape_html(&alt)
            )
        }
        _ => String::new(),
    };
    let title = c.name.as_deref().unwrap_or(&r.race.name);
    let loc_html = match r.race.location.as_deref() {
        Some(loc) if !loc.is_empty() => format!("<p>{}</p>", escape_html(loc)),
        _ => String::new(),
    };
    let map_html = match track {
        Some(tr) => {
            let lbl = t.ci_outline_label(title);
            circuit_svg(Some(tr), c.name.as_deref(), Some(&lbl))
        }
        None => format!(
            r#"<div class="plate"><p>{}</p></div>"#,
            escape_html(t.no_track)
        ),
    };

    let len_val = fmt_num(lang, c.length_km, 3, "");
    let debut_val = debut.map(|d| d.first_grand_prix.to_string());
    let record_note = c
        .lap_record
        .as_ref()
        .map(|lr| format!("{} ({})", lr.driver, lr.year));
    let laps_val = c.laps.map(|l| l.to_string());
    let dist_val = fmt_num(lang, c.race_distance_km, 3, "");

    let history_src = match debut {
        Some(d) => format!(
            r#"<a href="{}" target="_blank" rel="noopener external">{}</a>"#,
            escape_html(safe_url(Some(&d.source_url))),
            escape_html(t.ci_history_source)
        ),
        None => String::new(),
    };
    let track_src = match track {
        Some(tr) => format!(
            r#"<span>{} <a href="{}" target="_blank" rel="noopener external">{}</a> ({})</span>"#,
            escape_html(t.ci_outline_lead),
            escape_html(safe_url(Some(&tr.source.url))),
            escape_html(&tr.source.name),
            escape_html(&tr.source.license)
        ),
        None => String::new(),
    };

    format!(
        r#"<header class="circuit-info-header">{flag_html}<div><h2 id="circuit-info-title">{}</h2>{loc_html}</div></header><div class="circuit-info-layout"><figure class="circuit-map">{map_html}<figcaption>{}</figcaption></figure><dl class="circuit-facts">{}{}{}{}{}</dl></div><footer class="circuit-info-sources"><a href="{}" target="_blank" rel="noopener external">{}</a>{history_src}{track_src}</footer>"#,
        escape_html(title),
        escape_html(t.ci_map_note),
        fact(t, "length", t.length, len_val.as_deref(), "km", None),
        fact(
            t,
            "debut",
            t.ci_first_gp,
            debut_val.as_deref(),
            "",
            debut.map(|_| t.ci_first_gp_note)
        ),
        fact(
            t,
            "record",
            t.lap_record,
            c.lap_record.as_ref().map(|lr| lr.time.as_str()),
            "",
            record_note.as_deref()
        ),
        fact(t, "laps", t.laps, laps_val.as_deref(), "", None),
        fact(t, "distance", t.distance, dist_val.as_deref(), "km", None),
        escape_html(safe_url(Some(&r.source.article_url))),
        escape_html(t.ci_facts_source),
    )
}
