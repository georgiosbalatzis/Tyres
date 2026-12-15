use serde::Serialize;

use crate::domain::schema::{Manifest, RaceRecord, TrackShape};
use crate::domain::url_state::EmbedLang;
use crate::domain::weekend::Weekend;

use super::circuit_info::circuit_info;
use super::embed::season_strip;
use super::html::{escape_html, inline_json};
use super::strings::{
    PAGE_ARIA_DEMANDS_SETUP, PAGE_ARIA_FACTS, PAGE_ASIDE_SUB, PAGE_ASIDE_TITLE, PAGE_AUTO_ROTATE,
    PAGE_MODES_LABEL, PAGE_NOTICE_NOT_FOUND, PAGE_SEO_NOT_FOUND_TITLE, PAGE_SEO_OG_ALT_GENERIC,
    PAGE_SEO_SITE_NAME, PAGE_VIZ, STRINGS_EL, page_mode_label, page_seo_description,
    page_seo_og_alt, page_seo_title,
};
use super::templates::{
    MODES, ViewState, archive, band, compounds, credits, data_table, embed_dialog, fallback_visual,
    identity, ratings, readout, setup, sorted_compounds, specs, stepper, title_block,
};
use super::weather::weather_preview;

pub struct PageContext<'a> {
    pub manifest: &'a Manifest,
    pub record: &'a RaceRecord,
    pub track: Option<&'a TrackShape>,
    pub weekend: Option<&'a Weekend>,
    pub base: &'a str,
    pub site_url: &'a str,
    pub path: &'a str,
    pub not_found: bool,
    pub current_year: i32,
    pub now_ms: i64,
}

pub fn describe(r: &RaceRecord) -> String {
    let comp_ids: Vec<String> = sorted_compounds(r)
        .into_iter()
        .map(|c| c.compound)
        .collect();
    page_seo_description(&comp_ids, &r.race.name, r.season, r.circuit.name.as_deref())
}

pub fn season_section(manifest: &Manifest, r: &RaceRecord) -> String {
    let races = manifest
        .years
        .iter()
        .find(|y| y.year == r.season)
        .map(|y| y.races.as_slice())
        .unwrap_or(&[]);
    format!(
        r#"<header class="section-title"><h2 id="season-title">{}</h2><p class="section-aside">{}</p></header>{}"#,
        escape_html(&STRINGS_EL.season_title(r.season)),
        escape_html(&STRINGS_EL.rounds_note(races.len())),
        season_strip(races, EmbedLang::El, Some(&r.id))
    )
}

