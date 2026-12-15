use crate::domain::format::compound_css_var;
use crate::domain::schema::{Compound, RaceRecord, TrackShape};
use crate::domain::url_state::EmbedLang;

use super::fallback_svg::track_path_d;
use super::html::escape_html;
use super::strings::{
    PAGE_BAND_PREVIEW, PAGE_BAND_SLOGAN, PAGE_CREDITS_DISCLAIMER, PAGE_HERO_DESCRIPTOR,
    PAGE_HERO_TAGLINE, STRINGS_EL, fmt_dates,
};
use super::templates::sorted_compounds;

const TOKENS: &str = "--c-ink:#20251f;--c-bg:#f2eee4;--c-surface:#e9e3d6;--c-rule:#c8c8b9;--c-text:#20251f;--c-text-2:#5b6256;--c-signal:#ed4c32;--c-signal-ink:#17191b;--c-hard:#f2f1ec;--c-medium:#f5c518;--c-soft:#e5322d;--c-hard-text:#20251f;--c-medium-text:#7a5a00;--c-soft-text:#b3261e;";

const GRAIN: &str = r#"url("data:image/svg+xml,%3Csvg viewBox='0 0 180 180' xmlns='http://www.w3.org/2000/svg'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.84' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Cpath fill='%23000' filter='url%28%23n%29' opacity='.65' d='M0 0h180v180H0z'/%3E%3C/svg%3E")"#;

pub struct CardFonts<'a> {
    pub text: &'a str,
    pub text_greek: &'a str,
    pub brand: &'a str,
}

