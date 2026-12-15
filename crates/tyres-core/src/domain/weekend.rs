use std::collections::HashSet;
use std::str::FromStr;
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate};
use chrono_tz::Tz;
use regex::Regex;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::schema::{is_valid_https_url, is_valid_iso_date, is_valid_iso_datetime};

static RE_RACE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{4}-[a-z0-9-]{1,40}$").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum SessionId {
    #[serde(rename = "fp1")]
    Fp1,
    #[serde(rename = "fp2")]
    Fp2,
    #[serde(rename = "fp3")]
    Fp3,
    #[serde(rename = "sprint-qualifying")]
    SprintQualifying,
    #[serde(rename = "sprint")]
    Sprint,
    #[serde(rename = "qualifying")]
    Qualifying,
    #[serde(rename = "race")]
    Race,
}

impl SessionId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fp1 => "fp1",
            Self::Fp2 => "fp2",
            Self::Fp3 => "fp3",
            Self::SprintQualifying => "sprint-qualifying",
            Self::Sprint => "sprint",
            Self::Qualifying => "qualifying",
            Self::Race => "race",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeatherDay {
    pub date: String,
    pub code: Option<i32>,
    pub high_c: Option<f64>,
    pub low_c: Option<f64>,
    pub humidity_pct: Option<f64>,
    pub rain_chance_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct WeekendSession {
    pub id: SessionId,
    pub start: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum WeatherKind {
    #[serde(rename = "forecast")]
    Forecast,
    #[serde(rename = "archived-forecast")]
    ArchivedForecast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeekendWeather {
    pub kind: WeatherKind,
    pub retrieved_at: String,
    pub latitude: f64,
    pub longitude: f64,
    pub source_url: String,
    pub days: Vec<WeatherDay>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weekend {
    pub race_id: String,
    pub time_zone: String,
    pub dates: Vec<String>,
    pub sessions: Vec<WeekendSession>,
    pub schedule_url: String,
    pub schedule_retrieved_at: Option<String>,
    pub weather: Option<WeekendWeather>,
}

pub fn local_date(iso: &str, time_zone: &str) -> Result<String, String> {
    let tz = Tz::from_str(time_zone).map_err(|_| format!("Invalid time zone: {time_zone}"))?;
    let dt = DateTime::parse_from_rfc3339(iso).map_err(|e| e.to_string())?;
    Ok(dt.with_timezone(&tz).format("%Y-%m-%d").to_string())
}

pub fn validate_weekend(w: &Weekend) -> Result<(), String> {
    let mut e = Vec::new();
    if !RE_RACE_ID.is_match(&w.race_id) {
        e.push(format!("raceId: invalid '{}'", w.race_id));
    }
    if w.time_zone.is_empty() || w.time_zone.len() > 80 {
        e.push("timeZone: expected 1..=80 chars".into());
    }
    if w.dates.len() != 3 {
        e.push(format!("dates: expected 3 items, got {}", w.dates.len()));
    }
    for d in &w.dates {
        if !is_valid_iso_date(d) {
            e.push(format!("dates: invalid date '{d}'"));
        }
    }
    if w.sessions.len() > 7 {
        e.push(format!("sessions: max 7, got {}", w.sessions.len()));
    }
    for s in &w.sessions {
        if !is_valid_iso_datetime(&s.start) {
            e.push(format!("sessions: invalid datetime '{}'", s.start));
        }
    }
    if !is_valid_https_url(&w.schedule_url) {
        e.push(format!(
            "scheduleUrl: invalid https URL '{}'",
            w.schedule_url
        ));
    }
    if let Some(r) = &w.schedule_retrieved_at
        && !is_valid_iso_datetime(r)
    {
        e.push(format!("scheduleRetrievedAt: invalid datetime '{r}'"));
    }
    if let Some(weather) = &w.weather {
        if !is_valid_iso_datetime(&weather.retrieved_at) {
            e.push("weather.retrievedAt: invalid datetime".into());
        }
        if !weather.latitude.is_finite() || !(-90.0..=90.0).contains(&weather.latitude) {
            e.push("weather.latitude: out of range".into());
        }
        if !weather.longitude.is_finite() || !(-180.0..=180.0).contains(&weather.longitude) {
            e.push("weather.longitude: out of range".into());
        }
        if !is_valid_https_url(&weather.source_url) {
            e.push("weather.sourceUrl: invalid https URL".into());
        }
        if weather.days.len() != 3 {
            e.push(format!(
                "weather.days: expected 3 items, got {}",
                weather.days.len()
            ));
        }
        for d in &weather.days {
            if !is_valid_iso_date(&d.date) {
                e.push(format!("weather.days: invalid date '{}'", d.date));
            }
            if let Some(c) = d.code
                && !(0..=99).contains(&c)
            {
                e.push(format!("weather.days.code: out of range {c}"));
            }
            for (name, val) in [("highC", d.high_c), ("lowC", d.low_c)] {
                if let Some(v) = val
                    && (!v.is_finite() || !(-90.0..=65.0).contains(&v))
                {
                    e.push(format!("weather.days.{name}: out of range {v}"));
                }
            }
            for (name, val) in [
                ("humidityPct", d.humidity_pct),
                ("rainChancePct", d.rain_chance_pct),
            ] {
                if let Some(v) = val
                    && (!v.is_finite() || !(0.0..=100.0).contains(&v))
                {
                    e.push(format!("weather.days.{name}: out of range {v}"));
                }
            }
        }
    }
    if e.is_empty() {
        Ok(())
    } else {
        Err(e.join("\n"))
    }
}

pub fn parse_weekend(value: serde_json::Value) -> Result<Weekend, String> {
    let w: Weekend = serde_json::from_value(value).map_err(|err| err.to_string())?;
    validate_weekend(&w)?;
    Ok(w)
}

pub fn weekend_problems(w: &Weekend) -> Vec<String> {
    let mut problems = Vec::new();
    if Tz::from_str(&w.time_zone).is_err() {
        return vec!["Invalid time zone".into()];
    }
    let unique_dates: HashSet<&str> = w.dates.iter().map(String::as_str).collect();
    if unique_dates.len() != 3 || w.dates.windows(2).any(|pair| pair[1] <= pair[0]) {
        problems.push("Dates must be unique and ordered".into());
    }
    for pair in w.dates.windows(2) {
        let ok = match (
            NaiveDate::parse_from_str(&pair[0], "%Y-%m-%d"),
            NaiveDate::parse_from_str(&pair[1], "%Y-%m-%d"),
        ) {
            (Ok(a), Ok(b)) => (b - a).num_days() == 1,
            _ => false,
        };
        if !ok {
            problems.push("Dates must be consecutive".into());
        }
    }
    let ids: Vec<SessionId> = w.sessions.iter().map(|s| s.id).collect();
    let unique_ids: HashSet<SessionId> = ids.iter().copied().collect();
    if unique_ids.len() != ids.len() {
        problems.push("Duplicate session".into());
    }
    let expected: &[SessionId] = if ids.contains(&SessionId::Sprint) {
        &[
            SessionId::Fp1,
            SessionId::SprintQualifying,
            SessionId::Sprint,
            SessionId::Qualifying,
            SessionId::Race,
        ]
    } else {
        &[
            SessionId::Fp1,
            SessionId::Fp2,
            SessionId::Fp3,
            SessionId::Qualifying,
            SessionId::Race,
        ]
    };
    if !ids.is_empty() && (ids.len() != 5 || expected.iter().any(|id| !ids.contains(id))) {
        problems.push("Incomplete session schedule".into());
    }
    if w.sessions.iter().any(|s| {
        local_date(&s.start, &w.time_zone)
            .map(|d| !w.dates.contains(&d))
            .unwrap_or(true)
    }) {
        problems.push("Session outside weekend".into());
    }
    if let Some(weather) = &w.weather {
        if weather
            .days
            .iter()
            .enumerate()
            .any(|(i, d)| w.dates.get(i).map(String::as_str) != Some(d.date.as_str()))
        {
            problems.push("Weather dates do not match weekend".into());
        }
        if weather
            .days
            .iter()
            .any(|d| matches!((d.high_c, d.low_c), (Some(h), Some(l)) if h < l))
        {
            problems.push("High temperature below low".into());
        }
    }
    problems
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Sun,
    Partial,
    Cloud,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
    Unknown,
}

impl Condition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sun => "sun",
            Self::Partial => "partial",
            Self::Cloud => "cloud",
            Self::Fog => "fog",
            Self::Drizzle => "drizzle",
            Self::Rain => "rain",
            Self::Snow => "snow",
            Self::Storm => "storm",
            Self::Unknown => "unknown",
        }
    }
}

pub fn weather_condition(code: Option<i32>) -> Condition {
    match code {
        Some(0 | 1) => Condition::Sun,
        Some(2) => Condition::Partial,
        Some(3) => Condition::Cloud,
        Some(45 | 48) => Condition::Fog,
        Some(51 | 53 | 55 | 56 | 57) => Condition::Drizzle,
        Some(61 | 63 | 65 | 66 | 67 | 80 | 81 | 82) => Condition::Rain,
        Some(71 | 73 | 75 | 77 | 85 | 86) => Condition::Snow,
        Some(95 | 96 | 99) => Condition::Storm,
        _ => Condition::Unknown,
    }
}
