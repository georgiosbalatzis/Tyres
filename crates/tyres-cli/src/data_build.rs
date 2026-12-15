use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use chrono::{NaiveDate, SecondsFormat, Utc};
use schemars::schema_for;
use serde_json::Value;
use tyres_core::domain::schema::{
    DataStatus, Manifest, ManifestRace, ManifestYear, RaceRecord, SCHEMA_VERSION, TrackShape,
    cross_check, parse_race_record, parse_track_shape, validate_manifest,
};
use tyres_core::domain::selection::{compare_latest, pick_latest};
use tyres_core::domain::weekend::{Weekend, parse_weekend, weekend_problems};
use tyres_core::ui::countdown::{CALENDAR, CalendarEntry};
use walkdir::WalkDir;

use crate::merge::merge_record;

pub struct BuildDataOptions {
    pub root: PathBuf,
    pub out_dir: PathBuf,
    pub allow_fixtures: bool,
    pub write: bool,
}

pub struct BuildDataResult {
    pub manifest: Manifest,
    pub records: Vec<RaceRecord>,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn calendar_round_for_weekend(
    season: i32,
    weekend_dates: Option<&[String]>,
    calendar: &[CalendarEntry],
) -> Option<i32> {
    let race_date_str = weekend_dates?.last()?;
    let race_day = NaiveDate::parse_from_str(race_date_str, "%Y-%m-%d").ok()?;
    let season_races: Vec<&CalendarEntry> = calendar
        .iter()
        .filter(|e| e.start.get(0..4).and_then(|s| s.parse::<i32>().ok()) == Some(season))
        .collect();
    let mut matches = Vec::new();
    for (i, entry) in season_races.iter().enumerate() {
        if let Some(d_str) = entry.start.get(0..10)
            && let Ok(start_day) = NaiveDate::parse_from_str(d_str, "%Y-%m-%d")
            && (start_day - race_day).num_days().abs() <= 1
        {
            matches.push((i + 1) as i32);
        }
    }
    if matches.len() == 1 {
        Some(matches[0])
    } else {
        None
    }
}

pub fn json_files(dir: &Path) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    if !dir.exists() {
        return found;
    }
    for entry in WalkDir::new(dir).into_iter().filter_map(Result::ok) {
        if entry.file_type().is_file()
            && let Some(name) = entry.file_name().to_str()
            && let Some(stem) = name.strip_suffix(".json")
        {
            found.insert(stem.to_string(), entry.path().to_path_buf());
        }
    }
    found
}