pub fn og_card_html(
    r: Option<&RaceRecord>,
    track: Option<&TrackShape>,
    fonts: &CardFonts<'_>,
) -> String {
    let path = match (r, track) {
        (Some(_), Some(tr)) => Some(track_path_d(tr, 1000.0)),
        _ => None,
    };
    let dates = r.and_then(|rec| fmt_dates(EmbedLang::El, &rec.race));
    let css = format!(
        "@font-face{{font-family:P;src:url({}) format('woff2');font-weight:400 600}}\
@font-face{{font-family:P;src:url({}) format('woff2');font-weight:400 600;unicode-range:U+0370-0377,U+037A-037F,U+0384-038A,U+038C,U+038E-03A1,U+03A3-03FF}}\
@font-face{{font-family:B;src:url({}) format('woff2');font-weight:700}}\
:root{{{TOKENS}}}\
*{{box-sizing:border-box;margin:0;padding:0}}\
body{{position:relative;width:1200px;height:630px;background:var(--c-bg);color:var(--c-text);font-family:P,sans-serif;font-variant-numeric:tabular-nums;overflow:hidden}}\
body::after{{content:\"\";position:absolute;inset:0;opacity:.035;background-image:{GRAIN}}}\
.sheet{{position:absolute;inset:0 0 72px;padding:0 48px;display:grid;grid-template-rows:76px 1fr}}\
header{{position:relative;display:flex;align-items:flex-end;justify-content:space-between;padding-bottom:14px;border-top:1px solid var(--c-ink);margin-top:24px;height:52px}}\
.kicker{{font-size:14px;font-weight:600;letter-spacing:.12em;text-transform:uppercase;padding-top:14px;align-self:flex-start}}\
.product{{position:absolute;right:0;top:-1px;padding-top:14px;border-top:3px solid var(--c-signal);font:700 22px/1 B,sans-serif;letter-spacing:.06em}}\
main{{display:grid;grid-template-columns:1fr 380px;grid-template-rows:minmax(0,1fr);gap:48px;padding-top:12px;min-height:0}}\
.id{{display:flex;flex-direction:column;min-width:0}}\
.title{{font:700 176px/.84 B,sans-serif;letter-spacing:-.01em;text-transform:uppercase}}.dot{{color:var(--c-signal)}}\
.desc{{margin-top:14px;font-size:15px;font-weight:600;letter-spacing:.12em;text-transform:uppercase;color:var(--c-text-2)}}\
h1{{margin-top:18px;font-size:44px;line-height:1.1;font-weight:600;letter-spacing:-.025em;max-width:700px}}\
.venue{{margin-top:8px;font-size:23px;color:var(--c-text-2)}}\
.tag{{margin-top:24px;font-size:34px;line-height:1.25;color:var(--c-text-2)}}\
.comps{{display:flex;gap:30px;margin-top:auto;padding-bottom:30px}}\
.comp{{display:flex;align-items:center;gap:12px}}\
.disc{{width:50px;height:50px;border-radius:50%;border:6px solid #0c0d0e;box-shadow:inset 0 0 0 4px var(--tone),inset 0 0 0 8px #0c0d0e;background:#24282d;color:#eee8db;display:grid;place-items:center;font-weight:600;font-size:15px}}\
.label{{font-weight:600;letter-spacing:.12em;text-transform:uppercase;font-size:16px}}\
.hard .label{{color:var(--c-hard-text)}}.medium .label{{color:var(--c-medium-text)}}.soft .label{{color:var(--c-soft-text)}}\
.map{{position:relative;border-left:1px solid var(--c-rule)}}\
.map svg{{position:absolute;inset:24px 0 30px 40px;width:calc(100% - 40px);height:calc(100% - 54px)}}\
.generic{{display:grid;align-content:center;gap:22px;border-left:1px solid var(--c-rule);padding-left:40px}}\
.generic .comp{{gap:16px}}.generic .disc{{width:64px;height:64px;border-width:7px;box-shadow:inset 0 0 0 5px var(--tone),inset 0 0 0 10px #0c0d0e}}\
.band{{position:absolute;inset:auto 0 0;height:72px;padding:0 48px;display:flex;align-items:center;justify-content:space-between;background:var(--c-signal);color:var(--c-signal-ink);font-size:20px;font-weight:600}}\
.band .slogan{{font:700 38px/1 B,sans-serif;letter-spacing:-.01em;text-transform:uppercase}}",
        fonts.text, fonts.text_greek, fonts.brand
    );

    let discs = |with_ids: bool| -> String {
        let list: Vec<Compound> = match r {
            Some(rec) => sorted_compounds(rec),
            None => vec![
                Compound {
                    race_label: "hard".into(),
                    compound: String::new(),
                },
                Compound {
                    race_label: "medium".into(),
                    compound: String::new(),
                },
                Compound {
                    race_label: "soft".into(),
                    compound: String::new(),
                },
            ],
        };
        list.into_iter()
            .map(|c| {
                let id_txt = if with_ids { c.compound.as_str() } else { "" };
                format!(
                    r#"<span class="comp {}" style="--tone:{}"><span class="disc">{}</span><span class="label">{}</span></span>"#,
                    escape_html(&c.race_label),
                    compound_css_var(&c.race_label),
                    escape_html(id_txt),
                    escape_html(STRINGS_EL.compound(&c.race_label)),
                )
            })
            .collect()
    };

    let left = match r {
        Some(rec) => {
            let mut venue_parts = Vec::new();
            if let Some(n) = rec.circuit.name.as_deref().filter(|s| !s.is_empty()) {
                venue_parts.push(n.to_string());
            }
            if let Some(d) = dates {
                venue_parts.push(d);
            }
            format!(
                r#"<div class="title" lang="en">TYRES<span class="dot">.</span></div><h1>{}</h1><p class="venue">{}</p><div class="comps">{}</div>"#,
                escape_html(&rec.race.name),
                escape_html(&venue_parts.join(" · ")),
                discs(true),
            )
        }
        None => format!(
            r#"<div class="title" lang="en">TYRES<span class="dot">.</span></div><p class="desc">{PAGE_HERO_DESCRIPTOR}</p><p class="tag">{PAGE_HERO_TAGLINE}</p>"#
        ),
    };

    let right = match (r, path) {
        (Some(_), Some(p)) => format!(
            r##"<div class="map"><svg viewBox="{}"><path d="{}" fill="none" stroke="#20251f" stroke-width="16" stroke-linejoin="round"/></svg></div>"##,
            escape_html(&p.view_box),
            escape_html(&p.d)
        ),
        (Some(_), None) => r#"<div class="map"></div>"#.to_string(),
        (None, _) => format!(r#"<div class="generic">{}</div>"#, discs(false)),
    };

    let band_left = match r {
        Some(rec) => {
            let mut parts = vec![PAGE_BAND_PREVIEW.to_string()];
            if let Some(n) = rec.round {
                parts.push(STRINGS_EL.round(n));
            }
            parts.push(format!("Σεζόν {}", rec.season));
            parts.join(" · ")
        }
        None => PAGE_CREDITS_DISCLAIMER
            .split('.')
            .next()
            .unwrap_or("")
            .to_string(),
    };

    format!(
        r#"<!doctype html><html lang="el"><head><meta charset="utf-8"><style>{css}</style></head><body><div class="sheet"><header><span class="kicker">F1 STORIES / RACE DESK</span><span class="product" lang="en">TYRES</span></header><main><div class="id">{left}</div>{right}</main></div><div class="band"><span>{}</span><span class="slogan" lang="en">{PAGE_BAND_SLOGAN}</span></div></body></html>"#,
        escape_html(&band_left)
    )
}
