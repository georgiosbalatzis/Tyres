use std::collections::BTreeMap;

use serde::Serialize;

use crate::domain::derived_metrics::{CAR_VIEWS, CarView, Corner, HEAT_STOPS, derive_view};
use crate::domain::format::{RACE_LABEL_ORDER, characteristics_for};
use crate::domain::schema::{
    CharacteristicKey, DataStatus, ManifestRace, PitStopKind, RaceRecord, TrackShape,
};
use crate::domain::url_state::{EmbedLang, EmbedPanel, race_path};
use crate::domain::weekend::Weekend;

use super::circuit_info::circuit_info;
use super::fallback_svg::{car_plan_svg, track_path_d};
use super::html::{escape_html, inline_json, safe_url};
use super::strings::{Strings, fmt_dates, fmt_num, fmt_published, strings};
use super::templates::{Mode, ViewState, fallback_visual, sorted_compounds};
use super::weather::weather_preview;

const DEMAND_VIEWS: [CarView; 4] = [
    CarView::Longitudinal,
    CarView::Lateral,
    CarView::Stress,
    CarView::BrakingTraction,
];

pub const EMBED_MODES: [Mode; 3] = [Mode::Car, Mode::Circuit, Mode::Tyres];

fn nd(t: &Strings) -> String {
    format!(
        r#"<span class="e-nd">{}</span>"#,
        escape_html(t.not_provided)
    )
}

