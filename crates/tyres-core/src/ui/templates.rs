use serde::{Deserialize, Serialize};

use crate::domain::derived_metrics::{
    CAR_VIEWS, CORNERS, CarView, Corner, HEAT_STOPS, derive_view, heat_colour,
};
use crate::domain::format::{characteristics_for, compound_css_var, race_label_rank};
use crate::domain::schema::{
    Compound, Manifest, PitStopKind, ProvenanceGroup, ProvenanceMethod, RaceRecord, TrackShape,
};
use crate::domain::selection::{all_races, neighbours};
use crate::domain::url_state::{EmbedLang, EmbedPanel, race_path};

use super::fallback_svg::{car_plan_svg, circuit_svg};
use super::html::{escape_html, safe_url};
use super::strings::{
    PAGE_ARIA_CAR_VIEWS, PAGE_ARIA_TYRES, PAGE_BAND_PREVIEW, PAGE_CREDITS_DISCLAIMER,
    PAGE_CREDITS_SOURCES, PAGE_DERIVED_LABEL, PAGE_DERIVED_NOTE, PAGE_NO_OUTLINE,
    PAGE_RATINGS_LINK, PAGE_SCOPE_NEXT, PAGE_SCOPE_PREV, STRINGS_EL, fmt_dates, fmt_distance_km,
    fmt_num, fmt_published, fmt_published_time, page_corner_label, page_rating_explain,
    page_status_explain,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[serde(rename = "car")]
    Car,
    #[serde(rename = "circuit")]
    Circuit,
    #[serde(rename = "circuit-info")]
    CircuitInfo,
    #[serde(rename = "weather")]
    Weather,
    #[serde(rename = "tyres")]
    Tyres,
    #[serde(rename = "data")]
    Data,
}

impl Mode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Car => "car",
            Self::Circuit => "circuit",
            Self::CircuitInfo => "circuit-info",
            Self::Weather => "weather",
            Self::Tyres => "tyres",
            Self::Data => "data",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "car" => Some(Self::Car),
            "circuit" => Some(Self::Circuit),
            "circuit-info" => Some(Self::CircuitInfo),
            "weather" => Some(Self::Weather),
            "tyres" => Some(Self::Tyres),
            "data" => Some(Self::Data),
            _ => None,
        }
    }
}

pub const MODES: [Mode; 6] = [
    Mode::Car,
    Mode::Circuit,
    Mode::CircuitInfo,
    Mode::Weather,
    Mode::Tyres,
    Mode::Data,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewState {
    pub mode: Mode,
    pub car_view: CarView,
    pub corner: Option<Corner>,
    pub compound: Option<String>,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            mode: Mode::Car,
            car_view: CarView::Longitudinal,
            corner: None,
            compound: None,
        }
    }
}

pub fn sorted_compounds(r: &RaceRecord) -> Vec<Compound> {
    let mut list = r.compounds.clone().unwrap_or_default();
    list.sort_by_key(|c| race_label_rank(&c.race_label));
    list
}

fn num_el(v: Option<f64>, digits: usize, unit: &str) -> String {
    fmt_num(EmbedLang::El, v, digits, unit).unwrap_or_else(|| STRINGS_EL.not_provided.to_string())
}

fn psi_el(v: Option<f64>, prefix: &str) -> String {
    match v {
        None => STRINGS_EL.not_provided.to_string(),
        Some(x) => format!(
            "{prefix}{} psi",
            fmt_num(EmbedLang::El, Some(x), 1, "").unwrap()
        ),
    }
}

/* ------------------------------------------------------------------ identity & band */

pub fn identity(r: &RaceRecord) -> String {
    let mut parts = Vec::new();
    if let Some(n) = r.circuit.name.as_deref().filter(|s| !s.is_empty()) {
        parts.push(n.to_string());
    }
    if let Some(l) = r.race.location.as_deref().filter(|s| !s.is_empty()) {
        parts.push(l.to_string());
    }
    if let Some(d) = fmt_dates(EmbedLang::El, &r.race) {
        parts.push(d);
    }
    let meta = if parts.is_empty() {
        String::new()
    } else {
        format!(
            r#"<p class="hero-meta">{}</p>"#,
            escape_html(&parts.join(" · "))
        )
    };
    format!(
        r#"<h2 id="race-title" class="hero-subtitle">{}</h2>{meta}"#,
        escape_html(&r.race.name)
    )
}

