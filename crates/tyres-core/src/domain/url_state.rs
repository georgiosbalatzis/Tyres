use std::sync::LazyLock;

use regex::Regex;
use url::form_urlencoded;

use super::schema::{Manifest, ManifestRace};
use super::selection::{find_race, pick_latest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requested {
    pub year: Option<i32>,
    pub race: Option<String>,
}

static RE_YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}$").unwrap());
static RE_SLUG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9-]{1,40}$").unwrap());

/// Reads the requested race from the URL. Query (?year=&race=) wins over the static path (/{year}/{slug}/).
pub fn parse_location(pathname: &str, search: &str, base: &str) -> Requested {
    let q_str = search.strip_prefix('?').unwrap_or(search);
    let mut q_year: Option<String> = None;
    let mut q_race: Option<String> = None;
    for (k, v) in form_urlencoded::parse(q_str.as_bytes()) {
        if k == "year" && q_year.is_none() {
            q_year = Some(v.into_owned());
        } else if k == "race" && q_race.is_none() {
            q_race = Some(v.to_lowercase());
        }
    }

    let rel = pathname
        .strip_prefix(base)
        .unwrap_or_else(|| pathname.trim_start_matches('/'));
    let lower_rel = rel.to_lowercase();
    let mut segs = lower_rel.split('/').filter(|s| !s.is_empty());
    let p_year = segs.next().map(ToOwned::to_owned);
    let p_race = segs.next().map(ToOwned::to_owned);

    let year_raw = q_year.as_deref().or(p_year.as_deref());
    let race_raw = q_race.as_deref().or_else(|| {
        if q_year.is_some() {
            None
        } else {
            p_race.as_deref()
        }
    });

    Requested {
        year: year_raw
            .filter(|s| RE_YEAR.is_match(s))
            .and_then(|s| s.parse().ok()),
        race: race_raw
            .filter(|s| RE_SLUG.is_match(s))
            .map(ToOwned::to_owned),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveNotice {
    NoRace { race: String, year: i32 },
    NoYear { year: i32 },
    NoSeason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub race: Option<ManifestRace>,
    pub notice: Option<ResolveNotice>,
}

pub fn resolve_request(
    manifest: &Manifest,
    req: &Requested,
    latest: Option<&ManifestRace>,
) -> Resolution {
    match (req.year, req.race.as_deref()) {
        (None, None) => Resolution {
            race: latest.cloned(),
            notice: None,
        },
        (Some(year), Some(race)) => {
            if let Some(hit) = find_race(manifest, year, race) {
                return Resolution {
                    race: Some(hit.clone()),
                    notice: None,
                };
            }
            let has_year = manifest.years.iter().any(|y| y.year == year);
            Resolution {
                race: latest.cloned(),
                notice: Some(if has_year {
                    ResolveNotice::NoRace {
                        race: race.to_string(),
                        year,
                    }
                } else {
                    ResolveNotice::NoYear { year }
                }),
            }
        }
        (Some(year), None) => {
            let races = manifest
                .years
                .iter()
                .find(|y| y.year == year)
                .map(|y| y.races.as_slice())
                .unwrap_or(&[]);
            if let Some(in_year) = pick_latest(races) {
                Resolution {
                    race: Some(in_year),
                    notice: None,
                }
            } else {
                Resolution {
                    race: latest.cloned(),
                    notice: Some(ResolveNotice::NoYear { year }),
                }
            }
        }
        (None, Some(_)) => Resolution {
            race: latest.cloned(),
            notice: Some(ResolveNotice::NoSeason),
        },
    }
}

pub fn race_path(base: &str, season: i32, slug: &str) -> String {
    format!("{base}{season}/{slug}/")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmbedLang {
    El,
    En,
}

impl EmbedLang {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::El => "el",
            Self::En => "en",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "el" => Some(Self::El),
            "en" => Some(Self::En),
            _ => None,
        }
    }
}

pub const EMBED_LANGS: [EmbedLang; 2] = [EmbedLang::El, EmbedLang::En];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmbedPanel {
    Summary,
    Compounds,
    Demands,
    Car,
    Setup,
    Circuit,
    CircuitInfo,
    Weather,
    ThreeD,
}

impl EmbedPanel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Compounds => "compounds",
            Self::Demands => "demands",
            Self::Car => "car",
            Self::Setup => "setup",
            Self::Circuit => "circuit",
            Self::CircuitInfo => "circuit-info",
            Self::Weather => "weather",
            Self::ThreeD => "3d",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "summary" => Some(Self::Summary),
            "compounds" => Some(Self::Compounds),
            "demands" => Some(Self::Demands),
            "car" => Some(Self::Car),
            "setup" => Some(Self::Setup),
            "circuit" => Some(Self::Circuit),
            "circuit-info" => Some(Self::CircuitInfo),
            "weather" => Some(Self::Weather),
            "3d" => Some(Self::ThreeD),
            _ => None,
        }
    }
}

pub const EMBED_PANELS: [EmbedPanel; 9] = [
    EmbedPanel::Summary,
    EmbedPanel::Compounds,
    EmbedPanel::Demands,
    EmbedPanel::Car,
    EmbedPanel::Setup,
    EmbedPanel::Circuit,
    EmbedPanel::CircuitInfo,
    EmbedPanel::Weather,
    EmbedPanel::ThreeD,
];

pub const IMAGE_PANELS: [EmbedPanel; 8] = [
    EmbedPanel::Summary,
    EmbedPanel::Compounds,
    EmbedPanel::Demands,
    EmbedPanel::Car,
    EmbedPanel::Setup,
    EmbedPanel::Circuit,
    EmbedPanel::CircuitInfo,
    EmbedPanel::Weather,
];

pub const PANEL_IMAGE_WIDTH: u32 = 720;
pub const PANEL_IMAGE_MARGIN: u32 = 40;
pub const PANEL_IMAGE_SCALE: u32 = 2;

pub fn embed_path(
    base: &str,
    lang: EmbedLang,
    season: i32,
    slug: &str,
    panel: EmbedPanel,
) -> String {
    format!(
        "{base}embed/{}/{season}/{slug}/{}/",
        lang.as_str(),
        panel.as_str()
    )
}

pub fn embed_image_path(
    base: &str,
    lang: EmbedLang,
    season: i32,
    slug: &str,
    panel: EmbedPanel,
) -> String {
    format!(
        "{base}img/{}/{season}/{slug}/{}.png",
        lang.as_str(),
        panel.as_str()
    )
}

pub fn season_embed_path(base: &str, lang: EmbedLang, season: i32) -> String {
    format!("{base}embed/{}/{season}/season/", lang.as_str())
}

pub fn season_image_path(base: &str, lang: EmbedLang, season: i32) -> String {
    format!("{base}img/{}/{season}/season.png", lang.as_str())
}
