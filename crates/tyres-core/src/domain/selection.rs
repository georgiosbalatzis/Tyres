use std::cmp::Ordering;

use chrono::DateTime;

use super::schema::{Manifest, ManifestRace};

fn published_ms(r: &ManifestRace) -> Option<i64> {
    r.published_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp_millis())
}

/// Deterministic ordering, most recent first:
/// 1. publishedAt (records without it sort after all records that have it)
/// 2. season
/// 3. round
/// 4. startDate
/// 5. id (ascending)
pub fn compare_latest(a: &ManifestRace, b: &ManifestRace) -> Ordering {
    let pa = published_ms(a);
    let pb = published_ms(b);
    if pa != pb {
        return match (pa, pb) {
            (Some(x), Some(y)) => y.cmp(&x),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
    }
    if a.season != b.season {
        return b.season.cmp(&a.season);
    }
    let ra = a.round.unwrap_or(-1);
    let rb = b.round.unwrap_or(-1);
    if ra != rb {
        return rb.cmp(&ra);
    }
    let da = a.start_date.as_deref().unwrap_or("");
    let db = b.start_date.as_deref().unwrap_or("");
    if da != db {
        return db.cmp(da);
    }
    a.id.cmp(&b.id)
}

pub fn pick_latest(races: &[ManifestRace]) -> Option<ManifestRace> {
    races.iter().min_by(|a, b| compare_latest(a, b)).cloned()
}

pub fn all_races(manifest: &Manifest) -> Vec<&ManifestRace> {
    manifest.years.iter().flat_map(|y| y.races.iter()).collect()
}

pub fn find_race<'a>(
    manifest: &'a Manifest,
    year: i32,
    slug_or_id: &str,
) -> Option<&'a ManifestRace> {
    let races = manifest
        .years
        .iter()
        .find(|y| y.year == year)
        .map(|y| y.races.as_slice())
        .unwrap_or(&[]);
    let key = slug_or_id.to_lowercase();
    let prefixed = format!("{year}-{key}");
    races
        .iter()
        .find(|r| r.slug == key || r.id == key || r.id == prefixed)
}

/// Races of a season in calendar order (round, then start date, then id).
pub fn races_in_year(manifest: &Manifest, year: i32) -> Vec<ManifestRace> {
    let mut races = manifest
        .years
        .iter()
        .find(|y| y.year == year)
        .map(|y| y.races.clone())
        .unwrap_or_default();
    races.sort_by(|a, b| {
        a.round
            .unwrap_or(99)
            .cmp(&b.round.unwrap_or(99))
            .then_with(|| {
                a.start_date
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.start_date.as_deref().unwrap_or(""))
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    races
}

/// Switching season: keep the same circuit if that season visited it, otherwise
/// go to that season's latest-published preview.
pub fn race_for_year_change(
    manifest: &Manifest,
    year: i32,
    current: Option<&ManifestRace>,
) -> Option<ManifestRace> {
    let races = races_in_year(manifest, year);
    if races.is_empty() {
        return None;
    }
    if let Some(cur) = current
        && let Some(same) = races.iter().find(|r| r.slug == cur.slug)
    {
        return Some(same.clone());
    }
    pick_latest(&races)
}

/// Previous/next in a single chronological list across seasons.
pub fn neighbours(
    manifest: &Manifest,
    current: &ManifestRace,
) -> (Option<ManifestRace>, Option<ManifestRace>) {
    let mut years: Vec<i32> = manifest.years.iter().map(|y| y.year).collect();
    years.sort_unstable();
    let ordered: Vec<ManifestRace> = years
        .into_iter()
        .flat_map(|y| races_in_year(manifest, y))
        .collect();
    let Some(i) = ordered.iter().position(|r| r.id == current.id) else {
        return (None, None);
    };
    let prev = if i > 0 {
        ordered.get(i - 1).cloned()
    } else {
        None
    };
    let next = ordered.get(i + 1).cloned();
    (prev, next)
}