pub fn main_regions(ctx: &PageContext<'_>) -> String {
    let r = ctx.record;
    let s = ViewState::default();
    let mode_btns: String = MODES
        .iter()
        .map(|&m| {
            let pressed = m == s.mode;
            format!(
                r#"<button type="button" class="mode" data-mode="{}" aria-pressed="{pressed}">{}</button>"#,
                m.as_str(),
                escape_html(page_mode_label(m.as_str()))
            )
        })
        .collect();

    format!(
        r#"<section class="context-row" aria-label="{PAGE_ARIA_FACTS}" id="r-specs">{}</section><div class="tab-strip modes" role="group" aria-label="{PAGE_MODES_LABEL}">{mode_btns}</div><section class="circuit-info" id="r-circuit-info" aria-labelledby="circuit-info-title" hidden>{}</section><section class="weather-preview" id="r-weather" aria-labelledby="weather-title" hidden>{}</section><div class="desk-layout"><section class="viewport" aria-labelledby="viz-title"><h2 id="viz-title" class="visually-hidden">{PAGE_VIZ}</h2><div class="canvas-host" id="canvas-host"><div class="fallback" id="r-fallback">{}</div><p class="loading-3d" id="loading-3d" hidden>{}</p><span class="sweep" aria-hidden="true"></span><div class="view-tools" id="view-tools" hidden><button type="button" class="tool" data-action="reset" aria-label="{}"><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4.5 8.5A6 6 0 1 1 5 13.5M4.5 3.5v5h5" /></svg></button><button type="button" class="tool" data-action="rotate" aria-pressed="false" aria-label="{PAGE_AUTO_ROTATE}"><svg viewBox="0 0 20 20" aria-hidden="true" class="i-play"><path d="M7 5l8 5-8 5z" /></svg><svg viewBox="0 0 20 20" aria-hidden="true" class="i-pause"><path d="M7 5v10M13 5v10" /></svg></button></div></div><div class="data-panel" id="r-data" role="region" aria-labelledby="data-caption" tabindex="0" hidden>{}</div><div class="readout" id="r-readout">{}</div></section><aside class="desk-aside" aria-labelledby="aside-title"><h2 class="aside-title" id="aside-title">{PAGE_ASIDE_TITLE}</h2><p class="aside-sub">{PAGE_ASIDE_SUB}</p><section class="aside-block compounds" id="r-compounds" aria-labelledby="compounds-title">{}</section><section class="aside-block" aria-label="{PAGE_ARIA_DEMANDS_SETUP}"><div id="r-ratings">{}</div><div id="r-setup" class="setup">{}</div></section></aside></div><section class="panel titleblock" id="r-source" aria-label="Πηγή">{}</section><section class="panel season" id="r-season" aria-labelledby="season-title">{}</section><section class="panel archive-panel">{}</section>"#,
        specs(r),
        circuit_info(r, ctx.track, ctx.base, EmbedLang::El),
        weather_preview(ctx.weekend, "Europe/Athens", ctx.now_ms),
        fallback_visual(r, ctx.track, &s),
        escape_html(STRINGS_EL.loading_3d),
        escape_html(STRINGS_EL.reset),
        data_table(r),
        readout(r, ctx.track, &s),
        compounds(r, None),
        ratings(r),
        setup(r),
        title_block(r),
        season_section(ctx.manifest, r),
        archive(
            ctx.manifest,
            ctx.base,
            if ctx.not_found { None } else { Some(&r.id) }
        ),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BootPayload<'a> {
    race_id: &'a str,
    record: &'a RaceRecord,
    track: Option<&'a TrackShape>,
    weekend: Option<&'a Weekend>,
    not_found: bool,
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

pub fn render_page(template: &str, ctx: &PageContext<'_>) -> String {
    let r = ctx.record;
    let canonical = format!("{}{}", ctx.site_url, ctx.path);
    let title = if ctx.not_found {
        PAGE_SEO_NOT_FOUND_TITLE.to_string()
    } else {
        page_seo_title(&r.race.name, r.season)
    };
    let description = describe(r);
    let og_image = if ctx.not_found {
        format!("{}brand/f1s-og-default.jpg", ctx.site_url)
    } else {
        format!("{}og/{}/{}.png", ctx.site_url, r.season, r.slug)
    };
    let og_alt = if ctx.not_found {
        PAGE_SEO_OG_ALT_GENERIC.to_string()
    } else {
        page_seo_og_alt(&r.race.name, r.season)
    };
    let og_height = if ctx.not_found { 600 } else { 630 };

    let ld_json = match (&r.race.start_date, &r.race.end_date) {
        (Some(start), Some(end)) => {
            let val = serde_json::json!({
                "@context": "https://schema.org",
                "@type": "SportsEvent",
                "name": format!("{} {}", r.season, r.race.name),
                "startDate": start,
                "endDate": end,
                "sport": "Formula 1",
                "location": {
                    "@type": "Place",
                    "name": r.circuit.name.as_deref().or(r.race.location.as_deref()),
                    "address": r.race.location,
                }
            });
            format!(
                r#"<script type="application/ld+json">{}</script>"#,
                inline_json(&val)
            )
        }
        _ => String::new(),
    };

    let robots_or_canonical = if ctx.not_found {
        r#"<meta name="robots" content="noindex" />"#.to_string()
    } else {
        format!(
            r#"<link rel="canonical" href="{}" />"#,
            escape_html(&canonical)
        )
    };

    let head = format!(
        r#"<title>{}</title><meta name="description" content="{}" />{robots_or_canonical}<meta property="og:type" content="website" /><meta property="og:site_name" content="{PAGE_SEO_SITE_NAME}" /><meta property="og:locale" content="el_GR" /><meta property="og:title" content="{}" /><meta property="og:description" content="{}" /><meta property="og:url" content="{}" /><meta property="og:image" content="{}" /><meta property="og:image:width" content="1200" /><meta property="og:image:height" content="{og_height}" /><meta property="og:image:alt" content="{}" /><meta name="twitter:card" content="summary_large_image" />{ld_json}"#,
        escape_html(&title),
        escape_html(&description),
        escape_html(&title),
        escape_html(&description),
        escape_html(&canonical),
        escape_html(&og_image),
        escape_html(&og_alt),
    );

    let boot = inline_json(&BootPayload {
        race_id: &r.id,
        record: r,
        track: ctx.track,
        weekend: ctx.weekend,
        not_found: ctx.not_found,
    });
    let notice = if ctx.not_found {
        format!("<p>{}</p>", escape_html(PAGE_NOTICE_NOT_FOUND))
    } else {
        String::new()
    };

    strip_title_tag(template)
        .replace("<!--app:head-->", &head)
        .replace("<!--app:identity-->", &identity(r))
        .replace("<!--app:band-->", &band(r))
        .replace("<!--app:main-->", &main_regions(ctx))
        .replace(
            "<!--app:stepper-->",
            &stepper(ctx.manifest, ctx.base, &r.id),
        )
        .replace(
            "<span data-current-year>2026</span>",
            &format!("<span data-current-year>{}</span>", ctx.current_year),
        )
        .replace("<!--app:credits-->", &credits())
        .replace("<!--app:embedDialog-->", &embed_dialog())
        .replace(
            "<!--app:boot-->",
            &format!(r#"<script type="application/json" id="boot">{boot}</script>"#),
        )
        .replace("<!--app:notice-->", &notice)
}
