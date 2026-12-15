use serde::{Deserialize, Serialize};

use super::schema::RaceRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CarView {
    #[serde(rename = "longitudinal")]
    Longitudinal,
    #[serde(rename = "lateral")]
    Lateral,
    #[serde(rename = "stress")]
    Stress,
    #[serde(rename = "brakingTraction")]
    BrakingTraction,
    #[serde(rename = "pressures")]
    Pressures,
}

impl CarView {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Longitudinal => "longitudinal",
            Self::Lateral => "lateral",
            Self::Stress => "stress",
            Self::BrakingTraction => "brakingTraction",
            Self::Pressures => "pressures",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "longitudinal" => Some(Self::Longitudinal),
            "lateral" => Some(Self::Lateral),
            "stress" => Some(Self::Stress),
            "brakingTraction" => Some(Self::BrakingTraction),
            "pressures" => Some(Self::Pressures),
            _ => None,
        }
    }
}

pub const CAR_VIEWS: [CarView; 5] = [
    CarView::Longitudinal,
    CarView::Lateral,
    CarView::Stress,
    CarView::BrakingTraction,
    CarView::Pressures,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Corner {
    FL,
    FR,
    RL,
    RR,
}

impl Corner {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FL => "FL",
            Self::FR => "FR",
            Self::RL => "RL",
            Self::RR => "RR",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "FL" => Some(Self::FL),
            "FR" => Some(Self::FR),
            "RL" => Some(Self::RL),
            "RR" => Some(Self::RR),
            _ => None,
        }
    }
}

pub const CORNERS: [Corner; 4] = [Corner::FL, Corner::FR, Corner::RL, Corner::RR];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreadPattern {
    Centre,
    Shoulder,
    Even,
}

