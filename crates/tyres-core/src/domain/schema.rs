use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate};
use regex::Regex;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use url::Url;

pub const SCHEMA_VERSION: u32 = 1;

static RE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-[a-z0-9-]{1,40}$").unwrap());
static RE_SLUG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap());
static RE_EVENT_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z]{2,3}$").unwrap());
static RE_COUNTRY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{2}$").unwrap());
static RE_LAP_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d:\d{2}\.\d{3}$").unwrap());
static RE_RACE_LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z-]{1,15}$").unwrap());
static RE_COMPOUND_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^C\d{1,2}$|^[A-Z][A-Z0-9-]{0,11}$").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum DataStatus {
    #[serde(rename = "verified")]
    Verified,
    #[serde(rename = "transcribed")]
    Transcribed,
    #[serde(rename = "needs-review")]
    NeedsReview,
    #[serde(rename = "fixture")]
    Fixture,
}

impl DataStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Transcribed => "transcribed",
            Self::NeedsReview => "needs-review",
            Self::Fixture => "fixture",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum ProvenanceMethod {
    #[serde(rename = "article-jsonld")]
    ArticleJsonLd,
    #[serde(rename = "article-text")]
    ArticleText,
    #[serde(rename = "media-filename")]
    MediaFilename,
    #[serde(rename = "infographic-transcription")]
    InfographicTranscription,
    #[serde(rename = "manual")]
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum ProvenanceGroup {
    Event,
    Circuit,
    Compounds,
    Characteristics,
    Setup,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct FrontRear {
    pub front: Option<f64>,
    pub rear: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub method: ProvenanceMethod,
    pub source_url: String,
    pub retrieved_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Compound {
    pub race_label: String,
    pub compound: String,
}

mod double_option {
    use super::*;

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<Option<i32>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<i32>::deserialize(deserializer).map(Some)
    }

    pub fn serialize<S>(value: &Option<Option<i32>>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(inner) => inner.serialize(serializer),
            None => serializer.serialize_none(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Characteristics {
    pub traction: Option<i32>,
    pub braking: Option<i32>,
    pub tyre_stress: Option<i32>,
    pub asphalt_abrasion: Option<i32>,
    pub asphalt_grip: Option<i32>,
    pub lateral: Option<i32>,
    pub track_evolution: Option<i32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "double_option"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "Option<i32>"))]
    pub downforce: Option<Option<i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CharacteristicKey {
    Traction,
    Braking,
    TyreStress,
    AsphaltAbrasion,
    AsphaltGrip,
    Lateral,
    TrackEvolution,
    Downforce,
}

impl Characteristics {
    pub fn get(&self, key: CharacteristicKey) -> Option<i32> {
        match key {
            CharacteristicKey::Traction => self.traction,
            CharacteristicKey::Braking => self.braking,
            CharacteristicKey::TyreStress => self.tyre_stress,
            CharacteristicKey::AsphaltAbrasion => self.asphalt_abrasion,
            CharacteristicKey::AsphaltGrip => self.asphalt_grip,
            CharacteristicKey::Lateral => self.lateral,
            CharacteristicKey::TrackEvolution => self.track_evolution,
            CharacteristicKey::Downforce => self.downforce.flatten(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RaceInfo {
    pub name: String,
    pub official_name: Option<String>,
    pub location: Option<String>,
    pub country_code: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct LapRecord {
    pub time: String,
    pub driver: String,
    pub year: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PitStopKind {
    Estimate,
    Average,
    Unspecified,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct PitStopLoss {
    pub seconds: f64,
    pub kind: PitStopKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CircuitInfo {
    pub track_id: Option<String>,
    pub name: Option<String>,
    pub length_km: Option<f64>,
    pub laps: Option<i32>,
    pub race_distance_km: Option<f64>,
    pub lap_record: Option<LapRecord>,
    pub pit_stop_loss: Option<PitStopLoss>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    pub minimum_starting_pressure_psi: Option<FrontRear>,
    pub expected_running_pressure_psi: Option<FrontRear>,
    pub camber_limit_deg: Option<FrontRear>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub publisher: String,
    pub article_title: String,
    pub article_url: String,
    pub published_at: Option<String>,
    pub preview_asset_url: Option<String>,
    pub retrieved_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ValidationInfo {
    pub status: DataStatus,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RaceRecord {
    pub schema_version: u32,
    pub id: String,
    pub season: i32,
    pub round: Option<i32>,
    pub slug: String,
    pub event_code: Option<String>,
    pub race: RaceInfo,
    pub circuit: CircuitInfo,
    pub compounds: Option<Vec<Compound>>,
    pub characteristics: Characteristics,
    pub setup: SetupInfo,
    pub source: SourceInfo,
    #[serde(default)]
    pub provenance: BTreeMap<ProvenanceGroup, Provenance>,
    pub validation: ValidationInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct TrackSector {
    pub index: i32,
    pub from: i32,
    pub to: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrackSource {
    pub name: String,
    pub url: String,
    pub license: String,
    pub upstream_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrackShape {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub points: Vec<[f64; 2]>,
    pub length_m: f64,
    pub sectors: Option<Vec<TrackSector>>,
    pub source: TrackSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ManifestRace {
    pub id: String,
    pub slug: String,
    pub season: i32,
    pub round: Option<i32>,
    pub name: String,
    pub circuit_name: Option<String>,
    pub location: Option<String>,
    pub start_date: Option<String>,
    pub published_at: Option<String>,
    pub status: DataStatus,
    pub compounds: Option<Vec<Compound>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ManifestYear {
    pub year: i32,
    pub races: Vec<ManifestRace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub generated_at: String,
    pub latest: Option<String>,
    pub years: Vec<ManifestYear>,
}

pub fn is_valid_https_url(s: &str) -> bool {
    Url::parse(s)
        .map(|u| u.scheme() == "https")
        .unwrap_or(false)
}

pub fn is_valid_iso_date(s: &str) -> bool {
    s.len() == 10 && NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

pub fn is_valid_iso_datetime(s: &str) -> bool {
    DateTime::parse_from_rfc3339(s).is_ok()
}

fn check_text(errors: &mut Vec<String>, field: &str, value: &str, max: usize) {
    let len = value.chars().count();
    if len == 0 || len > max {
        errors.push(format!("{field}: expected 1..={max} chars"));
    }
}

fn check_opt_text(errors: &mut Vec<String>, field: &str, value: &Option<String>, max: usize) {
    if let Some(v) = value {
        check_text(errors, field, v, max);
    }
}

fn check_rating(errors: &mut Vec<String>, field: &str, value: Option<i32>) {
    if let Some(v) = value
        && !(1..=5).contains(&v)
    {
        errors.push(format!("{field}: expected 1..=5, got {v}"));
    }
}

fn check_front_rear(
    errors: &mut Vec<String>,
    field: &str,
    fr: &Option<FrontRear>,
    min: f64,
    max: f64,
) {
    if let Some(fr) = fr {
        if let Some(v) = fr.front
            && (!v.is_finite() || v < min || v > max)
        {
            errors.push(format!("{field}.front: expected {min}..={max}, got {v}"));
        }
        if let Some(v) = fr.rear
            && (!v.is_finite() || v < min || v > max)
        {
            errors.push(format!("{field}.rear: expected {min}..={max}, got {v}"));
        }
    }
}

fn check_compounds(errors: &mut Vec<String>, field: &str, compounds: &Option<Vec<Compound>>) {
    if let Some(list) = compounds {
        if list.is_empty() || list.len() > 6 {
            errors.push(format!("{field}: expected 1..=6 items"));
        }
        for (i, c) in list.iter().enumerate() {
            if !RE_RACE_LABEL.is_match(&c.race_label) {
                errors.push(format!(
                    "{field}[{i}].raceLabel: invalid '{}'",
                    c.race_label
                ));
            }
            if !RE_COMPOUND_ID.is_match(&c.compound) {
                errors.push(format!("{field}[{i}].compound: invalid '{}'", c.compound));
            }
        }
    }
}

pub fn validate_race_record(r: &RaceRecord) -> Result<(), String> {
    let mut e = Vec::new();
    if r.schema_version != SCHEMA_VERSION {
        e.push(format!("schemaVersion: expected {SCHEMA_VERSION}"));
    }
    if !RE_ID.is_match(&r.id) {
        e.push(format!("id: invalid '{}'", r.id));
    }
    if !(1950..=2100).contains(&r.season) {
        e.push(format!("season: out of range {}", r.season));
    }
    if let Some(round) = r.round
        && !(1..=30).contains(&round)
    {
        e.push(format!("round: out of range {round}"));
    }
    if r.slug.len() > 40 || !RE_SLUG.is_match(&r.slug) {
        e.push(format!("slug: invalid '{}'", r.slug));
    }
    if let Some(code) = &r.event_code
        && !RE_EVENT_CODE.is_match(code)
    {
        e.push(format!("eventCode: invalid '{code}'"));
    }

    check_text(&mut e, "race.name", &r.race.name, 200);
    check_opt_text(&mut e, "race.officialName", &r.race.official_name, 200);
    check_opt_text(&mut e, "race.location", &r.race.location, 200);
    if let Some(cc) = &r.race.country_code
        && !RE_COUNTRY.is_match(cc)
    {
        e.push(format!("race.countryCode: invalid '{cc}'"));
    }
    if let Some(d) = &r.race.start_date
        && !is_valid_iso_date(d)
    {
        e.push(format!("race.startDate: invalid date '{d}'"));
    }
    if let Some(d) = &r.race.end_date
        && !is_valid_iso_date(d)
    {
        e.push(format!("race.endDate: invalid date '{d}'"));
    }

    if let Some(tid) = &r.circuit.track_id
        && !RE_SLUG.is_match(tid)
    {
        e.push(format!("circuit.trackId: invalid '{tid}'"));
    }
    check_opt_text(&mut e, "circuit.name", &r.circuit.name, 200);
    if let Some(v) = r.circuit.length_km
        && (!v.is_finite() || !(1.0..=10.0).contains(&v))
    {
        e.push(format!("circuit.lengthKm: out of range {v}"));
    }
    if let Some(v) = r.circuit.laps
        && !(1..=120).contains(&v)
    {
        e.push(format!("circuit.laps: out of range {v}"));
    }
    if let Some(v) = r.circuit.race_distance_km
        && (!v.is_finite() || !(50.0..=450.0).contains(&v))
    {
        e.push(format!("circuit.raceDistanceKm: out of range {v}"));
    }
    if let Some(lr) = &r.circuit.lap_record {
        if !RE_LAP_TIME.is_match(&lr.time) {
            e.push(format!("circuit.lapRecord.time: invalid '{}'", lr.time));
        }
        check_text(&mut e, "circuit.lapRecord.driver", &lr.driver, 80);
        if !(1950..=2100).contains(&lr.year) {
            e.push(format!("circuit.lapRecord.year: out of range {}", lr.year));
        }
    }
    if let Some(pit) = &r.circuit.pit_stop_loss
        && (!pit.seconds.is_finite() || !(5.0..=60.0).contains(&pit.seconds))
    {
        e.push(format!(
            "circuit.pitStopLoss.seconds: out of range {}",
            pit.seconds
        ));
    }

    check_compounds(&mut e, "compounds", &r.compounds);

    check_rating(
        &mut e,
        "characteristics.traction",
        r.characteristics.traction,
    );
    check_rating(&mut e, "characteristics.braking", r.characteristics.braking);
    check_rating(
        &mut e,
        "characteristics.tyreStress",
        r.characteristics.tyre_stress,
    );
    check_rating(
        &mut e,
        "characteristics.asphaltAbrasion",
        r.characteristics.asphalt_abrasion,
    );
    check_rating(
        &mut e,
        "characteristics.asphaltGrip",
        r.characteristics.asphalt_grip,
    );
    check_rating(&mut e, "characteristics.lateral", r.characteristics.lateral);
    check_rating(
        &mut e,
        "characteristics.trackEvolution",
        r.characteristics.track_evolution,
    );
    check_rating(
        &mut e,
        "characteristics.downforce",
        r.characteristics.downforce.flatten(),
    );

    check_front_rear(
        &mut e,
        "setup.minimumStartingPressurePsi",
        &r.setup.minimum_starting_pressure_psi,
        10.0,
        40.0,
    );
    check_front_rear(
        &mut e,
        "setup.expectedRunningPressurePsi",
        &r.setup.expected_running_pressure_psi,
        10.0,
        40.0,
    );
    check_front_rear(
        &mut e,
        "setup.camberLimitDeg",
        &r.setup.camber_limit_deg,
        -6.0,
        0.0,
    );

    if r.source.publisher != "Pirelli" {
        e.push(format!(
            "source.publisher: expected 'Pirelli', got '{}'",
            r.source.publisher
        ));
    }
    check_text(&mut e, "source.articleTitle", &r.source.article_title, 300);
    if !is_valid_https_url(&r.source.article_url) {
        e.push(format!(
            "source.articleUrl: invalid https URL '{}'",
            r.source.article_url
        ));
    }
    if let Some(pub_at) = &r.source.published_at
        && !is_valid_iso_datetime(pub_at)
    {
        e.push(format!("source.publishedAt: invalid datetime '{pub_at}'"));
    }
    if let Some(preview) = &r.source.preview_asset_url
        && !is_valid_https_url(preview)
    {
        e.push(format!(
            "source.previewAssetUrl: invalid https URL '{preview}'"
        ));
    }
    if !is_valid_iso_datetime(&r.source.retrieved_at) {
        e.push(format!(
            "source.retrievedAt: invalid datetime '{}'",
            r.source.retrieved_at
        ));
    }

    for (group, prov) in &r.provenance {
        if !is_valid_https_url(&prov.source_url) {
            e.push(format!("provenance.{group:?}.sourceUrl: invalid https URL"));
        }
        if !is_valid_iso_datetime(&prov.retrieved_at) {
            e.push(format!(
                "provenance.{group:?}.retrievedAt: invalid datetime"
            ));
        }
        check_opt_text(&mut e, "provenance.note", &prov.note, 500);
    }

    for (i, note) in r.validation.notes.iter().enumerate() {
        check_text(&mut e, &format!("validation.notes[{i}]"), note, 500);
    }

    if e.is_empty() {
        Ok(())
    } else {
        Err(e.join("\n"))
    }
}

pub fn validate_track_shape(t: &TrackShape) -> Result<(), String> {
    let mut e = Vec::new();
    if t.schema_version != SCHEMA_VERSION {
        e.push(format!("schemaVersion: expected {SCHEMA_VERSION}"));
    }
    if !RE_SLUG.is_match(&t.id) {
        e.push(format!("id: invalid '{}'", t.id));
    }
    check_text(&mut e, "name", &t.name, 200);
    if !(20..=5000).contains(&t.points.len()) {
        e.push(format!(
            "points: expected 20..=5000, got {}",
            t.points.len()
        ));
    }
    if t.points
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite())
    {
        e.push("points: contains non-finite value".into());
    }
    if !t.length_m.is_finite() || !(500.0..=10000.0).contains(&t.length_m) {
        e.push(format!("lengthM: out of range {}", t.length_m));
    }
    if let Some(sectors) = &t.sectors {
        for (i, s) in sectors.iter().enumerate() {
            if !(1..=3).contains(&s.index)
                || !(0..=5000).contains(&s.from)
                || !(0..=5000).contains(&s.to)
            {
                e.push(format!("sectors[{i}]: out of range"));
            }
        }
    }
    check_text(&mut e, "source.name", &t.source.name, 200);
    if !is_valid_https_url(&t.source.url) {
        e.push(format!("source.url: invalid https URL '{}'", t.source.url));
    }
    check_text(&mut e, "source.license", &t.source.license, 80);
    check_text(&mut e, "source.upstreamId", &t.source.upstream_id, 80);
    check_opt_text(&mut e, "source.note", &t.source.note, 500);

    if e.is_empty() {
        Ok(())
    } else {
        Err(e.join("\n"))
    }
}

pub fn validate_manifest(m: &Manifest) -> Result<(), String> {
    let mut e = Vec::new();
    if m.schema_version != SCHEMA_VERSION {
        e.push(format!("schemaVersion: expected {SCHEMA_VERSION}"));
    }
    if !is_valid_iso_datetime(&m.generated_at) {
        e.push(format!(
            "generatedAt: invalid datetime '{}'",
            m.generated_at
        ));
    }
    if let Some(latest) = &m.latest
        && !RE_ID.is_match(latest)
    {
        e.push(format!("latest: invalid id '{latest}'"));
    }
    for y in &m.years {
        if !(1950..=2100).contains(&y.year) {
            e.push(format!("years[].year: out of range {}", y.year));
        }
        for r in &y.races {
            if !RE_ID.is_match(&r.id) {
                e.push(format!("race.id: invalid '{}'", r.id));
            }
            if r.slug.len() > 40 || !RE_SLUG.is_match(&r.slug) {
                e.push(format!("race.slug: invalid '{}'", r.slug));
            }
            if !(1950..=2100).contains(&r.season) {
                e.push(format!("race.season: out of range {}", r.season));
            }
            if let Some(round) = r.round
                && !(1..=30).contains(&round)
            {
                e.push(format!("race.round: out of range {round}"));
            }
            check_text(&mut e, "race.name", &r.name, 200);
            check_opt_text(&mut e, "race.circuitName", &r.circuit_name, 200);
            check_opt_text(&mut e, "race.location", &r.location, 200);
            if let Some(d) = &r.start_date
                && !is_valid_iso_date(d)
            {
                e.push(format!("race.startDate: invalid date '{d}'"));
            }
            if let Some(p) = &r.published_at
                && !is_valid_iso_datetime(p)
            {
                e.push(format!("race.publishedAt: invalid datetime '{p}'"));
            }
            check_compounds(&mut e, "race.compounds", &r.compounds);
        }
    }
    if e.is_empty() {
        Ok(())
    } else {
        Err(e.join("\n"))
    }
}

pub fn parse_race_record(value: serde_json::Value) -> Result<RaceRecord, String> {
    let r: RaceRecord = serde_json::from_value(value).map_err(|err| err.to_string())?;
    validate_race_record(&r)?;
    Ok(r)
}

pub fn parse_track_shape(value: serde_json::Value) -> Result<TrackShape, String> {
    let t: TrackShape = serde_json::from_value(value).map_err(|err| err.to_string())?;
    validate_track_shape(&t)?;
    Ok(t)
}

pub fn parse_manifest(value: serde_json::Value) -> Result<Manifest, String> {
    let m: Manifest = serde_json::from_value(value).map_err(|err| err.to_string())?;
    validate_manifest(&m)?;
    Ok(m)
}

/// Cross-field checks that a per-field schema cannot express. Returns human-readable problems.
pub fn cross_check(record: &RaceRecord) -> Vec<String> {
    let mut problems = Vec::new();
    if let (Some(length_km), Some(laps), Some(race_distance_km)) = (
        record.circuit.length_km,
        record.circuit.laps,
        record.circuit.race_distance_km,
    ) {
        let diff = (length_km * f64::from(laps) - race_distance_km).abs();
        if diff > 1.5 {
            problems.push(format!(
                "raceDistanceKm {race_distance_km} differs from laps × length by {diff:.2} km"
            ));
        }
    }
    if let (Some(start), Some(end)) = (&record.race.start_date, &record.race.end_date)
        && start > end
    {
        problems.push("race.startDate is after race.endDate".into());
    }
    if !record.id.starts_with(&format!("{}-", record.season)) {
        problems.push("id must start with the season".into());
    }
    if let Some(compounds) = &record.compounds {
        let labels: HashSet<&str> = compounds.iter().map(|c| c.race_label.as_str()).collect();
        if labels.len() != compounds.len() {
            problems.push("duplicate compound raceLabel".into());
        }
        let ids: HashSet<&str> = compounds.iter().map(|c| c.compound.as_str()).collect();
        if ids.len() != compounds.len() {
            problems.push("duplicate compound identifier".into());
        }
    }
    problems
}
