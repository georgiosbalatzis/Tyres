use std::str::FromStr;

use chrono::{DateTime, Datelike, Timelike};
use chrono_tz::Tz;

use crate::domain::weekend::{Condition, WeatherKind, Weekend, local_date, weather_condition};

use super::html::{escape_html, safe_url};
use super::strings::{
    STRINGS_EL, fmt_el_day_month_short, fmt_el_day_month_time_athens, fmt_el_weekday,
    fmt_el_weekday_day_month_long, page_weather_condition, page_weather_session,
};

const CLOUD: &str = r#"<path d="M9 27h24a7 7 0 0 0 0-14 10 10 0 0 0-19-3 8.5 8.5 0 0 0-5 17Z" />"#;
const SUN: &str = r#"<circle cx="24" cy="19" r="8"/><path d="M24 2v4M24 32v4M7 19h4M37 19h4M12 7l3 3M33 28l3 3M12 31l3-3M33 10l3-3"/>"#;

fn icon(c: Condition) -> String {
    let shape = match c {
        Condition::Sun => SUN.to_string(),
        Condition::Unknown => {
            r#"<circle cx="24" cy="24" r="17"/><path d="M18 18a6 6 0 0 1 12 0c0 5-6 4-6 9M24 33v1"/>"#
                .to_string()
        }
        _ => {
            let mut s = String::new();
            if c == Condition::Partial {
                s.push_str(r#"<circle cx="33" cy="10" r="6"/>"#);
            }
            s.push_str(CLOUD);
            if matches!(c, Condition::Rain | Condition::Drizzle) {
                s.push_str(r#"<path d="m14 34-3 6m13-6-3 6m13-6-3 6"/>"#);
            }
            if c == Condition::Storm {
                s.push_str(r#"<path d="m25 29-6 9h8l-5 8"/>"#);
            }
            if c == Condition::Fog {
                s.push_str(r#"<path d="M9 34h30M14 40h20"/>"#);
            }
            if c == Condition::Snow {
                s.push_str(r#"<path d="M16 33v10m-4-8 8 6m-8 0 8-6M32 33v10m-4-8 8 6m-8 0 8-6"/>"#);
            }
            s
        }
    };
    format!(
        r#"<svg class="weather-icon" viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{shape}</svg>"#
    )
}

fn fmt_val(n: Option<f64>, unit: &str) -> String {
    match n {
        None => STRINGS_EL.not_provided.to_string(),
        Some(v) => format!("{}{unit}", v.round() as i64),
    }
}

fn format_session_time(iso: &str, tz_name: &str) -> (String, String) {
    let Ok(dt) = DateTime::parse_from_rfc3339(iso) else {
        return (String::new(), String::new());
    };
    let tz = Tz::from_str(tz_name).unwrap_or(chrono_tz::Europe::Athens);
    let local = dt.with_timezone(&tz);
    let time = format!("{:02}:{:02}", local.hour(), local.minute());
    let ymd = format!(
        "{:04}-{:02}-{:02}",
        local.year(),
        local.month(),
        local.day()
    );
    let shifted_date = fmt_el_day_month_short(&ymd);
    (time, shifted_date)
}

pub fn weather_preview(w: Option<&Weekend>, display_zone: &str, now_ms: i64) -> String {
    let Some(w) = w else {
        return r#"<header class="weather-header"><h2 id="weather-title">Καιρός τριημέρου</h2></header><p class="weather-empty">Δεν υπάρχει διαθέσιμο πρόγραμμα για αυτό το τριήμερο.</p>"#.to_string();
    };
    let weather = w.weather.as_ref();
    let stale = match weather {
        Some(ww) if ww.kind == WeatherKind::Forecast => {
            DateTime::parse_from_rfc3339(&ww.retrieved_at)
                .map(|dt| now_ms - dt.timestamp_millis() > 24 * 60 * 60 * 1000)
                .unwrap_or(false)
        }
        _ => false,
    };
    let meta_base = match weather {
        Some(ww) if ww.kind == WeatherKind::ArchivedForecast => "Αρχειοθετημένη πρόγνωση",
        Some(_) => "Πρόγνωση για την πίστα",
        None => "Η πρόγνωση δεν είναι διαθέσιμη",
    };
    let sprint_suffix = if w.sessions.iter().any(|s| s.id.as_str() == "sprint") {
        " · Τριήμερο Sprint"
    } else {
        ""
    };
    let athens_sel = if display_zone == "Europe/Athens" {
        " selected"
    } else {
        ""
    };
    let track_sel = if display_zone == w.time_zone && w.time_zone != "Europe/Athens" {
        " selected"
    } else {
        ""
    };

    let no_forecast_notice = if weather.is_none() {
        r#"<p class="weather-notice">Η πρόγνωση καλύπτει έως 16 ημέρες μπροστά. Αν δεν υπάρχουν ακόμη δεδομένα ή η πηγή δεν είναι διαθέσιμη, εμφανίζεται μόνο το πρόγραμμα.</p>"#
    } else {
        ""
    };
    let stale_notice = if stale {
        r#"<p class="weather-notice" role="status">Η πρόγνωση είναι παλαιότερη από 24 ώρες. Ελέγξτε την ημερομηνία ενημέρωσης.</p>"#
    } else {
        ""
    };

    let mut days_html = String::new();
    for date in &w.dates {
        let d = weather.and_then(|ww| ww.days.iter().find(|day| &day.date == date));
        let cond = weather_condition(d.and_then(|x| x.code));
        let sessions: Vec<_> = w
            .sessions
            .iter()
            .filter(|s| local_date(&s.start, &w.time_zone).ok().as_deref() == Some(date.as_str()))
            .collect();
        let sessions_html = if sessions.is_empty() {
            "<p>Οι ώρες δεν έχουν δοθεί.</p>".to_string()
        } else {
            let mut inner = String::from("<dl>");
            for s in sessions {
                let shifted =
                    local_date(&s.start, display_zone).ok().as_deref() != Some(date.as_str());
                let (time, shifted_date) = format_session_time(&s.start, display_zone);
                let shift_html = if shifted {
                    format!("<small>{}</small>", escape_html(&shifted_date))
                } else {
                    String::new()
                };
                inner.push_str(&format!(
                    r#"<div data-session="{}"><dt>{}</dt><dd><time datetime="{}">{}{shift_html}</time></dd></div>"#,
                    s.id.as_str(),
                    escape_html(page_weather_session(s.id)),
                    escape_html(&s.start),
                    escape_html(&time)
                ));
            }
            inner.push_str("</dl>");
            inner
        };

        days_html.push_str(&format!(
            r#"<section class="weather-day" aria-label="{}"><header><h3>{}</h3><time datetime="{}">{}</time></header><div class="weather-condition" data-condition="{}">{}<span>{}</span></div><dl class="weather-measures"><div class="weather-temperature"><dt>Θερμοκρασία αέρα</dt><dd>{}<span>μέγιστη</span></dd></div><div><dt>Ελάχιστη</dt><dd>{}</dd></div><div><dt>Υγρασία</dt><dd>{}</dd></div><div><dt>Πιθανότητα βροχής</dt><dd>{}</dd></div></dl><div class="weather-sessions"><h4>Πρόγραμμα</h4>{sessions_html}</div></section>"#,
            escape_html(&fmt_el_weekday_day_month_long(date)),
            escape_html(&fmt_el_weekday(date)),
            escape_html(date),
            escape_html(&fmt_el_day_month_short(date)),
            cond.as_str(),
            icon(cond),
            escape_html(page_weather_condition(cond)),
            escape_html(&fmt_val(d.and_then(|x| x.high_c), "°C")),
            escape_html(&fmt_val(d.and_then(|x| x.low_c), "°C")),
            escape_html(&fmt_val(d.and_then(|x| x.humidity_pct), "%")),
            escape_html(&fmt_val(d.and_then(|x| x.rain_chance_pct), "%")),
        ));
    }

    let weather_src = match weather {
        Some(ww) => {
            let updated = fmt_el_day_month_time_athens(&ww.retrieved_at);
            format!(
                r#"<a href="{}" target="_blank" rel="noopener noreferrer">Καιρός: Open-Meteo · CC BY 4.0</a><span>Ενημέρωση: {} (Ώρα Ελλάδας)</span>"#,
                escape_html(safe_url(Some(&ww.source_url))),
                escape_html(&updated)
            )
        }
        None => String::new(),
    };

    format!(
        r#"<header class="weather-header"><div><h2 id="weather-title">Καιρός τριημέρου</h2><p class="weather-meta">{meta_base}{sprint_suffix}</p></div><label class="weather-timezone">Ώρες συνεδριών<select id="weather-timezone"><option value="Europe/Athens"{athens_sel}>Ώρα Ελλάδας</option><option value="{}"{track_sel}>Ώρα πίστας ({})</option></select></label></header>{no_forecast_notice}{stale_notice}<p class="weather-scroll-hint">Σύρετε οριζόντια για τις τρεις ημέρες.</p><div class="weather-scroll" role="region" aria-label="Καιρός τριημέρου" tabindex="0"><div class="weather-days">{days_html}</div></div><p class="weather-explanation">Ημερήσια μέγιστη / ελάχιστη θερμοκρασία, μέση υγρασία και μέγιστη πιθανότητα βροχής. Η υγρασία αφορά τον αέρα. Οι ημέρες ομαδοποιούνται στην ώρα πίστας ({}).</p><footer class="weather-sources"><a href="{}" target="_blank" rel="noopener noreferrer">Πρόγραμμα: Formula 1</a>{weather_src}</footer>"#,
        escape_html(&w.time_zone),
        escape_html(&w.time_zone),
        escape_html(&w.time_zone),
        escape_html(safe_url(Some(&w.schedule_url))),
    )
}