impl TreadPattern {
    pub const fn id(self) -> f32 {
        match self {
            Self::Centre => 0.0,
            Self::Shoulder => 1.0,
            Self::Even => 2.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CornerValue {
    pub intensity: Option<f64>,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CornersMap {
    pub fl: CornerValue,
    pub fr: CornerValue,
    pub rl: CornerValue,
    pub rr: CornerValue,
}

impl CornersMap {
    pub fn get(&self, c: Corner) -> &CornerValue {
        match c {
            Corner::FL => &self.fl,
            Corner::FR => &self.fr,
            Corner::RL => &self.rl,
            Corner::RR => &self.rr,
        }
    }

    fn same(v: CornerValue) -> Self {
        Self {
            fl: v.clone(),
            fr: v.clone(),
            rl: v.clone(),
            rr: v,
        }
    }

    fn axle(front: CornerValue, rear: CornerValue) -> Self {
        Self {
            fl: front.clone(),
            fr: front,
            rl: rear.clone(),
            rr: rear,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DerivedView {
    pub view: CarView,
    pub pattern: TreadPattern,
    pub method: String,
    pub corners: CornersMap,
}

pub const PRESSURE_SCALE_MIN: f64 = 18.0;
pub const PRESSURE_SCALE_MAX: f64 = 30.0;

pub fn norm(rating: Option<i32>) -> Option<f64> {
    rating.map(|r| ((f64::from(r) - 1.0) / 4.0).clamp(0.0, 1.0))
}

pub fn mix(a: Option<f64>, wa: f64, b: Option<f64>, wb: f64) -> Option<f64> {
    match (a, b) {
        (None, None) => None,
        (None, Some(b)) => Some(b),
        (Some(a), None) => Some(a),
        (Some(a), Some(b)) => Some((a * wa + b * wb) / (wa + wb)),
    }
}

fn fmt_el_fixed(v: f64, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', ",")
}

fn rating_text(r: Option<i32>, what: &str) -> String {
    match r {
        None => "Δεν δόθηκε".to_string(),
        Some(v) => format!("{v} / 5 {what}"),
    }
}

pub fn derive_view(record: &RaceRecord, view: CarView) -> DerivedView {
    let c = &record.characteristics;
    let braking = norm(c.braking);
    let traction = norm(c.traction);

    match view {
        CarView::Longitudinal => {
            let both = braking.is_some() && traction.is_some();
            let front = if both {
                mix(braking, 0.65, traction, 0.35)
            } else {
                None
            };
            let rear = if both {
                mix(braking, 0.35, traction, 0.65)
            } else {
                None
            };
            let shown = |v: Option<f64>| match v {
                None => "Δεν δόθηκε".to_string(),
                Some(x) => format!("{} / 5 παράγωγο", fmt_el_fixed(1.0 + 4.0 * x, 1)),
            };
            let b_str = c
                .braking
                .map(|x| x.to_string())
                .unwrap_or_else(|| "–".into());
            let t_str = c
                .traction
                .map(|x| x.to_string())
                .unwrap_or_else(|| "–".into());
            DerivedView {
                view,
                pattern: TreadPattern::Centre,
                method: format!(
                    "Από φρενάρισμα {b_str} / 5 και πρόσφυση {t_str} / 5: τα εμπρός ζυγίζουν 65 % φρενάρισμα και 35 % πρόσφυση, τα πίσω αντίστροφα. Αριστερά και δεξιά εμφανίζονται ίσα, επειδή η Pirelli δεν δημοσιεύει τιμές ανά πλευρά."
                ),
                corners: CornersMap::axle(
                    CornerValue {
                        intensity: front,
                        display: shown(front),
                    },
                    CornerValue {
                        intensity: rear,
                        display: shown(rear),
                    },
                ),
            }
        }
        CarView::Lateral => DerivedView {
            view,
            pattern: TreadPattern::Shoulder,
            method: "Η βαθμολογία πλευρικών φορτίων εφαρμόζεται και στα τέσσερα ελαστικά, με έμφαση στους ώμους, όπου δρα το φορτίο στις στροφές.".into(),
            corners: CornersMap::same(CornerValue {
                intensity: norm(c.lateral),
                display: rating_text(c.lateral, "πλευρικά"),
            }),
        },
        CarView::Stress => DerivedView {
            view,
            pattern: TreadPattern::Even,
            method: "Η συνολική βαθμολογία καταπόνησης εφαρμόζεται ομοιόμορφα και στα τέσσερα ελαστικά.".into(),
            corners: CornersMap::same(CornerValue {
                intensity: norm(c.tyre_stress),
                display: rating_text(c.tyre_stress, "καταπόνηση"),
            }),
        },
        CarView::BrakingTraction => DerivedView {
            view,
            pattern: TreadPattern::Centre,
            method: "Τα εμπρός ελαστικά δείχνουν τη βαθμολογία φρεναρίσματος, τα πίσω τη βαθμολογία πρόσφυσης.".into(),
            corners: CornersMap::axle(
                CornerValue {
                    intensity: braking,
                    display: rating_text(c.braking, "φρενάρισμα"),
                },
                CornerValue {
                    intensity: traction,
                    display: rating_text(c.traction, "πρόσφυση"),
                },
            ),
        },
        CarView::Pressures => {
            let p = record.setup.minimum_starting_pressure_psi.as_ref();
            let to_intensity = |psi: Option<f64>| {
                psi.map(|v| {
                    ((v - PRESSURE_SCALE_MIN) / (PRESSURE_SCALE_MAX - PRESSURE_SCALE_MIN))
                        .clamp(0.0, 1.0)
                })
            };
            let shown = |psi: Option<f64>| match psi {
                None => "Δεν δόθηκε".to_string(),
                Some(v) => format!("{} psi ελάχιστο", fmt_el_fixed(v, 1)),
            };
            DerivedView {
                view,
                pattern: TreadPattern::Even,
                method: format!(
                    "Οι επίσημες ελάχιστες πιέσεις εκκίνησης τοποθετημένες σε χρωματική κλίμακα {}–{} psi, για σύγκριση μεταξύ πιστών.",
                    PRESSURE_SCALE_MIN as i32, PRESSURE_SCALE_MAX as i32
                ),
                corners: CornersMap::axle(
                    CornerValue {
                        intensity: to_intensity(p.and_then(|x| x.front)),
                        display: shown(p.and_then(|x| x.front)),
                    },
                    CornerValue {
                        intensity: to_intensity(p.and_then(|x| x.rear)),
                        display: shown(p.and_then(|x| x.rear)),
                    },
                ),
            }
        }
    }
}

pub const HEAT_STOPS: [&str; 5] = ["#2f8f9d", "#7fb069", "#e9c46a", "#f08c3a", "#d9412b"];
pub const NO_DATA_COLOUR: &str = "#4a5058";

pub fn heat_colour(intensity: Option<f64>) -> String {
    let Some(v) = intensity else {
        return NO_DATA_COLOUR.to_string();
    };
    if v.is_nan() {
        return NO_DATA_COLOUR.to_string();
    }
    let t = v.clamp(0.0, 1.0) * (HEAT_STOPS.len() - 1) as f64;
    let i = (t.floor() as usize).min(HEAT_STOPS.len() - 2);
    lerp_hex(HEAT_STOPS[i], HEAT_STOPS[i + 1], t - i as f64)
}

pub fn heat_colour_rgb_srgb(intensity: Option<f64>) -> [f32; 3] {
    let hex = heat_colour(intensity);
    parse_hex_rgb(&hex)
}

pub fn parse_hex_rgb(hex: &str) -> [f32; 3] {
    let h = hex.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0x4a5058);
    let r = ((v >> 16) & 255) as f32 / 255.0;
    let g = ((v >> 8) & 255) as f32 / 255.0;
    let b = (v & 255) as f32 / 255.0;
    [r, g, b]
}

fn lerp_hex(a: &str, b: &str, t: f64) -> String {
    let pa = u32::from_str_radix(&a[1..], 16).unwrap_or(0);
    let pb = u32::from_str_radix(&b[1..], 16).unwrap_or(0);
    let ch = |shift: u32| -> u32 {
        let ca = ((pa >> shift) & 255) as f64;
        let cb = ((pb >> shift) & 255) as f64;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    format!("#{:06x}", (ch(16) << 16) | (ch(8) << 8) | ch(0))
}
