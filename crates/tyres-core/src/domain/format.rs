use super::schema::{CharacteristicKey, RaceRecord};

pub const NOT_PROVIDED: &str = "Not provided";

pub const CHARACTERISTICS: [CharacteristicKey; 8] = [
    CharacteristicKey::Traction,
    CharacteristicKey::Braking,
    CharacteristicKey::TyreStress,
    CharacteristicKey::AsphaltAbrasion,
    CharacteristicKey::AsphaltGrip,
    CharacteristicKey::Lateral,
    CharacteristicKey::TrackEvolution,
    CharacteristicKey::Downforce,
];

/// Ratings shown for a record: the seven core ones always, downforce only when the source format includes it.
pub fn characteristics_for(record: &RaceRecord) -> Vec<CharacteristicKey> {
    CHARACTERISTICS
        .iter()
        .copied()
        .filter(|&k| {
            k != CharacteristicKey::Downforce || record.characteristics.downforce.is_some()
        })
        .collect()
}

pub const RACE_LABEL_ORDER: [&str; 3] = ["hard", "medium", "soft"];

pub fn race_label_rank(label: &str) -> isize {
    RACE_LABEL_ORDER
        .iter()
        .position(|&x| x == label)
        .map(|i| i as isize)
        .unwrap_or(-1)
}

pub fn fixed(value: Option<f64>, digits: usize, unit: &str) -> String {
    match value {
        None => NOT_PROVIDED.to_string(),
        Some(v) => format!("{v:.digits$}{unit}"),
    }
}

pub fn signed_deg(value: Option<f64>) -> String {
    match value {
        None => NOT_PROVIDED.to_string(),
        Some(v) => format!("{}{:.2}°", if v < 0.0 { "−" } else { "" }, v.abs()),
    }
}

pub fn compound_css_var(race_label: &str) -> String {
    if RACE_LABEL_ORDER.contains(&race_label) {
        format!("var(--c-{race_label})")
    } else {
        "var(--c-text-2)".to_string()
    }
}