fn read_json(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn build_data(opts: &BuildDataOptions) -> Result<BuildDataResult> {
    let data_dir = opts.root.join("data");
    let generated = json_files(&data_dir.join("generated"));
    let overrides = json_files(&data_dir.join("overrides"));

    let mut ids = BTreeSet::new();
    for k in generated.keys().chain(overrides.keys()) {
        ids.insert(k.clone());
    }

    let mut problems = Vec::new();
    let mut warnings = Vec::new();
    let mut records = Vec::new();
    let mut overridden_rounds = HashSet::new();

    for id in ids {
        let g = match generated.get(&id) {
            Some(p) => match read_json(p) {
                Ok(v) => Some(v),
                Err(e) => {
                    problems.push(format!("{id}: {e}"));
                    continue;
                }
            },
            None => None,
        };
        let o = match overrides.get(&id) {
            Some(p) => match read_json(p) {
                Ok(v) => Some(v),
                Err(e) => {
                    problems.push(format!("{id}: {e}"));
                    continue;
                }
            },
            None => None,
        };
        if let Some(ov) = o.as_ref().and_then(Value::as_object)
            && ov.contains_key("round")
        {
            overridden_rounds.insert(id.clone());
        }
        let merged = merge_record(g.as_ref(), o.as_ref());
        for c in merged.conflicts {
            warnings.push(format!(
                "{id}: override replaces generated {} ({} → {})",
                c.path, c.generated, c.override_val
            ));
        }
        let record = match parse_race_record(merged.value) {
            Ok(r) => r,
            Err(e) => {
                problems.push(format!("{id}: schema\n{e}"));
                continue;
            }
        };
        if record.id != id {
            problems.push(format!(
                "{id}: file name does not match id \"{}\"",
                record.id
            ));
            continue;
        }
        let cross = cross_check(&record);
        if !cross.is_empty() {
            for p in cross {
                problems.push(format!("{id}: {p}"));
            }
            continue;
        }
        if record.validation.status == DataStatus::Fixture && !opts.allow_fixtures {
            warnings.push(format!(
                "{id}: fixture skipped (use --allow-fixtures for local testing)"
            ));
            continue;
        }
        records.push(record);
    }

    // Unique season/slug
    let mut seen_slugs: HashMap<String, String> = HashMap::new();
    let mut deduped = Vec::with_capacity(records.len());
    for r in records {
        let key = format!("{}/{}", r.season, r.slug);
        if let Some(prev) = seen_slugs.get(&key) {
            problems.push(format!(
                "{}: slug \"{}\" already used by {prev} — set a distinct slug in its override",
                r.id, r.slug
            ));
        } else {
            seen_slugs.insert(key, r.id.clone());
            deduped.push(r);
        }
    }
    let mut records = deduped;

    // Weekends
    let mut weekends: BTreeMap<String, Weekend> = BTreeMap::new();
    for (id, file) in json_files(&data_dir.join("weekends")) {
        match read_json(&file)
            .map_err(|e| e.to_string())
            .and_then(parse_weekend)
        {
            Ok(w) if w.race_id == id && weekend_problems(&w).is_empty() => {
                weekends.insert(id, w);
            }
            Ok(_) => {
                problems.push(format!("weekend {id}: invalid dates or schedule"));
            }
            Err(e) => {
                problems.push(format!("weekend {id}: {e}"));
            }
        }
    }

    // Reconcile mis-numbered upstream Pirelli filenames against official season calendar
    for r in &mut records {
        if overridden_rounds.contains(&r.id) {
            continue;
        }
        let dates = weekends.get(&r.id).map(|w| w.dates.as_slice());
        if let Some(cal_round) = calendar_round_for_weekend(r.season, dates, CALENDAR)
            && Some(cal_round) != r.round
        {
            warnings.push(format!(
                "{}: round {} corrected to {cal_round} from official season calendar (mis-numbered upstream media file)",
                r.id,
                r.round.map(|n| n.to_string()).unwrap_or_else(|| "null".into())
            ));
            r.round = Some(cal_round);
        }
    }

    // Duplicate rounds warning
    let mut rounds: HashMap<String, String> = HashMap::new();
    for r in &records {
        if let Some(round) = r.round {
            let key = format!("{}/R{round}", r.season);
            if let Some(prev) = rounds.get(&key) {
                warnings.push(format!(
                    "{}: round {round} also used by {prev} — check the source and set \"round\" in an override",
                    r.id
                ));
            } else {
                rounds.insert(key, r.id.clone());
            }
        }
    }

    // Tracks
    let mut tracks: BTreeMap<String, TrackShape> = BTreeMap::new();
    for (id, file) in json_files(&data_dir.join("tracks")) {
        match read_json(&file)
            .map_err(|e| e.to_string())
            .and_then(parse_track_shape)
        {
            Ok(t) if t.id == id => {
                tracks.insert(id, t);
            }
            Ok(_) => problems.push(format!("track {id}: id mismatch")),
            Err(e) => problems.push(format!("track {id}: {e}")),
        }
    }
    for r in &records {
        if let Some(tid) = &r.circuit.track_id
            && !tracks.contains_key(tid)
        {
            warnings.push(format!(
                "{}: no track shape \"{tid}\" (circuit view will show a placeholder)",
                r.id
            ));
        }
    }

    if records.is_empty() {
        for p in &problems {
            eprintln!("{p}");
        }
        bail!("No publishable races.");
    }

    let summaries: Vec<ManifestRace> = records
        .iter()
        .map(|r| ManifestRace {
            id: r.id.clone(),
            slug: r.slug.clone(),
            season: r.season,
            round: r.round,
            name: r.race.name.clone(),
            circuit_name: r.circuit.name.clone(),
            location: r.race.location.clone(),
            start_date: r.race.start_date.clone(),
            published_at: r.source.published_at.clone(),
            status: r.validation.status,
            compounds: r.compounds.clone(),
        })
        .collect();

    let mut years: Vec<i32> = summaries
        .iter()
        .map(|r| r.season)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    years.sort_by(|a, b| b.cmp(a));

    let manifest = Manifest {
        schema_version: SCHEMA_VERSION,
        generated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        latest: pick_latest(&summaries).map(|r| r.id),
        years: years
            .into_iter()
            .map(|year| {
                let mut races: Vec<ManifestRace> = summaries
                    .iter()
                    .filter(|r| r.season == year)
                    .cloned()
                    .collect();
                races.sort_by(|a, b| {
                    a.round
                        .unwrap_or(99)
                        .cmp(&b.round.unwrap_or(99))
                        .then_with(|| compare_latest(a, b))
                });
                ManifestYear { year, races }
            })
            .collect(),
    };
    if let Err(e) = validate_manifest(&manifest) {
        bail!("Manifest invalid:\n{e}");
    }

    if !opts.write {
        return Ok(BuildDataResult {
            manifest,
            records,
            problems,
            warnings,
        });
    }

    if opts.out_dir.exists() {
        fs::remove_dir_all(&opts.out_dir)?;
    }
    fs::create_dir_all(opts.out_dir.join("races"))?;
    fs::create_dir_all(opts.out_dir.join("tracks"))?;
    fs::create_dir_all(opts.out_dir.join("weekends"))?;

    fs::write(
        opts.out_dir.join("manifest.json"),
        serde_json::to_string(&manifest)?,
    )?;
    for r in &records {
        fs::write(
            opts.out_dir.join("races").join(format!("{}.json", r.id)),
            serde_json::to_string(r)?,
        )?;
    }
    for (id, t) in &tracks {
        fs::write(
            opts.out_dir.join("tracks").join(format!("{id}.json")),
            serde_json::to_string(t)?,
        )?;
    }
    for r in &records {
        let w = weekends.get(&r.id);
        fs::write(
            opts.out_dir.join("weekends").join(format!("{}.json", r.id)),
            serde_json::to_string(&w)?,
        )?;
    }

    // Keep published JSON Schemas in sync with Rust domain types
    let schemas_dir = data_dir.join("schemas");
    fs::create_dir_all(&schemas_dir)?;
    let schemas = [
        (
            "race",
            serde_json::to_string_pretty(&schema_for!(RaceRecord))?,
        ),
        (
            "track",
            serde_json::to_string_pretty(&schema_for!(TrackShape))?,
        ),
        (
            "manifest",
            serde_json::to_string_pretty(&schema_for!(Manifest))?,
        ),
        (
            "weekend",
            serde_json::to_string_pretty(&schema_for!(Weekend))?,
        ),
    ];
    for (name, json) in schemas {
        fs::write(
            schemas_dir.join(format!("{name}.schema.json")),
            format!("{json}\n"),
        )?;
    }

    Ok(BuildDataResult {
        manifest,
        records,
        problems,
        warnings,
    })
}