fn compound_row(r: &RaceRecord, t: &Strings) -> String {
    let list = sorted_compounds(r);
    if list.is_empty() {
        return format!(
            r#"<p class="e-compounds e-empty">{}</p>"#,
            escape_html(t.no_compounds)
        );
    }
    let mut items = String::from(r#"<ul class="e-compounds">"#);
    for c in &list {
        let tone = if RACE_LABEL_ORDER.contains(&c.race_label.as_str()) {
            format!("var(--c-{})", c.race_label)
        } else {
            "var(--c-text-2)".to_string()
        };
        items.push_str(&format!(
            r#"<li data-label="{}" style="--tone:{tone}"><span class="e-disc" aria-hidden="true">{}</span><span class="e-compound"><span class="e-compound-label">{}</span> <span class="e-compound-id">{}</span></span></li>"#,
            escape_html(&c.race_label),
            escape_html(&c.compound),
            escape_html(t.compound(&c.race_label)),
            escape_html(&c.compound),
        ));
    }
    items.push_str("</ul>");
    items
}

fn rating_rows(r: &RaceRecord, t: &Strings, keys: &[CharacteristicKey]) -> String {
    let mut items = String::from(r#"<ul class="e-ratings">"#);
    for &key in keys {
        let v = r.characteristics.get(key);
        let v_num = v.unwrap_or(0);
        let heat = match v {
            Some(n) => format!("var(--heat-{n})"),
            None => "transparent".to_string(),
        };
        let val = match v {
            Some(n) => format!(r#"{n}<span class="e-of">/5</span>"#),
            None => nd(t),
        };
        items.push_str(&format!(
            r#"<li style="--v:{v_num};--heat:{heat}"><span class="e-rating-label">{}</span><span class="e-scale" aria-hidden="true"></span><span class="e-rating-value">{val}</span></li>"#,
            escape_html(t.rating(key))
        ));
    }
    items.push_str("</ul>");
    items
}

fn axle_pair(t: &Strings, front: Option<&str>, rear: Option<&str>) -> String {
    let f = match front {
        Some(v) => escape_html(v),
        None => nd(t),
    };
    let r = match rear {
        Some(v) => escape_html(v),
        None => nd(t),
    };
    format!(
        r#"<span class="e-axles"><span class="e-axle">{}</span> <span class="e-fig">{f}</span> <span class="e-axle">{}</span> <span class="e-fig">{r}</span></span>"#,
        escape_html(t.front),
        escape_html(t.rear)
    )
}

pub struct EmbedContext<'a> {
    pub record: &'a RaceRecord,
    pub track: Option<&'a TrackShape>,
    pub weekend: Option<&'a Weekend>,
    pub panel: EmbedPanel,
    pub lang: EmbedLang,
    pub base: &'a str,
    pub site_url: &'a str,
    pub now_ms: i64,
}

fn join_url(site_url: &str, rel: &str) -> String {
    let base = site_url.trim_end_matches('/');
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() {
        format!("{base}/")
    } else {
        format!("{base}/{rel}")
    }
}

fn strip_title_tag(template: &str) -> String {
    if let (Some(start), Some(end)) = (template.find("<title>"), template.find("</title>")) {
        let mut out = String::with_capacity(template.len());
        out.push_str(&template[..start]);
        out.push_str(&template[end + "</title>".len()..]);
        out
    } else {
        template.to_string()
    }
}

struct Shell<'a> {
    lang: EmbedLang,
    panel: &'a str,
    title: String,
    canonical: String,
    site_url: &'a str,
    kicker: &'a str,
    sub: String,
    body: String,
    source: String,
    after: Option<String>,
}

fn embed_document(template: &str, d: Shell<'_>) -> String {
    let t = strings(d.lang);
    let head = format!(
        r#"<title>{} | F1 Stories</title><meta name="robots" content="noindex" /><link rel="canonical" href="{}" />"#,
        escape_html(&d.title),
        escape_html(&d.canonical),
    );
    let site_host = d
        .site_url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let after = d.after.unwrap_or_default();
    let body = format!(
        r#"<div class="e-root" id="dark"><article class="e" data-panel="{}"><header class="e-head"><p class="e-kicker">{}</p><p class="e-race">{}</p></header><div class="e-body">{}</div><footer class="e-foot"><p class="e-source">{}: {}</p><p class="e-brand"><a href="{}" target="_blank" rel="noopener"><span class="e-wordmark">F1 STORIES<span class="e-dot">.</span></span> <span class="e-open">{} ↗</span><span class="e-site" hidden>TYRES · {}</span></a></p></footer></article></div>{after}"#,
        escape_html(d.panel),
        escape_html(d.kicker),
        escape_html(&d.sub),
        d.body,
        escape_html(t.source),
        d.source,
        escape_html(&d.canonical),
        escape_html(t.open),
        escape_html(site_host),
    );
    let out = strip_title_tag(template);
    out.replace(
        r#"<html lang="en-GB">"#,
        &format!(r#"<html lang="{}">"#, d.lang.as_str()),
    )
    .replace("<!--embed:head-->", &head)
    .replace("<!--embed:body-->", &body)
}

#[derive(Serialize)]
struct Embed3dBoot<'a> {
    record: &'a RaceRecord,
    track: Option<&'a TrackShape>,
    lang: &'a str,
}

pub fn render_embed(template: &str, ctx: &EmbedContext<'_>) -> String {
    let r = ctx.record;
    let t = strings(ctx.lang);
    let full = join_url(ctx.site_url, &race_path("", r.season, &r.slug));

    let body = match ctx.panel {
        EmbedPanel::CircuitInfo => circuit_info(r, ctx.track, ctx.base, ctx.lang),
        EmbedPanel::Weather => weather_preview(ctx.weekend, "Europe/Athens", ctx.now_ms),
        EmbedPanel::Compounds => compound_row(r, t),
        EmbedPanel::ThreeD => {
            let view = ViewState::default();
            let mut mode_btns = String::new();
            for m in EMBED_MODES {
                let pressed = m == view.mode;
                mode_btns.push_str(&format!(
                    r#"<button type="button" class="e-mode" data-mode="{}" aria-pressed="{pressed}">{}</button>"#,
                    m.as_str(),
                    escape_html(t.embed_mode(m.as_str())),
                ));
            }
            format!(
                r#"<div class="e-modes" role="group" aria-label="{}">{mode_btns}</div><div class="canvas-host e-stage" id="canvas-host"><div class="fallback" id="r-fallback">{}</div><p class="e-load" id="e-load" hidden><button type="button" class="e-load-btn" id="load-3d">{}</button><span class="e-load-note" id="e-load-note">{}</span></p><button type="button" class="tool e-reset" id="e-reset" aria-label="{}" hidden><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4.5 8.5A6 6 0 1 1 5 13.5M4.5 3.5v5h5" /></svg></button></div><p class="e-credit"><a href="https://sketchfab.com/3d-models/low-poly-f1-0ac02bfa81f64549be15acaa78f36f29" target="_blank" rel="noopener external">{}</a></p><div class="e-readout" id="r-readout" aria-live="polite">{}</div>"#,
                escape_html(t.modes_label),
                fallback_visual(r, ctx.track, &view),
                escape_html(t.load_3d),
                escape_html(t.load_note),
                escape_html(t.reset),
                escape_html(t.model_credit),
                embed_readout(r, ctx.track, ctx.lang, view.mode, view.car_view),
            )
        }
        EmbedPanel::Car => {
            let mut items = String::from(r#"<ul class="e-demand">"#);
            for key in DEMAND_VIEWS {
                let view = derive_view(r, key);
                let digits = if key == CarView::Longitudinal { 1 } else { 0 };
                let fmt_corner = |c: Corner| match view.corners.get(c).intensity {
                    None => nd(t),
                    Some(v) => format!(
                        r#"{}<span class="e-of">/5</span>"#,
                        escape_html(&fmt_num(ctx.lang, Some(1.0 + 4.0 * v), digits, "").unwrap())
                    ),
                };
                let title = t.demand_view(key);
                let plan_lbl = t.plan_label(title);
                items.push_str(&format!(
                    r#"<li><p class="e-demand-title">{}</p>{}<div class="e-demand-text"><p class="e-demand-row"><span class="e-axle">{}</span> <span class="e-fig">{}</span></p><p class="e-demand-row"><span class="e-axle">{}</span> <span class="e-fig">{}</span></p></div></li>"#,
                    escape_html(title),
                    car_plan_svg(Some(&view), Some(&plan_lbl)),
                    escape_html(t.front),
                    fmt_corner(Corner::FL),
                    escape_html(t.rear),
                    fmt_corner(Corner::RL),
                ));
            }
            items.push_str("</ul>");
            format!(
                r#"{items}<p class="e-legend" aria-hidden="true"><span>{}</span><span class="e-legend-bar" style="background:linear-gradient(90deg,{})"></span><span>{}</span></p><p class="e-derived">{} <a href="{}" target="_blank" rel="noopener">{} ↗</a></p>"#,
                escape_html(t.low),
                HEAT_STOPS.join(","),
                escape_html(t.high),
                escape_html(t.derived),
                escape_html(&full),
                escape_html(t.method),
            )
        }
        EmbedPanel::Demands => {
            let keys = characteristics_for(r);
            format!(
                r#"<p class="e-caption">{}</p>{}"#,
                escape_html(t.rating_scale),
                rating_rows(r, t, &keys)
            )
        }
        EmbedPanel::Setup => {
            let s = &r.setup;
            let psi = |v: Option<f64>, prefix: &str| {
                v.map(|x| format!("{prefix}{} psi", fmt_num(ctx.lang, Some(x), 1, "").unwrap()))
            };
            let show_running = !(s.expected_running_pressure_psi.is_none() && r.season < 2026);
            let running_html = if show_running {
                let f = psi(
                    s.expected_running_pressure_psi
                        .as_ref()
                        .and_then(|x| x.front),
                    "≥ ",
                );
                let rr = psi(
                    s.expected_running_pressure_psi
                        .as_ref()
                        .and_then(|x| x.rear),
                    "≥ ",
                );
                format!(
                    r#"<div class="e-pair"><dt>{}</dt><dd>{}</dd></div>"#,
                    escape_html(t.running_pressure),
                    axle_pair(t, f.as_deref(), rr.as_deref())
                )
            } else {
                String::new()
            };
            let mf = psi(
                s.minimum_starting_pressure_psi
                    .as_ref()
                    .and_then(|x| x.front),
                "",
            );
            let mr = psi(
                s.minimum_starting_pressure_psi
                    .as_ref()
                    .and_then(|x| x.rear),
                "",
            );
            let cf = fmt_num(
                ctx.lang,
                s.camber_limit_deg.as_ref().and_then(|x| x.front),
                2,
                "°",
            );
            let cr = fmt_num(
                ctx.lang,
                s.camber_limit_deg.as_ref().and_then(|x| x.rear),
                2,
                "°",
            );
            format!(
                r#"<p class="e-caption">{}</p><dl class="e-pairs"><div class="e-pair"><dt>{}<span class="e-note">{}</span></dt><dd>{}</dd></div>{running_html}<div class="e-pair"><dt>{}</dt><dd>{}</dd></div></dl>"#,
                escape_html(t.slick),
                escape_html(t.min_pressure),
                escape_html(t.min_pressure_note),
                axle_pair(t, mf.as_deref(), mr.as_deref()),
                escape_html(t.camber),
                axle_pair(t, cf.as_deref(), cr.as_deref()),
            )
        }
        EmbedPanel::Circuit => {
            let c = &r.circuit;
            let row = |label: &str, value: Option<&str>, note: Option<&str>| {
                let val_html = match value {
                    Some(v) => {
                        let n = match note {
                            Some(nt) if !nt.is_empty() => {
                                format!(r#"<span class="e-note">{}</span>"#, escape_html(nt))
                            }
                            _ => String::new(),
                        };
                        format!("{}{n}", escape_html(v))
                    }
                    None => nd(t),
                };
                format!(
                    r#"<div class="e-fact"><dt>{}</dt> <dd>{val_html}</dd></div>"#,
                    escape_html(label)
                )
            };
            let map_html = match ctx.track {
                Some(tr) => {
                    let p = track_path_d(tr, 1000.0);
                    format!(
                        r#"<svg class="e-map" viewBox="{}" preserveAspectRatio="xMidYMid meet" role="img" aria-label="{}"><path d="{}" class="e-map-casing"/><path d="{}" class="e-map-line"/></svg>"#,
                        escape_html(&p.view_box),
                        escape_html(c.name.as_deref().unwrap_or(&r.race.name)),
                        escape_html(&p.d),
                        escape_html(&p.d),
                    )
                }
                None => format!(
                    r#"<p class="e-map e-empty">{}</p>"#,
                    escape_html(t.no_track)
                ),
            };
            let len = fmt_num(ctx.lang, c.length_km, 3, " km");
            let laps = c.laps.map(|v| v.to_string());
            let dist = fmt_num(ctx.lang, c.race_distance_km, 3, " km");
            let pit = c
                .pit_stop_loss
                .as_ref()
                .and_then(|p| fmt_num(ctx.lang, Some(p.seconds), 1, " s"));
            let pit_note = c
                .pit_stop_loss
                .as_ref()
                .filter(|p| p.kind != PitStopKind::Unspecified)
                .and_then(|p| t.pit_kind(p.kind));
            let lr_note = c
                .lap_record
                .as_ref()
                .map(|lr| format!("{}, {}", lr.driver, lr.year));

            format!(
                r#"{map_html}<dl class="e-facts">{}{}{}{}{}</dl>"#,
                row(t.length, len.as_deref(), None),
                row(t.laps, laps.as_deref(), None),
                row(t.distance, dist.as_deref(), None),
                row(t.pit_loss, pit.as_deref(), pit_note),
                row(
                    t.lap_record,
                    c.lap_record.as_ref().map(|lr| lr.time.as_str()),
                    lr_note.as_deref(),
                ),
            )
        }
        EmbedPanel::Summary => {
            let mut top: Vec<CharacteristicKey> = characteristics_for(r)
                .into_iter()
                .filter(|&k| r.characteristics.get(k).is_some())
                .collect();
            // Rust slice::sort_by is stable, preserving Pirelli's order on ties.
            top.sort_by(|&a, &b| {
                r.characteristics
                    .get(b)
                    .unwrap_or(0)
                    .cmp(&r.characteristics.get(a).unwrap_or(0))
            });
            top.truncate(3);

            let mut venue_parts = Vec::new();
            if let Some(n) = r.circuit.name.as_deref().filter(|s| !s.is_empty()) {
                venue_parts.push(n.to_string());
            }
            if let Some(d) = fmt_dates(ctx.lang, &r.race) {
                venue_parts.push(d);
            }
            let venue = if venue_parts.is_empty() {
                t.not_provided.to_string()
            } else {
                venue_parts.join(" · ")
            };
            let p = r.setup.minimum_starting_pressure_psi.as_ref();
            let pf = p
                .and_then(|x| x.front)
                .map(|v| format!("{} psi", fmt_num(ctx.lang, Some(v), 1, "").unwrap()));
            let pr = p
                .and_then(|x| x.rear)
                .map(|v| format!("{} psi", fmt_num(ctx.lang, Some(v), 1, "").unwrap()));
            format!(
                r#"<div class="e-identity"><p class="e-title">{}</p><p class="e-venue">{}</p></div>{}<p class="e-caption">{} <span class="e-caption-aside">{}</span></p>{}<dl class="e-pairs e-pairs-inline"><div class="e-pair"><dt>{}</dt><dd>{}</dd></div></dl>"#,
                escape_html(&r.race.name),
                escape_html(&venue),
                compound_row(r, t),
                escape_html(t.top_demands),
                escape_html(t.rating_scale),
                rating_rows(r, t, &top),
                escape_html(t.min_pressure_short),
                axle_pair(t, pf.as_deref(), pr.as_deref()),
            )
        }
    };

    let published = fmt_published(ctx.lang, r.source.published_at.as_deref());
    let pub_part = match published {
        Some(p) => format!(" · {}", escape_html(&p)),
        None => String::new(),
    };
    let source = format!(
        r#"<a href="{}" target="_blank" rel="noopener external">Pirelli</a>{pub_part} · <span class="e-status" data-status="{}">{}</span>"#,
        escape_html(safe_url(Some(&r.source.article_url))),
        r.validation.status.as_str(),
        escape_html(t.status(r.validation.status))
    );
    let sub = format!(
        "{}{}{}",
        r.round
            .map(|n| format!("{} · ", t.round(n)))
            .unwrap_or_default(),
        r.season,
        if ctx.panel == EmbedPanel::Summary {
            String::new()
        } else {
            format!(" · {}", r.race.name)
        }
    );
    let after = if ctx.panel == EmbedPanel::ThreeD {
        let payload = inline_json(&Embed3dBoot {
            record: r,
            track: ctx.track,
            lang: ctx.lang.as_str(),
        });
        Some(format!(
            r#"<script type="application/json" id="boot">{payload}</script>"#
        ))
    } else {
        None
    };

    embed_document(
        template,
        Shell {
            lang: ctx.lang,
            panel: ctx.panel.as_str(),
            title: format!("{}: {} {}", t.panel(ctx.panel), r.race.name, r.season),
            canonical: full,
            site_url: ctx.site_url,
            kicker: t.panel(ctx.panel),
            sub,
            body,
            source,
            after,
        },
    )
}

/* ------------------------------------------------------------------ season strip */

fn compound_number(id: &str) -> Option<u32> {
    let rest = id.strip_prefix('C')?;
    if !rest.is_empty() && rest.len() <= 2 && rest.chars().all(|c| c.is_ascii_digit()) {
        rest.parse().ok()
    } else {
        None
    }
}

pub fn season_strip(races: &[ManifestRace], lang: EmbedLang, current_id: Option<&str>) -> String {
    let t = strings(lang);
    let mut list = races.to_vec();
    list.sort_by(|a, b| {
        a.round
            .unwrap_or(99)
            .cmp(&b.round.unwrap_or(99))
            .then_with(|| {
                a.start_date
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.start_date.as_deref().unwrap_or(""))
            })
    });
    let ids: Vec<&str> = list
        .iter()
        .flat_map(|r| {
            r.compounds
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|c| c.compound.as_str())
        })
        .collect();
    if ids.is_empty() {
        return format!(r#"<p class="ss-empty">{}</p>"#, escape_html(t.no_compounds));
    }
    let nums: Vec<u32> = ids.iter().filter_map(|id| compound_number(id)).collect();
    let mut rows: Vec<String> = Vec::new();
    if let (Some(&min_n), Some(&max_n)) = (nums.iter().min(), nums.iter().max()) {
        for n in min_n..=max_n {
            rows.push(format!("C{n}"));
        }
    }
    let mut extras: Vec<String> = ids
        .iter()
        .filter(|id| compound_number(id).is_none())
        .map(|s| (*s).to_string())
        .collect();
    extras.sort();
    extras.dedup();
    rows.extend(extras);

    let mut header_cells = String::new();
    for r in &list {
        let is_cur = current_id == Some(r.id.as_str());
        let cur_cls = if is_cur { r#" class="is-current""# } else { "" };
        let cur_aria = if is_cur {
            r#" aria-current="true""#
        } else {
            ""
        };
        let round_txt = match r.round {
            Some(n) => format!("R{n}"),
            None => "–".to_string(),
        };
        let np_suffix = if r.compounds.is_some() {
            String::new()
        } else {
            format!(", {}", t.not_provided)
        };
        header_cells.push_str(&format!(
            r#"<th scope="col"{cur_cls}{cur_aria}><span aria-hidden="true">{round_txt}</span><span class="visually-hidden">{}{np_suffix}</span></th>"#,
            escape_html(&r.name)
        ));
    }

    let mut body_rows = String::new();
    for id in &rows {
        let mut cells = String::new();
        for r in &list {
            let cur_cls = if current_id == Some(r.id.as_str()) {
                r#" class="is-current""#
            } else {
                ""
            };
            let c = r
                .compounds
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .find(|x| &x.compound == id);
            let inner = match c {
                Some(comp) => {
                    let lbl = t.compound(&comp.race_label);
                    format!(
                        r#"<span class="ss-mark" data-label="{}" title="{}: {} {}"><span class="visually-hidden">{}</span></span>"#,
                        escape_html(&comp.race_label),
                        escape_html(&r.name),
                        escape_html(id),
                        escape_html(lbl),
                        escape_html(lbl),
                    )
                }
                None => String::new(),
            };
            cells.push_str(&format!("<td{cur_cls}>{inner}</td>"));
        }
        body_rows.push_str(&format!(
            r#"<tr><th scope="row">{}</th>{cells}</tr>"#,
            escape_html(id)
        ));
    }

    let mut legend = String::new();
    for l in ["hard", "medium", "soft"] {
        legend.push_str(&format!(
            r#"<span><span class="ss-mark" data-label="{l}"></span>{}</span>"#,
            escape_html(t.compound(l))
        ));
    }

    format!(
        r#"<div class="ss-scroll" style="--rows:{}"><table class="ss" style="--cols:{}"><caption class="visually-hidden">{}</caption><thead><tr><th scope="col" class="ss-corner"><span class="visually-hidden">{}</span></th>{header_cells}</tr></thead><tbody>{body_rows}</tbody></table></div><p class="ss-legend" aria-hidden="true">{legend}</p>"#,
        rows.len(),
        list.len(),
        escape_html(&t.season_title(list[0].season)),
        escape_html(t.compound_col),
    )
}

pub struct SeasonEmbedContext<'a> {
    pub season: i32,
    pub races: &'a [ManifestRace],
    pub lang: EmbedLang,
    pub base: &'a str,
    pub site_url: &'a str,
}

pub fn render_season_embed(template: &str, ctx: &SeasonEmbedContext<'_>) -> String {
    let t = strings(ctx.lang);
    let mut counts: BTreeMap<DataStatus, usize> = BTreeMap::new();
    for r in ctx.races {
        *counts.entry(r.status).or_insert(0) += 1;
    }
    let mut sorted = ctx.races.to_vec();
    sorted.sort_by(|a, b| b.round.unwrap_or(0).cmp(&a.round.unwrap_or(0)));
    let canonical = match sorted.first() {
        Some(latest) => join_url(ctx.site_url, &race_path("", latest.season, &latest.slug)),
        None => ctx.site_url.to_string(),
    };
    let status_summary = counts
        .into_iter()
        .map(|(s, n)| format!("{n} {}", t.status_short(s)))
        .collect::<Vec<_>>()
        .join(", ");

    embed_document(
        template,
        Shell {
            lang: ctx.lang,
            panel: "season",
            title: t.season_title(ctx.season),
            canonical,
            site_url: ctx.site_url,
            kicker: t.season_panel,
            sub: t.season_title(ctx.season),
            body: format!(
                r#"<p class="e-caption">{}</p>{}"#,
                escape_html(&t.rounds_note(ctx.races.len())),
                season_strip(ctx.races, ctx.lang, None),
            ),
            source: format!(
                "{} · {}",
                escape_html(t.previews),
                escape_html(&status_summary)
            ),
            after: None,
        },
    )
}

/* ------------------------------------------------------------------ 3D embed readout */

pub fn embed_readout(
    r: &RaceRecord,
    track: Option<&TrackShape>,
    lang: EmbedLang,
    mode: Mode,
    car_view: CarView,
) -> String {
    let t = strings(lang);
    let nd2 = nd(t);
    if mode == Mode::Car {
        let d = derive_view(r, car_view);
        let p = r.setup.minimum_starting_pressure_psi.as_ref();
        let shown = |corner: Corner, psi: Option<f64>| {
            if car_view == CarView::Pressures {
                match psi {
                    None => nd2.clone(),
                    Some(v) => format!(
                        r#"{}<span class="e-of"> psi</span>"#,
                        escape_html(&fmt_num(lang, Some(v), 1, "").unwrap())
                    ),
                }
            } else {
                match d.corners.get(corner).intensity {
                    None => nd2.clone(),
                    Some(v) => {
                        let digits = if car_view == CarView::Longitudinal {
                            1
                        } else {
                            0
                        };
                        format!(
                            r#"{}<span class="e-of">/5</span>"#,
                            escape_html(&fmt_num(lang, Some(1.0 + 4.0 * v), digits, "").unwrap())
                        )
                    }
                }
            }
        };
        let mut chips = String::new();
        for v in CAR_VIEWS {
            let pressed = v == car_view;
            chips.push_str(&format!(
                r#"<button type="button" class="e-chip" data-view="{}" aria-pressed="{pressed}">{}</button>"#,
                v.as_str(),
                escape_html(t.demand_view(v))
            ));
        }
        let derived_text = if car_view == CarView::Pressures {
            format!("{}. {}.", t.min_pressure, t.min_pressure_note)
        } else {
            t.derived.to_string()
        };
        return format!(
            r#"<div class="e-chips" role="group" aria-label="{}">{chips}</div><p class="e-values"><span class="e-axle">{}</span> <span class="e-fig">{}</span> <span class="e-axle">{}</span> <span class="e-fig">{}</span></p><p class="e-derived">{}</p>"#,
            escape_html(t.views_label),
            escape_html(t.front),
            shown(Corner::FL, p.and_then(|x| x.front)),
            escape_html(t.rear),
            shown(Corner::RL, p.and_then(|x| x.rear)),
            escape_html(&derived_text),
        );
    }
    if mode == Mode::Circuit {
        let c = &r.circuit;
        let mut parts = Vec::new();
        if let Some(n) = c.name.as_deref().filter(|s| !s.is_empty()) {
            parts.push(n.to_string());
        }
        if let Some(l) = fmt_num(lang, c.length_km, 3, " km") {
            parts.push(l);
        }
        if let Some(laps) = c.laps {
            parts.push(t.laps2(laps));
        }
        let line = if parts.is_empty() {
            t.not_provided.to_string()
        } else {
            parts.join(" · ")
        };
        let derived = match track {
            Some(tr) => t.outline(&tr.source.name, &tr.source.license),
            None => t.no_track.to_string(),
        };
        return format!(
            r#"<p class="e-line">{}</p><p class="e-values"></p><p class="e-derived">{}</p>"#,
            escape_html(&line),
            escape_html(&derived),
        );
    }
    let list = sorted_compounds(r);
    let line = if list.is_empty() {
        t.no_compounds.to_string()
    } else {
        list.iter()
            .map(|c| format!("{} {}", c.compound, t.compound(&c.race_label)))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    format!(
        r#"<p class="e-line">{}</p><p class="e-values"></p><p class="e-derived">{}</p>"#,
        escape_html(&line),
        escape_html(t.tyres_note),
    )
}