pub fn band(r: &RaceRecord) -> String {
    let sep = r#"<span class="signal-sep" aria-hidden="true"></span>"#;
    let round_html = match r.round {
        Some(n) => format!("{sep}<span>{}</span>", escape_html(&STRINGS_EL.round(n))),
        None => String::new(),
    };
    format!(
        r#"<span class="signal-live">{PAGE_BAND_PREVIEW} · Σεζόν {}</span>{round_html}{sep}<span data-status="{}">{}</span>"#,
        r.season,
        r.validation.status.as_str(),
        escape_html(STRINGS_EL.status(r.validation.status))
    )
}

/* ------------------------------------------------------------------ specs */

fn spec(label: &str, value: &str, unit: Option<&str>, note: Option<&str>, id: &str) -> String {
    let missing = value == STRINGS_EL.not_provided;
    let missing_cls = if missing { " is-missing" } else { "" };
    let fig_attr = if id.is_empty() {
        String::new()
    } else {
        format!(r#" data-figure="{id}""#)
    };
    let unit_html = match unit {
        Some(u) if !missing && !u.is_empty() => {
            format!(r#"<span class="unit">{}</span>"#, escape_html(u))
        }
        _ => String::new(),
    };
    let note_html = match note {
        Some(n) if !n.is_empty() => format!(r#"<span class="spec-note">{}</span>"#, escape_html(n)),
        _ => String::new(),
    };
    format!(
        r#"<div class="spec{missing_cls}"><dt>{}</dt><dd><span class="figure"{fig_attr}>{}</span>{unit_html}{note_html}</dd></div>"#,
        escape_html(label),
        escape_html(value)
    )
}

pub fn specs(r: &RaceRecord) -> String {
    let c = &r.circuit;
    let list = sorted_compounds(r);
    let comp_missing = if list.is_empty() { " is-missing" } else { "" };
    let comp_body = if list.is_empty() {
        format!(r#"<span class="figure">{}</span>"#, STRINGS_EL.not_provided)
    } else {
        let mut items = String::from(r#"<ul class="mini-compounds">"#);
        for x in &list {
            items.push_str(&format!(
                r#"<li data-label="{}" style="--tone:{}"><span class="mini-disc" aria-hidden="true"></span><span class="mini-text"><span class="mini-label">{}</span> {}</span></li>"#,
                escape_html(&x.race_label),
                compound_css_var(&x.race_label),
                escape_html(STRINGS_EL.compound(&x.race_label)),
                escape_html(&x.compound)
            ));
        }
        items.push_str("</ul>");
        items
    };
    let laps_str = c
        .laps
        .map(|v| v.to_string())
        .unwrap_or_else(|| STRINGS_EL.not_provided.to_string());
    let pit_val = c
        .pit_stop_loss
        .as_ref()
        .map(|p| num_el(Some(p.seconds), 1, ""))
        .unwrap_or_else(|| STRINGS_EL.not_provided.to_string());
    let pit_note = c
        .pit_stop_loss
        .as_ref()
        .and_then(|p| STRINGS_EL.pit_kind(p.kind));
    let lr_val = c
        .lap_record
        .as_ref()
        .map(|lr| lr.time.as_str())
        .unwrap_or(STRINGS_EL.not_provided);
    let lr_note = c
        .lap_record
        .as_ref()
        .map(|lr| format!("{}, {}", lr.driver, lr.year));

    format!(
        r#"<dl class="spec-list"><div class="spec spec-compounds{comp_missing}"><dt>{}</dt><dd>{comp_body}</dd></div>{}{}{}{}{}</dl>"#,
        escape_html(STRINGS_EL.panel(EmbedPanel::Compounds)),
        spec(
            STRINGS_EL.length,
            &num_el(c.length_km, 3, ""),
            Some("km"),
            None,
            "length"
        ),
        spec(STRINGS_EL.laps, &laps_str, None, None, "laps"),
        spec(
            STRINGS_EL.distance,
            &fmt_distance_km(EmbedLang::El, c.race_distance_km),
            Some("km"),
            None,
            "distance"
        ),
        spec(STRINGS_EL.pit_loss, &pit_val, Some("s"), pit_note, "pit"),
        spec(STRINGS_EL.lap_record, lr_val, None, lr_note.as_deref(), ""),
    )
}

/* ------------------------------------------------------------------ ratings */

pub fn ratings(r: &RaceRecord) -> String {
    let keys = characteristics_for(r);
    let mut rows = String::new();
    let mut explain_rows = String::new();
    for key in keys {
        let v = r.characteristics.get(key);
        let missing_cls = if v.is_none() { " is-missing" } else { "" };
        let v_num = v.unwrap_or(0);
        let heat = match v {
            Some(n) => format!("var(--heat-{n})"),
            None => "transparent".to_string(),
        };
        let val_html = match v {
            Some(n) => format!(r#"{n}<span class="of"> / 5</span>"#),
            None => format!(r#"<span class="nd">{}</span>"#, STRINGS_EL.not_provided),
        };
        let lbl = STRINGS_EL.rating(key);
        rows.push_str(&format!(
            r#"<li class="rating{missing_cls}" style="--v:{v_num};--heat:{heat}"><span class="rating-label">{}</span><span class="scale" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span><span class="rating-value">{val_html}</span></li>"#,
            escape_html(lbl)
        ));
        explain_rows.push_str(&format!(
            "<dt>{}</dt><dd>{}</dd>",
            escape_html(lbl),
            escape_html(page_rating_explain(key))
        ));
    }
    format!(
        r#"<header class="section-title"><h2>{}</h2><p class="section-aside">{}</p></header><ul class="rating-list">{rows}</ul><details class="explain"><summary>{PAGE_RATINGS_LINK}</summary><dl>{explain_rows}</dl></details>"#,
        escape_html(STRINGS_EL.panel(EmbedPanel::Demands)),
        escape_html(STRINGS_EL.rating_scale),
    )
}

/* ------------------------------------------------------------------ setup */

fn pair(label: &str, front: &str, rear: &str, note: Option<&str>) -> String {
    let note_html = match note {
        Some(n) => format!(r#"<span class="pair-note">{}</span>"#, escape_html(n)),
        None => String::new(),
    };
    format!(
        r#"<div class="pair"><dt>{}{note_html}</dt><dd><span class="axle">{}</span><span class="figure sm">{}</span></dd><dd><span class="axle">{}</span><span class="figure sm">{}</span></dd></div>"#,
        escape_html(label),
        escape_html(STRINGS_EL.front),
        escape_html(front),
        escape_html(STRINGS_EL.rear),
        escape_html(rear),
    )
}

pub fn setup(r: &RaceRecord) -> String {
    let s = &r.setup;
    let running = if s.expected_running_pressure_psi.is_none() && r.season < 2026 {
        String::new()
    } else {
        pair(
            STRINGS_EL.running_pressure,
            &psi_el(
                s.expected_running_pressure_psi
                    .as_ref()
                    .and_then(|x| x.front),
                "≥ ",
            ),
            &psi_el(
                s.expected_running_pressure_psi
                    .as_ref()
                    .and_then(|x| x.rear),
                "≥ ",
            ),
            None,
        )
    };
    format!(
        r#"<header class="section-title"><h2>{}</h2><p class="section-aside">{}</p></header><dl class="pair-list">{}{running}{}</dl>"#,
        escape_html(STRINGS_EL.panel(EmbedPanel::Setup)),
        escape_html(STRINGS_EL.slick),
        pair(
            STRINGS_EL.min_pressure,
            &psi_el(
                s.minimum_starting_pressure_psi
                    .as_ref()
                    .and_then(|x| x.front),
                "",
            ),
            &psi_el(
                s.minimum_starting_pressure_psi
                    .as_ref()
                    .and_then(|x| x.rear),
                "",
            ),
            Some(STRINGS_EL.min_pressure_note),
        ),
        pair(
            STRINGS_EL.camber,
            &num_el(s.camber_limit_deg.as_ref().and_then(|x| x.front), 2, "°"),
            &num_el(s.camber_limit_deg.as_ref().and_then(|x| x.rear), 2, "°"),
            None,
        ),
    )
}

/* ------------------------------------------------------------------ compounds */

pub fn compounds(r: &RaceRecord, selected: Option<&str>) -> String {
    let list = sorted_compounds(r);
    if list.is_empty() {
        return format!(
            r#"<h2 class="section-title" id="compounds-title"><span>{}</span></h2><p class="muted">{}</p>"#,
            escape_html(STRINGS_EL.panel(EmbedPanel::Compounds)),
            escape_html(STRINGS_EL.no_compounds)
        );
    }
    let mut items = String::new();
    for c in &list {
        let pressed = selected == Some(c.compound.as_str());
        items.push_str(&format!(
            r#"<li><button type="button" class="compound" data-compound="{}" data-label="{}" aria-pressed="{pressed}" style="--tone:{}"><span class="disc" aria-hidden="true"><span>{}</span></span><span class="compound-text"><span class="compound-label">{}</span><span class="compound-id">{}</span></span></button></li>"#,
            escape_html(&c.compound),
            escape_html(&c.race_label),
            compound_css_var(&c.race_label),
            escape_html(&c.compound),
            escape_html(STRINGS_EL.compound(&c.race_label)),
            escape_html(&c.compound),
        ));
    }
    format!(
        r#"<h2 class="section-title" id="compounds-title"><span>{}</span></h2><ul class="compound-list">{items}</ul>"#,
        escape_html(STRINGS_EL.panel(EmbedPanel::Compounds)),
    )
}

/* ------------------------------------------------------------------ title block */

pub fn title_block(r: &RaceRecord) -> String {
    let status = r.validation.status;
    let published = fmt_published_time(EmbedLang::El, r.source.published_at.as_deref())
        .unwrap_or_else(|| STRINGS_EL.not_provided.to_string());
    let retrieved = fmt_published(EmbedLang::El, Some(&r.source.retrieved_at))
        .unwrap_or_else(|| STRINGS_EL.not_provided.to_string());
    let graphic = match r.source.preview_asset_url.as_deref() {
        Some(url) => format!(
            r#", <a href="{}" rel="noopener external" target="_blank">επίσημο γραφικό<span class="visually-hidden"> (ανοίγει σε νέα καρτέλα)</span></a>"#,
            escape_html(safe_url(Some(url)))
        ),
        None => String::new(),
    };
    format!(
        r#"<h2 class="visually-hidden">Πηγή</h2><dl class="tb"><div class="tb-cell tb-source"><dt>Πηγή</dt><dd><a href="{}" rel="noopener external" target="_blank">{}<span class="visually-hidden"> (περιοχή τύπου Pirelli, ανοίγει σε νέα καρτέλα)</span></a></dd></div><div class="tb-cell"><dt>Εκδότης</dt><dd>Pirelli Motorsport press</dd></div><div class="tb-cell"><dt>Δημοσίευση</dt><dd>{}</dd></div><div class="tb-cell"><dt>Ανάκτηση</dt><dd>{}</dd></div><div class="tb-cell"><dt>Εγγραφή</dt><dd>{}{graphic}</dd></div><div class="tb-cell tb-status" data-status="{}"><dt>Κατάσταση δεδομένων</dt><dd><strong>{}</strong> <span class="tb-explain">{}</span></dd></div></dl>"#,
        escape_html(safe_url(Some(&r.source.article_url))),
        escape_html(&r.source.article_title),
        escape_html(&published),
        escape_html(&retrieved),
        escape_html(&r.id),
        status.as_str(),
        escape_html(STRINGS_EL.status(status)),
        escape_html(page_status_explain(status)),
    )
}

/* ------------------------------------------------------------------ readout */

fn heat_legend() -> String {
    format!(
        r#"<div class="heat-legend" aria-hidden="true"><span>{}</span><span class="heat-bar" style="background:linear-gradient(90deg,{})"></span><span>{}</span></div>"#,
        escape_html(STRINGS_EL.low),
        HEAT_STOPS.join(","),
        escape_html(STRINGS_EL.high),
    )
}

pub fn car_views(active: CarView) -> String {
    let mut btns = String::new();
    for v in CAR_VIEWS {
        let pressed = v == active;
        btns.push_str(&format!(
            r#"<button type="button" class="chip" data-view="{}" aria-pressed="{pressed}">{}</button>"#,
            v.as_str(),
            escape_html(STRINGS_EL.demand_view(v)),
        ));
    }
    format!(r#"<div class="chips" role="group" aria-label="{PAGE_ARIA_CAR_VIEWS}">{btns}</div>"#)
}

pub fn readout(r: &RaceRecord, track: Option<&TrackShape>, s: &ViewState) -> String {
    match s.mode {
        Mode::CircuitInfo | Mode::Weather => String::new(),
        Mode::Car => {
            let view = derive_view(r, s.car_view);
            let mut corners_html = String::new();
            for c in CORNERS {
                let v = view.corners.get(c);
                let pressed = s.corner == Some(c);
                corners_html.push_str(&format!(
                    r#"<button type="button" class="corner" data-corner="{}" aria-pressed="{pressed}"><span class="swatch" style="background:{}" aria-hidden="true"></span><span class="corner-name">{}</span><span class="corner-value">{}</span></button>"#,
                    c.as_str(),
                    heat_colour(v.intensity),
                    escape_html(page_corner_label(c)),
                    escape_html(&v.display),
                ));
            }
            format!(
                r#"{}<div class="corners" role="group" aria-label="{PAGE_ARIA_TYRES}">{corners_html}</div>{}<p class="derived"><strong>{PAGE_DERIVED_LABEL}</strong> {} {PAGE_DERIVED_NOTE}</p>"#,
                car_views(s.car_view),
                heat_legend(),
                escape_html(&view.method),
            )
        }
        Mode::Circuit => {
            let name = r.circuit.name.as_deref().unwrap_or("Η πίστα");
            let len = match r.circuit.length_km {
                Some(v) => format!(", {} km", num_el(Some(v), 3, "")),
                None => String::new(),
            };
            let laps = match r.circuit.laps {
                Some(n) => format!(", {}", STRINGS_EL.laps2(n)),
                None => String::new(),
            };
            let derived = match track {
                Some(tr) => format!(
                    r#"Χάραξη: <a href="{}" rel="noopener external" target="_blank">{}</a> ({}). Δεν σχεδιάζονται όρια τομέων ή υψομετρικά, επειδή δεν δημοσιεύονται σε επαναχρησιμοποιήσιμη μορφή."#,
                    escape_html(safe_url(Some(&tr.source.url))),
                    escape_html(&tr.source.name),
                    escape_html(&tr.source.license),
                ),
                None => escape_html(PAGE_NO_OUTLINE),
            };
            format!(
                r#"<p class="readout-line"><strong>{}</strong>{}{}.</p><p class="derived">{derived}</p>"#,
                escape_html(name),
                escape_html(&len),
                escape_html(&laps),
            )
        }
        Mode::Tyres => {
            let list = sorted_compounds(r);
            let sel = s
                .compound
                .as_deref()
                .and_then(|id| list.iter().find(|c| c.compound == id))
                .or_else(|| list.get(1))
                .or_else(|| list.first());
            let line = match sel {
                Some(c) => format!(
                    r#"<strong>{}</strong> τρέχει ως η γόμα <strong>{}</strong> αυτό το Σαββατοκύριακο."#,
                    escape_html(&c.compound),
                    escape_html(STRINGS_EL.compound(&c.race_label))
                ),
                None => escape_html(STRINGS_EL.no_compounds),
            };
            format!(
                r#"<p class="readout-line">{line}</p><p class="derived">Η Pirelli επιλέγει τρεις slick γόμες ανά αγώνα από τη γκάμα της. Το χρώμα στο πλάι δείχνει τον ρόλο της γόμας: λευκό Hard, κίτρινο Medium, κόκκινο Soft. Επίλεξε γόμα παρακάτω ή στη σκηνή.</p>"#
            )
        }
        Mode::Data => {
            r#"<p class="derived">Όλες οι τιμές της σελίδας σε πίνακα, με την προέλευσή τους.</p>"#
                .to_string()
        }
    }
}

/* ------------------------------------------------------------------ data table */

fn origin_text(r: &RaceRecord, group: ProvenanceGroup) -> &'static str {
    match r.provenance.get(&group).map(|p| p.method) {
        None => "Η προέλευση δεν καταγράφηκε",
        Some(ProvenanceMethod::ArticleJsonLd) => "Από τα μεταδεδομένα του άρθρου",
        Some(ProvenanceMethod::ArticleText) => "Από το κείμενο του άρθρου",
        Some(ProvenanceMethod::MediaFilename) => "Από το όνομα αρχείου του media kit",
        Some(ProvenanceMethod::InfographicTranscription) => {
            "Μεταγραφή από το επίσημο γραφικό της προεπισκόπησης"
        }
        Some(ProvenanceMethod::Manual) => "Καταχώριση με το χέρι από την πηγή",
    }
}

pub fn data_table(r: &RaceRecord) -> String {
    let s = &r.setup;
    let c = &r.circuit;
    let np = STRINGS_EL.not_provided;
    let axle = |label: &str, side: &str| format!("{label}, {}", side.to_lowercase());

    let circuit_rows: Vec<(String, String, String)> = vec![
        (
            STRINGS_EL.length.into(),
            num_el(c.length_km, 3, " km"),
            "Μήκος ενός γύρου.".into(),
        ),
        (
            STRINGS_EL.laps.into(),
            c.laps.map(|v| v.to_string()).unwrap_or_else(|| np.into()),
            "Προγραμματισμένοι γύροι αγώνα.".into(),
        ),
        (
            STRINGS_EL.distance.into(),
            match c.race_distance_km {
                None => np.into(),
                Some(v) => format!("{} km", fmt_distance_km(EmbedLang::El, Some(v))),
            },
            "Προγραμματισμένη απόσταση αγώνα.".into(),
        ),
        (
            STRINGS_EL.lap_record.into(),
            match &c.lap_record {
                Some(lr) => format!("{} ({}, {})", lr.time, lr.driver, lr.year),
                None => np.into(),
            },
            "Ταχύτερος γύρος αγώνα, όπως τον δίνει η Pirelli.".into(),
        ),
        (
            STRINGS_EL.pit_loss.into(),
            match &c.pit_stop_loss {
                Some(p) => {
                    let kind_suffix = if p.kind == PitStopKind::Unspecified {
                        String::new()
                    } else {
                        STRINGS_EL
                            .pit_kind(p.kind)
                            .map(|k| format!(", {k}"))
                            .unwrap_or_default()
                    };
                    format!("{} s{kind_suffix}", num_el(Some(p.seconds), 1, ""))
                }
                None => np.into(),
            },
            "Χρόνος που χάνεται στη διέλευση από το pit lane για μια στάση.".into(),
        ),
    ];

    let demand_rows: Vec<(String, String, String)> = characteristics_for(r)
        .into_iter()
        .map(|k| {
            let val = match r.characteristics.get(k) {
                Some(v) => format!("{v} / 5"),
                None => np.into(),
            };
            (
                STRINGS_EL.rating(k).into(),
                val,
                page_rating_explain(k).into(),
            )
        })
        .collect();

    let setup_rows: Vec<(String, String, String)> = vec![
        (
            axle(STRINGS_EL.min_pressure_short, STRINGS_EL.front),
            psi_el(
                s.minimum_starting_pressure_psi
                    .as_ref()
                    .and_then(|x| x.front),
                "",
            ),
            "Η χαμηλότερη επιτρεπόμενη πίεση εν ψυχρώ στην εκκίνηση.".into(),
        ),
        (
            axle(STRINGS_EL.min_pressure_short, STRINGS_EL.rear),
            psi_el(
                s.minimum_starting_pressure_psi
                    .as_ref()
                    .and_then(|x| x.rear),
                "",
            ),
            "Η χαμηλότερη επιτρεπόμενη πίεση εν ψυχρώ στην εκκίνηση.".into(),
        ),
        (
            axle(STRINGS_EL.running_pressure, STRINGS_EL.front),
            psi_el(
                s.expected_running_pressure_psi
                    .as_ref()
                    .and_then(|x| x.front),
                "",
            ),
            "Η σταθεροποιημένη πίεση που αναμένεται στην πίστα.".into(),
        ),
        (
            axle(STRINGS_EL.running_pressure, STRINGS_EL.rear),
            psi_el(
                s.expected_running_pressure_psi
                    .as_ref()
                    .and_then(|x| x.rear),
                "",
            ),
            "Η σταθεροποιημένη πίεση που αναμένεται στην πίστα.".into(),
        ),
        (
            axle(STRINGS_EL.camber, STRINGS_EL.front),
            num_el(s.camber_limit_deg.as_ref().and_then(|x| x.front), 2, "°"),
            "Μέγιστο αρνητικό camber, μετρημένο στο τέλος της ευθείας.".into(),
        ),
        (
            axle(STRINGS_EL.camber, STRINGS_EL.rear),
            num_el(s.camber_limit_deg.as_ref().and_then(|x| x.rear), 2, "°"),
            "Μέγιστο αρνητικό camber, μετρημένο στο τέλος της ευθείας.".into(),
        ),
    ];

    let compound_rows: Vec<(String, String, String)> = sorted_compounds(r)
        .into_iter()
        .map(|x| {
            (
                STRINGS_EL.compound(&x.race_label).into(),
                x.compound,
                "Γόμα που ορίστηκε για αυτό το Σαββατοκύριακο.".into(),
            )
        })
        .collect();

    type TableGroup<'a> = (&'a str, ProvenanceGroup, Vec<(String, String, String)>);
    let groups: [TableGroup<'_>; 4] = [
        (
            STRINGS_EL.panel(EmbedPanel::Circuit),
            ProvenanceGroup::Circuit,
            circuit_rows,
        ),
        (
            "Απαιτήσεις πίστας (1 χαμηλή – 5 υψηλή)",
            ProvenanceGroup::Characteristics,
            demand_rows,
        ),
        (
            STRINGS_EL.panel(EmbedPanel::Setup),
            ProvenanceGroup::Setup,
            setup_rows,
        ),
        (
            STRINGS_EL.panel(EmbedPanel::Compounds),
            ProvenanceGroup::Compounds,
            compound_rows,
        ),
    ];

    let mut bodies = String::new();
    for (title, key, rows) in groups {
        bodies.push_str(&format!(
            r#"<tbody><tr><th scope="rowgroup" colspan="3" class="group">{}<span class="origin">{}</span></th></tr>"#,
            escape_html(title),
            escape_html(origin_text(r, key))
        ));
        for (a, b, m) in rows {
            let missing_attr = if b == np {
                r#" class="is-missing""#
            } else {
                ""
            };
            bodies.push_str(&format!(
                r#"<tr{missing_attr}><th scope="row">{}</th><td>{}</td><td>{}</td></tr>"#,
                escape_html(&a),
                escape_html(&b),
                escape_html(&m)
            ));
        }
        bodies.push_str("</tbody>");
    }

    format!(
        r#"<table class="data-table"><caption id="data-caption">{} {}: όλες οι δημοσιευμένες τιμές</caption><thead><tr><th scope="col">Τιμή</th><th scope="col">Μέγεθος</th><th scope="col">Σημασία</th></tr></thead>{bodies}</table>"#,
        escape_html(&r.race.name),
        r.season
    )
}

/* ------------------------------------------------------------------ fallback visual */

pub fn fallback_visual(r: &RaceRecord, track: Option<&TrackShape>, s: &ViewState) -> String {
    match s.mode {
        Mode::CircuitInfo | Mode::Weather => String::new(),
        Mode::Circuit => circuit_svg(track, r.circuit.name.as_deref(), None),
        Mode::Tyres => {
            let list = sorted_compounds(r);
            let aria = list
                .iter()
                .map(|c| format!("{} {}", c.compound, STRINGS_EL.compound(&c.race_label)))
                .collect::<Vec<_>>()
                .join(", ");
            let mut spans = String::new();
            for c in &list {
                let sel_cls = if s.compound.as_deref() == Some(c.compound.as_str()) {
                    " is-selected"
                } else {
                    ""
                };
                spans.push_str(&format!(
                    r#"<span class="fallback-tyre{sel_cls}" style="--tone:{}"><span>{}</span></span>"#,
                    compound_css_var(&c.race_label),
                    escape_html(&c.compound)
                ));
            }
            format!(
                r#"<div class="fallback-tyres" role="img" aria-label="{}">{spans}</div>"#,
                escape_html(&aria)
            )
        }
        Mode::Car | Mode::Data => {
            let view = derive_view(r, s.car_view);
            car_plan_svg(Some(&view), None)
        }
    }
}

/* ------------------------------------------------------------------ archive & stepper */

pub fn archive(manifest: &Manifest, base: &str, current_id: Option<&str>) -> String {
    let total = all_races(manifest).len();
    let mut years_html = String::new();
    for y in &manifest.years {
        let mut items = String::new();
        for race in &y.races {
            let cur = if current_id == Some(race.id.as_str()) {
                r#" aria-current="page""#
            } else {
                ""
            };
            let round = match race.round {
                Some(n) => format!(r#"<span class="archive-round">R{n}</span>"#),
                None => String::new(),
            };
            items.push_str(&format!(
                r#"<li><a href="{}"{cur}>{round}{}</a></li>"#,
                escape_html(&race_path(base, race.season, &race.slug)),
                escape_html(&race.name)
            ));
        }
        years_html.push_str(&format!(
            r#"<div class="archive-year"><h3>{}</h3><ul>{items}</ul></div>"#,
            y.year
        ));
    }
    format!(
        r#"<nav class="archive" aria-labelledby="archive-title"><header class="section-title"><h2 id="archive-title">Αρχείο προεπισκοπήσεων</h2><p class="section-aside">{total} προεπισκοπήσεις Pirelli</p></header>{years_html}</nav>"#
    )
}

pub fn stepper(manifest: &Manifest, base: &str, current_id: &str) -> String {
    let current = all_races(manifest).into_iter().find(|r| r.id == current_id);
    let (prev, next) = match current {
        Some(c) => neighbours(manifest, c),
        None => (None, None),
    };
    let prev_icon =
        r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M12.5 4.5 7 10l5.5 5.5" /></svg>"#;
    let next_icon =
        r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7.5 4.5 13 10l-5.5 5.5" /></svg>"#;
    let link = |id: &str,
                race: Option<&crate::domain::schema::ManifestRace>,
                word: &str,
                icon: &str| {
        let left_icon = if id == "prev" { icon } else { "" };
        let right_icon = if id == "next" { icon } else { "" };
        match race {
            Some(r) => format!(
                r#"<a class="step" id="{id}" rel="{id}" href="{}" data-race="{}" aria-label="{}: {} {}">{left_icon}<span>{word}</span>{right_icon}</a>"#,
                escape_html(&race_path(base, r.season, &r.slug)),
                escape_html(&r.id),
                escape_html(word),
                escape_html(&r.name),
                r.season,
            ),
            None => format!(
                r#"<a class="step" id="{id}" role="link" aria-disabled="true">{left_icon}<span>{word}</span>{right_icon}</a>"#
            ),
        }
    };
    format!(
        r#"<div class="stepper">{}{}</div>"#,
        link("prev", prev.as_ref(), PAGE_SCOPE_PREV, prev_icon),
        link("next", next.as_ref(), PAGE_SCOPE_NEXT, next_icon),
    )
}

/* ------------------------------------------------------------------ embed dialog & credits */

fn radio(name: &str, value: &str, label: &str, checked: bool, extra: &str) -> String {
    let chk = if checked { " checked" } else { "" };
    let ext = if extra.is_empty() {
        String::new()
    } else {
        format!(" {extra}")
    };
    format!(
        r#"<label><input type="radio" name="{name}" value="{value}"{chk}{ext} /><span>{}</span></label>"#,
        escape_html(label)
    )
}

pub fn embed_dialog() -> String {
    let panels = [
        ("summary", STRINGS_EL.panel(EmbedPanel::Summary)),
        ("compounds", STRINGS_EL.panel(EmbedPanel::Compounds)),
        ("demands", STRINGS_EL.panel(EmbedPanel::Demands)),
        ("car", STRINGS_EL.panel(EmbedPanel::Car)),
        ("setup", STRINGS_EL.panel(EmbedPanel::Setup)),
        ("circuit", STRINGS_EL.panel(EmbedPanel::Circuit)),
        ("circuit-info", STRINGS_EL.panel(EmbedPanel::CircuitInfo)),
        ("weather", STRINGS_EL.panel(EmbedPanel::Weather)),
        ("3d", STRINGS_EL.panel(EmbedPanel::ThreeD)),
        ("season", STRINGS_EL.season_panel),
    ];
    let panel_radios: String = panels
        .iter()
        .enumerate()
        .map(|(i, &(val, lbl))| {
            radio(
                "embed-panel",
                val,
                lbl,
                i == 0,
                if i == 0 { "autofocus" } else { "" },
            )
        })
        .collect();
    format!(
        r##"<dialog class="embed-dialog" id="embed-dialog" aria-labelledby="embed-title"><form method="dialog" class="embed-form"><header class="embed-head"><h2 id="embed-title" class="section-title">Ενσωμάτωση σε άρθρο</h2><button type="submit" class="tool" aria-label="Κλείσιμο"><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5 5l10 10M15 5 5 15" /></svg></button></header><fieldset class="embed-choice"><legend>Πάνελ</legend>{panel_radios}</fieldset><fieldset class="embed-choice"><legend>Μορφή</legend>{}{}</fieldset><fieldset class="embed-choice"><legend>Γλώσσα</legend><label><input type="radio" name="embed-lang" value="el" checked /><span lang="el">Ελληνικά</span></label><label><input type="radio" name="embed-lang" value="en" /><span lang="en">English</span></label></fieldset><label class="embed-label" for="embed-code">Κώδικας για το άρθρο</label><textarea class="embed-code" id="embed-code" rows="3" readonly spellcheck="false"></textarea><p class="embed-actions"><button type="button" class="embed-copy" id="embed-copy" disabled>Αντιγραφή κώδικα</button><a class="embed-download" id="embed-download" href="#" download hidden>Λήψη εικόνας</a><span class="embed-status" id="embed-status" role="status"></span></p><p class="embed-label">Προεπισκόπηση, όπως θα εμφανιστεί στο άρθρο</p><iframe class="embed-preview" id="embed-preview" title="Προεπισκόπηση ενσωμάτωσης"></iframe></form></dialog>"##,
        radio("embed-format", "iframe", "Iframe για άρθρα", true, ""),
        radio(
            "embed-format",
            "image",
            "Εικόνα για social και newsletter",
            false,
            ""
        ),
    )
}

pub fn credits() -> String {
    format!(
        "<p>{}</p><p>{}</p>",
        escape_html(PAGE_CREDITS_DISCLAIMER),
        escape_html(PAGE_CREDITS_SOURCES)
    )
}
