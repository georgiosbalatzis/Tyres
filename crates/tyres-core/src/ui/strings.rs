use std::sync::LazyLock;

use chrono::{DateTime, Datelike, NaiveDate, Timelike};
use regex::Regex;

use crate::domain::derived_metrics::{CarView, Corner};
use crate::domain::schema::{CharacteristicKey, DataStatus, PitStopKind, RaceInfo};
use crate::domain::url_state::{EmbedLang, EmbedPanel, ResolveNotice};
use crate::domain::weekend::{Condition, SessionId};

static RE_PUBLISHED_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::\d{2})?(?:\.\d+)?(Z|[+-]\d{2}:\d{2})$")
        .unwrap()
});

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub lang: EmbedLang,
    pub locale: &'static str,
    pub not_provided: &'static str,
    pub rating_scale: &'static str,
    pub top_demands: &'static str,
    pub front: &'static str,
    pub rear: &'static str,
    pub min_pressure: &'static str,
    pub min_pressure_short: &'static str,
    pub min_pressure_note: &'static str,
    pub running_pressure: &'static str,
    pub camber: &'static str,
    pub slick: &'static str,
    pub length: &'static str,
    pub laps: &'static str,
    pub distance: &'static str,
    pub pit_loss: &'static str,
    pub lap_record: &'static str,
    pub ci_first_gp: &'static str,
    pub ci_first_gp_note: &'static str,
    pub ci_map_note: &'static str,
    pub ci_history_source: &'static str,
    pub ci_facts_source: &'static str,
    pub ci_outline_lead: &'static str,
    pub no_compounds: &'static str,
    pub no_track: &'static str,
    pub source: &'static str,
    pub open: &'static str,
    pub modes_label: &'static str,
    pub views_label: &'static str,
    pub load_3d: &'static str,
    pub load_note: &'static str,
    pub loading_3d: &'static str,
    pub no_gl: &'static str,
    pub failed_3d: &'static str,
    pub reset: &'static str,
    pub tyres_note: &'static str,
    pub model_credit: &'static str,
    pub season_panel: &'static str,
    pub compound_col: &'static str,
    pub previews: &'static str,
    pub low: &'static str,
    pub high: &'static str,
    pub derived: &'static str,
    pub method: &'static str,
}

pub const STRINGS_EL: Strings = Strings {
    lang: EmbedLang::El,
    locale: "el-GR",
    not_provided: "Δεν δόθηκε",
    rating_scale: "Βαθμολογία Pirelli, 1–5",
    top_demands: "Μεγαλύτερες απαιτήσεις",
    front: "Εμπρός",
    rear: "Πίσω",
    min_pressure: "Ελάχιστη πίεση εκκίνησης",
    min_pressure_short: "Ελάχ. πίεση εκκίνησης",
    min_pressure_note: "Μπορεί να αλλάξει μετά το FP2",
    running_pressure: "Αναμενόμενη πίεση λειτουργίας",
    camber: "Όριο camber στο τέλος της ευθείας",
    slick: "Slick 18 ιντσών",
    length: "Μήκος πίστας",
    laps: "Γύροι",
    distance: "Απόσταση αγώνα",
    pit_loss: "Απώλεια χρόνου στο pit stop",
    lap_record: "Ρεκόρ γύρου",
    ci_first_gp: "Πρώτο Grand Prix",
    ci_first_gp_note: "Στο Παγκόσμιο Πρωτάθλημα Formula 1",
    ci_map_note: "Δεν υπάρχουν επαληθευμένα όρια τομέων, αριθμοί στροφών ή σημείο εκκίνησης για αυτή τη χάραξη.",
    ci_history_source: "Ιστορικό πίστας: Formula 1",
    ci_facts_source: "Στοιχεία αγώνα: Pirelli",
    ci_outline_lead: "Χάραξη:",
    no_compounds: "Οι γόμες δεν έχουν ανακοινωθεί.",
    no_track: "Δεν υπάρχει ακόμη χάρτης της πίστας.",
    source: "Πηγή",
    open: "Άνοιγμα στο TYRES",
    modes_label: "Προβολή",
    views_label: "Απεικόνιση ελαστικών",
    load_3d: "Προβολή σε 3D",
    load_note: "φορτώνει περίπου 300 KB",
    loading_3d: "Φόρτωση 3D…",
    no_gl: "Το 3D δεν είναι διαθέσιμο σε αυτή τη συσκευή. Εμφανίζεται το σχέδιο.",
    failed_3d: "Το 3D δεν φόρτωσε. Εμφανίζεται το σχέδιο.",
    reset: "Επαναφορά κάμερας",
    tyres_note: "Το χρώμα στο πλάι δείχνει τον ρόλο της γόμας: λευκό Hard, κίτρινο Medium, κόκκινο Soft.",
    model_credit: "Μοντέλο: “Low Poly-F1”, salasilma13, CC BY 4.0",
    season_panel: "Γόμες ανά αγώνα",
    compound_col: "Γόμα",
    previews: "προεπισκοπήσεις Pirelli",
    low: "Χαμηλή",
    high: "Υψηλή απαίτηση",
    derived: "Παράγωγη απεικόνιση με βάση τα χαρακτηριστικά πίστας της Pirelli. Τα χρώματα δείχνουν σχετική απαίτηση, όχι θερμοκρασία.",
    method: "Μέθοδος",
};

pub const STRINGS_EN: Strings = Strings {
    lang: EmbedLang::En,
    locale: "en-GB",
    not_provided: "Not provided",
    rating_scale: "Pirelli rating, 1–5",
    top_demands: "Highest demands",
    front: "Front",
    rear: "Rear",
    min_pressure: "Minimum starting pressure",
    min_pressure_short: "Min. starting pressure",
    min_pressure_note: "Subject to change after FP2",
    running_pressure: "Expected running pressure",
    camber: "End-of-straight camber limit",
    slick: "18-inch slick",
    length: "Circuit length",
    laps: "Laps",
    distance: "Race distance",
    pit_loss: "Pit-stop time loss",
    lap_record: "Lap record",
    ci_first_gp: "First Grand Prix",
    ci_first_gp_note: "In the Formula 1 World Championship",
    ci_map_note: "Verified sector boundaries, turn numbers and a start/finish point are not available for this outline.",
    ci_history_source: "Circuit history: Formula 1",
    ci_facts_source: "Race facts: Pirelli",
    ci_outline_lead: "Outline:",
    no_compounds: "Compounds not announced yet.",
    no_track: "Track outline not available yet.",
    source: "Source",
    open: "Open in TYRES",
    modes_label: "View",
    views_label: "Tyre visualisation",
    load_3d: "View in 3D",
    load_note: "loads about 300 KB",
    loading_3d: "Loading 3D…",
    no_gl: "3D isn’t available on this device. Showing the drawing.",
    failed_3d: "The 3D view couldn’t load. Showing the drawing.",
    reset: "Reset camera",
    tyres_note: "Sidewall colour marks the weekend role: white hard, yellow medium, red soft.",
    model_credit: "Model: “Low Poly-F1”, salasilma13, CC BY 4.0",
    season_panel: "Compounds by round",
    compound_col: "Compound",
    previews: "Pirelli previews",
    low: "Low",
    high: "High demand",
    derived: "Derived visualisation based on Pirelli circuit characteristics. Colours show relative demand, not temperature.",
    method: "Method",
};

pub const fn strings(lang: EmbedLang) -> &'static Strings {
    match lang {
        EmbedLang::El => &STRINGS_EL,
        EmbedLang::En => &STRINGS_EN,
    }
}

impl Strings {
    pub const fn panel(&self, p: EmbedPanel) -> &'static str {
        match (self.lang, p) {
            (EmbedLang::El, EmbedPanel::Summary) => "Ελαστικά αγώνα",
            (EmbedLang::El, EmbedPanel::Compounds) => "Γόμες αγώνα",
            (EmbedLang::El, EmbedPanel::Demands) => "Απαιτήσεις πίστας",
            (EmbedLang::El, EmbedPanel::Car) => "Απαίτηση ανά ελαστικό",
            (EmbedLang::El, EmbedPanel::ThreeD) => "Τρισδιάστατη προβολή",
            (EmbedLang::El, EmbedPanel::Setup) => "Όρια ρυθμίσεων",
            (EmbedLang::El, EmbedPanel::Circuit) => "Η πίστα",
            (EmbedLang::El, EmbedPanel::CircuitInfo) => "Στοιχεία πίστας",
            (EmbedLang::El, EmbedPanel::Weather) => "Καιρός τριημέρου",
            (EmbedLang::En, EmbedPanel::Summary) => "Race tyres",
            (EmbedLang::En, EmbedPanel::Compounds) => "Weekend compounds",
            (EmbedLang::En, EmbedPanel::Demands) => "Track demands",
            (EmbedLang::En, EmbedPanel::Car) => "Tyre demand by corner",
            (EmbedLang::En, EmbedPanel::ThreeD) => "3D view",
            (EmbedLang::En, EmbedPanel::Setup) => "Setup limits",
            (EmbedLang::En, EmbedPanel::Circuit) => "Circuit",
            (EmbedLang::En, EmbedPanel::CircuitInfo) => "Circuit information",
            (EmbedLang::En, EmbedPanel::Weather) => "Weekend weather",
        }
    }

    pub const fn rating(&self, k: CharacteristicKey) -> &'static str {
        match (self.lang, k) {
            (EmbedLang::El, CharacteristicKey::Traction) => "Πρόσφυση",
            (EmbedLang::El, CharacteristicKey::Braking) => "Φρενάρισμα",
            (EmbedLang::El, CharacteristicKey::TyreStress) => "Καταπόνηση ελαστικών",
            (EmbedLang::El, CharacteristicKey::AsphaltAbrasion) => "Τραχύτητα ασφάλτου",
            (EmbedLang::El, CharacteristicKey::AsphaltGrip) => "Κράτημα ασφάλτου",
            (EmbedLang::El, CharacteristicKey::Lateral) => "Πλευρικά φορτία",
            (EmbedLang::El, CharacteristicKey::TrackEvolution) => "Εξέλιξη πίστας",
            (EmbedLang::El, CharacteristicKey::Downforce) => "Κάθετη δύναμη",
            (EmbedLang::En, CharacteristicKey::Traction) => "Traction",
            (EmbedLang::En, CharacteristicKey::Braking) => "Braking",
            (EmbedLang::En, CharacteristicKey::TyreStress) => "Tyre stress",
            (EmbedLang::En, CharacteristicKey::AsphaltAbrasion) => "Asphalt abrasion",
            (EmbedLang::En, CharacteristicKey::AsphaltGrip) => "Asphalt grip",
            (EmbedLang::En, CharacteristicKey::Lateral) => "Lateral",
            (EmbedLang::En, CharacteristicKey::TrackEvolution) => "Track evolution",
            (EmbedLang::En, CharacteristicKey::Downforce) => "Downforce",
        }
    }

    pub fn compound<'a>(&self, label: &'a str) -> &'a str {
        match label {
            "hard" => "Hard",
            "medium" => "Medium",
            "soft" => "Soft",
            other => other,
        }
    }

    pub const fn status(&self, s: DataStatus) -> &'static str {
        match (self.lang, s) {
            (EmbedLang::El, DataStatus::Verified) => "Επαληθευμένα",
            (EmbedLang::El, DataStatus::Transcribed) => "Μεταγραφή, προς έλεγχο",
            (EmbedLang::El, DataStatus::NeedsReview) => "Χρειάζεται έλεγχο",
            (EmbedLang::El, DataStatus::Fixture) => "Δοκιμαστικά δεδομένα",
            (EmbedLang::En, DataStatus::Verified) => "Verified",
            (EmbedLang::En, DataStatus::Transcribed) => "Transcribed, awaiting review",
            (EmbedLang::En, DataStatus::NeedsReview) => "Needs review",
            (EmbedLang::En, DataStatus::Fixture) => "Development fixture",
        }
    }

    pub const fn status_short(&self, s: DataStatus) -> &'static str {
        match (self.lang, s) {
            (EmbedLang::El, DataStatus::Verified) => "επαληθευμένα",
            (EmbedLang::El, DataStatus::Transcribed) => "μεταγραφή",
            (EmbedLang::El, DataStatus::NeedsReview) => "προς έλεγχο",
            (EmbedLang::El, DataStatus::Fixture) => "δοκιμαστικά",
            (EmbedLang::En, DataStatus::Verified) => "verified",
            (EmbedLang::En, DataStatus::Transcribed) => "transcribed",
            (EmbedLang::En, DataStatus::NeedsReview) => "needs review",
            (EmbedLang::En, DataStatus::Fixture) => "fixture",
        }
    }

    pub const fn pit_kind(&self, k: PitStopKind) -> Option<&'static str> {
        match (self.lang, k) {
            (EmbedLang::El, PitStopKind::Estimate) => Some("εκτίμηση Pirelli"),
            (EmbedLang::El, PitStopKind::Average) => Some("μέσος όρος Pirelli"),
            (EmbedLang::En, PitStopKind::Estimate) => Some("Pirelli estimate"),
            (EmbedLang::En, PitStopKind::Average) => Some("Pirelli average"),
            (_, PitStopKind::Unspecified) => None,
        }
    }

    pub const fn demand_view(&self, v: CarView) -> &'static str {
        match (self.lang, v) {
            (EmbedLang::El, CarView::Longitudinal) => "Διαμήκη φορτία",
            (EmbedLang::El, CarView::Lateral) => "Πλευρικά φορτία",
            (EmbedLang::El, CarView::Stress) => "Καταπόνηση ελαστικών",
            (EmbedLang::El, CarView::BrakingTraction) => "Φρενάρισμα / πρόσφυση",
            (EmbedLang::El, CarView::Pressures) => "Πιέσεις",
            (EmbedLang::En, CarView::Longitudinal) => "Longitudinal",
            (EmbedLang::En, CarView::Lateral) => "Lateral",
            (EmbedLang::En, CarView::Stress) => "Tyre stress",
            (EmbedLang::En, CarView::BrakingTraction) => "Braking / traction",
            (EmbedLang::En, CarView::Pressures) => "Pressures",
        }
    }

    pub fn embed_mode(&self, mode: &str) -> &'static str {
        match (self.lang, mode) {
            (EmbedLang::El, "car") => "Μονοθέσιο",
            (EmbedLang::El, "circuit") => "Πίστα",
            (EmbedLang::El, "tyres") => "Ελαστικά",
            (EmbedLang::En, "car") => "Car",
            (EmbedLang::En, "circuit") => "Circuit",
            (EmbedLang::En, "tyres") => "Tyres",
            _ => "",
        }
    }

    pub fn round(&self, n: i32) -> String {
        match self.lang {
            EmbedLang::El => format!("Αγώνας {n}"),
            EmbedLang::En => format!("Round {n}"),
        }
    }

    pub fn laps2(&self, n: i32) -> String {
        match self.lang {
            EmbedLang::El => format!("{n} γύροι"),
            EmbedLang::En => format!("{n} laps"),
        }
    }

    pub fn outline(&self, name: &str, licence: &str) -> String {
        match self.lang {
            EmbedLang::El => {
                format!("Χάραξη πίστας: {name} ({licence}). Δεν σχεδιάζονται τομείς ή υψομετρικά.")
            }
            EmbedLang::En => {
                format!("Outline: {name} ({licence}). Sectors and elevation are not drawn.")
            }
        }
    }

    pub fn ci_outline_label(&self, name: &str) -> String {
        match self.lang {
            EmbedLang::El => format!("Χάραξη της πίστας {name}"),
            EmbedLang::En => format!("Outline of {name}"),
        }
    }

    pub fn season_title(&self, y: i32) -> String {
        match self.lang {
            EmbedLang::El => format!("Επιλογές γομών, σεζόν {y}"),
            EmbedLang::En => format!("Compound choices, {y} season"),
        }
    }

    pub fn rounds_note(&self, n: usize) -> String {
        match self.lang {
            EmbedLang::El => format!("{n} αγώνες με δημοσιευμένη προεπισκόπηση της Pirelli"),
            EmbedLang::En => format!("{n} rounds with a published Pirelli preview"),
        }
    }

    pub fn plan_label(&self, view: &str) -> String {
        match self.lang {
            EmbedLang::El => format!("Κάτοψη μονοθεσίου: {view} ανά ελαστικό"),
            EmbedLang::En => format!("Car plan view: {view} by tyre"),
        }
    }
}

/* ------------------------------------------------------------------ locale formatting */

const MONTHS_EL_SHORT: [&str; 12] = [
    "Ιαν", "Φεβ", "Μαρ", "Απρ", "Μαΐ", "Ιουν", "Ιουλ", "Αυγ", "Σεπ", "Οκτ", "Νοε", "Δεκ",
];
const MONTHS_EL_LONG: [&str; 12] = [
    "Ιανουαρίου",
    "Φεβρουαρίου",
    "Μαρτίου",
    "Απριλίου",
    "Μαΐου",
    "Ιουνίου",
    "Ιουλίου",
    "Αυγούστου",
    "Σεπτεμβρίου",
    "Οκτωβρίου",
    "Νοεμβρίου",
    "Δεκεμβρίου",
];
const MONTHS_EN_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS_EL: [&str; 7] = [
    "Δευτέρα",
    "Τρίτη",
    "Τετάρτη",
    "Πέμπτη",
    "Παρασκευή",
    "Σάββατο",
    "Κυριακή",
];

fn insert_thousands(int_part: &str, sep: char) -> String {
    let len = int_part.len();
    if len <= 3 {
        return int_part.to_string();
    }
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

pub fn fmt_num(lang: EmbedLang, v: Option<f64>, digits: usize, unit: &str) -> Option<String> {
    let v = v?;
    let sign = if v < 0.0 { "−" } else { "" };
    let abs_str = format!("{:.digits$}", v.abs());
    let (dec_sep, grp_sep) = match lang {
        EmbedLang::El => (',', '.'),
        EmbedLang::En => ('.', ','),
    };
    let formatted = if let Some((int_part, frac_part)) = abs_str.split_once('.') {
        format!(
            "{}{dec_sep}{frac_part}",
            insert_thousands(int_part, grp_sep)
        )
    } else {
        insert_thousands(&abs_str, grp_sep)
    };
    Some(format!("{sign}{formatted}{unit}"))
}

pub fn fmt_distance_km(lang: EmbedLang, v: Option<f64>) -> String {
    let Some(v) = v else {
        return strings(lang).not_provided.to_string();
    };
    let raw = format!("{:.3}", v.abs());
    let trimmed = if let Some((int_part, frac)) = raw.split_once('.') {
        let frac = frac.trim_end_matches('0');
        let (dec_sep, grp_sep) = match lang {
            EmbedLang::El => (',', '.'),
            EmbedLang::En => ('.', ','),
        };
        let int_fmt = insert_thousands(int_part, grp_sep);
        if frac.is_empty() {
            int_fmt
        } else {
            format!("{int_fmt}{dec_sep}{frac}")
        }
    } else {
        raw
    };
    if v < 0.0 {
        format!("-{trimmed}")
    } else {
        trimmed
    }
}

fn month_short(lang: EmbedLang, month1: u32) -> &'static str {
    let idx = (month1.saturating_sub(1) as usize).min(11);
    match lang {
        EmbedLang::El => MONTHS_EL_SHORT[idx],
        EmbedLang::En => MONTHS_EN_SHORT[idx],
    }
}

fn fmt_day_month(lang: EmbedLang, d: NaiveDate) -> String {
    format!("{} {}", d.day(), month_short(lang, d.month()))
}

fn fmt_full_date(lang: EmbedLang, d: NaiveDate) -> String {
    format!("{} {} {}", d.day(), month_short(lang, d.month()), d.year())
}

pub fn fmt_dates(lang: EmbedLang, race: &RaceInfo) -> Option<String> {
    let a = NaiveDate::parse_from_str(race.start_date.as_deref()?, "%Y-%m-%d").ok()?;
    let b = NaiveDate::parse_from_str(race.end_date.as_deref()?, "%Y-%m-%d").ok()?;
    if a.month() == b.month() {
        Some(format!(
            "{}–{} {}",
            a.day(),
            fmt_day_month(lang, b),
            b.year()
        ))
    } else {
        Some(format!(
            "{} – {} {}",
            fmt_day_month(lang, a),
            fmt_day_month(lang, b),
            b.year()
        ))
    }
}

pub fn fmt_published(lang: EmbedLang, iso: Option<&str>) -> Option<String> {
    let dt = DateTime::parse_from_rfc3339(iso?).ok()?;
    Some(fmt_full_date(lang, dt.date_naive()))
}

pub fn fmt_published_time(lang: EmbedLang, iso: Option<&str>) -> Option<String> {
    let cap = RE_PUBLISHED_TIME.captures(iso?)?;
    let y: i32 = cap[1].parse().ok()?;
    let m: u32 = cap[2].parse().ok()?;
    let d: u32 = cap[3].parse().ok()?;
    let date = NaiveDate::from_ymd_opt(y, m, d)?;
    let offset = if &cap[6] == "Z" {
        "UTC".to_string()
    } else {
        format!("UTC{}", cap[6].replace(":00", ""))
    };
    Some(format!(
        "{}, {}:{} {offset}",
        fmt_full_date(lang, date),
        &cap[4],
        &cap[5]
    ))
}

pub fn fmt_el_weekday(date_str: &str) -> String {
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
        .map(|d| WEEKDAYS_EL[d.weekday().num_days_from_monday() as usize].to_string())
        .unwrap_or_else(|_| date_str.to_string())
}

pub fn fmt_el_day_month_short(date_str: &str) -> String {
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
        .map(|d| fmt_day_month(EmbedLang::El, d))
        .unwrap_or_else(|_| date_str.to_string())
}

pub fn fmt_el_weekday_day_month_long(date_str: &str) -> String {
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
        .map(|d| {
            let wd = WEEKDAYS_EL[d.weekday().num_days_from_monday() as usize];
            let m = MONTHS_EL_LONG[(d.month().saturating_sub(1) as usize).min(11)];
            format!("{wd}, {} {m}", d.day())
        })
        .unwrap_or_else(|_| date_str.to_string())
}

pub fn fmt_el_day_month_time_athens(iso: &str) -> String {
    let Ok(dt) = DateTime::parse_from_rfc3339(iso) else {
        return iso.to_string();
    };
    let athens = dt.with_timezone(&chrono_tz::Europe::Athens);
    format!(
        "{} {}, {:02}:{:02}",
        athens.day(),
        MONTHS_EL_SHORT[(athens.month().saturating_sub(1) as usize).min(11)],
        athens.hour(),
        athens.minute()
    )
}

pub fn region_name(lang: EmbedLang, code: &str) -> String {
    let pair = match code {
        "AE" => ("Ηνωμένα Αραβικά Εμιράτα", "United Arab Emirates"),
        "AR" => ("Αργεντινή", "Argentina"),
        "AT" => ("Αυστρία", "Austria"),
        "AU" => ("Αυστραλία", "Australia"),
        "AZ" => ("Αζερμπαϊτζάν", "Azerbaijan"),
        "BE" => ("Βέλγιο", "Belgium"),
        "BH" => ("Μπαχρέιν", "Bahrain"),
        "BR" => ("Βραζιλία", "Brazil"),
        "CA" => ("Καναδάς", "Canada"),
        "CH" => ("Ελβετία", "Switzerland"),
        "CN" => ("Κίνα", "China"),
        "DE" => ("Γερμανία", "Germany"),
        "ES" => ("Ισπανία", "Spain"),
        "FR" => ("Γαλλία", "France"),
        "GB" => ("Ηνωμένο Βασίλειο", "United Kingdom"),
        "GR" => ("Ελλάδα", "Greece"),
        "HU" => ("Ουγγαρία", "Hungary"),
        "IN" => ("Ινδία", "India"),
        "IT" => ("Ιταλία", "Italy"),
        "JP" => ("Ιαπωνία", "Japan"),
        "KR" => ("Νότια Κορέα", "South Korea"),
        "MC" => ("Μονακό", "Monaco"),
        "MX" => ("Μεξικό", "Mexico"),
        "MY" => ("Μαλαισία", "Malaysia"),
        "NL" => ("Ολλανδία", "Netherlands"),
        "PT" => ("Πορτογαλία", "Portugal"),
        "QA" => ("Κατάρ", "Qatar"),
        "RU" => ("Ρωσία", "Russia"),
        "SA" => ("Σαουδική Αραβία", "Saudi Arabia"),
        "SE" => ("Σουηδία", "Sweden"),
        "SG" => ("Σιγκαπούρη", "Singapore"),
        "TR" => ("Τουρκία", "Turkey"),
        "US" => ("Ηνωμένες Πολιτείες", "United States"),
        "ZA" => ("Νότια Αφρική", "South Africa"),
        _ => return code.to_string(),
    };
    match lang {
        EmbedLang::El => pair.0.to_string(),
        EmbedLang::En => pair.1.to_string(),
    }
}

/* ------------------------------------------------------------------ Greek main page copy */

pub const PAGE_HERO_DESCRIPTOR: &str = "Ελαστικά & απαιτήσεις πίστας";
pub const PAGE_HERO_TAGLINE: &str = "Κάθε γόμα, μια ιστορία.";
pub const PAGE_BAND_PREVIEW: &str = "Προεπισκόπηση Pirelli";
pub const PAGE_BAND_SLOGAN: &str = "EVERY COMPOUND COUNTS.";
pub const PAGE_SCOPE_PREV: &str = "Προηγούμενος";
pub const PAGE_SCOPE_NEXT: &str = "Επόμενος";
pub const PAGE_VIZ: &str = "Απεικόνιση";
pub const PAGE_ARIA_FACTS: &str = "Στοιχεία πίστας";
pub const PAGE_ARIA_DEMANDS_SETUP: &str = "Απαιτήσεις πίστας και ρυθμίσεις";
pub const PAGE_ARIA_CAR_VIEWS: &str = "Απεικόνιση μονοθεσίου";
pub const PAGE_ARIA_TYRES: &str = "Ελαστικά";
pub const PAGE_ASIDE_TITLE: &str = "Δελτίο ελαστικών";
pub const PAGE_ASIDE_SUB: &str = "Βαθμολογίες και όρια της Pirelli";
pub const PAGE_RATINGS_LINK: &str = "Τι σημαίνουν οι βαθμολογίες";
pub const PAGE_AUTO_ROTATE: &str = "Αυτόματη περιστροφή";
pub const PAGE_CAR_PLAN: &str = "Κάτοψη ενός γενικού μονοθεσίου Formula 1 με τα ελαστικά χρωματισμένα κατά την επιλεγμένη παράγωγη προβολή";
pub const PAGE_NO_OUTLINE_ARIA: &str = "Δεν υπάρχει χάραξη πίστας";
pub const PAGE_NO_OUTLINE: &str = "Δεν υπάρχει ακόμη χάραξη για αυτή την πίστα.";
pub const PAGE_DERIVED_LABEL: &str =
    "Παράγωγη απεικόνιση με βάση τα χαρακτηριστικά πίστας της Pirelli.";
pub const PAGE_DERIVED_NOTE: &str = "Τα χρώματα δείχνουν σχετική απαίτηση, όχι θερμοκρασία.";
pub const PAGE_CREDITS_DISCLAIMER: &str = "Ανεπίσημη απεικόνιση. Τα δεδομένα ελαστικών και πίστας προέρχονται από τις προεπισκοπήσεις της Pirelli Motorsport· κάθε σελίδα παραπέμπει στην πηγή της. Χωρίς σχέση ή έγκριση από Pirelli, Formula 1 ή FIA.";
pub const PAGE_CREDITS_SOURCES: &str = "Χαράξεις πιστών: bacinger/f1-circuits (MIT). Μοντέλο 3D: «Low Poly-F1», salasilma13 (CC BY 4.0), επαναχρωματισμένο. Γραμματοσειρές IBM Plex Sans και Barlow Condensed (SIL OFL).";

pub const PAGE_MODES_LABEL: &str = "Προβολή";
pub fn page_mode_label(mode: &str) -> &'static str {
    match mode {
        "car" => "Μονοθέσιο",
        "circuit" => "Πίστα",
        "circuit-info" => "Στοιχεία πίστας",
        "weather" => "Καιρός τριημέρου",
        "tyres" => "Ελαστικά",
        "data" => "Πίνακας",
        _ => "",
    }
}

pub const fn page_corner_label(c: Corner) -> &'static str {
    match c {
        Corner::FL => "Εμπρός αριστερά",
        Corner::FR => "Εμπρός δεξιά",
        Corner::RL => "Πίσω αριστερά",
        Corner::RR => "Πίσω δεξιά",
    }
}

pub const fn page_status_explain(s: DataStatus) -> &'static str {
    match s {
        DataStatus::Verified => "Κάθε τιμή ελέγχθηκε από άνθρωπο με την επίσημη πηγή της Pirelli.",
        DataStatus::Transcribed => {
            "Οι τιμές διαβάστηκαν από το επίσημο γραφικό της Pirelli και περιμένουν ανθρώπινο έλεγχο."
        }
        DataStatus::NeedsReview => {
            "Βρέθηκαν αυτόματα. Κάποιες τιμές δεν δημοσιεύονται ως κείμενο και δεν έχουν καταχωριστεί ακόμη."
        }
        DataStatus::Fixture => "Δοκιμαστικά δεδομένα. Δεν δημοσιεύονται.",
    }
}

pub const fn page_rating_explain(k: CharacteristicKey) -> &'static str {
    match k {
        CharacteristicKey::Traction => {
            "Πόσο ζορίζει η χάραξη τα πίσω ελαστικά στις επιταχύνσεις από αργές στροφές."
        }
        CharacteristicKey::Braking => {
            "Συχνότητα και ένταση των δυνατών φρεναρισμάτων. Τα νιώθουν κυρίως τα εμπρός ελαστικά."
        }
        CharacteristicKey::TyreStress => {
            "Η συνολική βαθμολογία της Pirelli για τις δυνάμεις που απορροφά η δομή του ελαστικού."
        }
        CharacteristicKey::AsphaltAbrasion => {
            "Πόσο τραχιά είναι η επιφάνεια. Υψηλότερη τιμή σημαίνει περισσότερη φθορά στο πέλμα."
        }
        CharacteristicKey::AsphaltGrip => {
            "Το κράτημα που δίνει η ίδια η επιφάνεια. Χαμηλό κράτημα φέρνει ολισθήσεις και υπερθέρμανση."
        }
        CharacteristicKey::Lateral => "Πλευρικά φορτία από γρήγορες και μεγάλες στροφές.",
        CharacteristicKey::TrackEvolution => {
            "Πόσο βελτιώνεται το κράτημα μέσα στο Σαββατοκύριακο, καθώς η πίστα γεμίζει λάστιχο."
        }
        CharacteristicKey::Downforce => {
            "Το επίπεδο κάθετης δύναμης που τρέχουν οι ομάδες. Δημοσιεύεται μόνο στις προεπισκοπήσεις μορφής 2025."
        }
    }
}

pub const fn page_weather_session(id: SessionId) -> &'static str {
    match id {
        SessionId::Fp1 => "FP1",
        SessionId::Fp2 => "FP2",
        SessionId::Fp3 => "FP3",
        SessionId::SprintQualifying => "SPQ",
        SessionId::Sprint => "Sprint",
        SessionId::Qualifying => "Q",
        SessionId::Race => "Αγώνας",
    }
}

pub const fn page_weather_condition(c: Condition) -> &'static str {
    match c {
        Condition::Sun => "Ηλιοφάνεια",
        Condition::Partial => "Λίγες νεφώσεις",
        Condition::Cloud => "Συννεφιά",
        Condition::Fog => "Ομίχλη",
        Condition::Drizzle => "Ψιλόβροχο",
        Condition::Rain => "Βροχή",
        Condition::Snow => "Χιόνι",
        Condition::Storm => "Καταιγίδα",
        Condition::Unknown => "Δεν δόθηκε",
    }
}

pub fn page_circuit_outline(name: Option<&str>) -> String {
    match name {
        Some(n) if !n.is_empty() => format!("Χάραξη της πίστας {n}"),
        _ => "Χάραξη της πίστας".to_string(),
    }
}

pub fn page_seo_title(race: &str, season: i32) -> String {
    format!("TYRES — {race} {season}: γόμες και απαιτήσεις πίστας | F1 Stories")
}

pub const PAGE_SEO_SITE_NAME: &str = "F1 Stories";
pub const PAGE_SEO_NOT_FOUND_TITLE: &str = "Η σελίδα δεν βρέθηκε | TYRES | F1 Stories";
pub const PAGE_SEO_OG_ALT_GENERIC: &str =
    "TYRES από το F1 Stories: γόμες και απαιτήσεις πίστας για κάθε Grand Prix";

pub fn page_seo_description(
    compounds: &[String],
    race: &str,
    season: i32,
    circuit: Option<&str>,
) -> String {
    let lead = if compounds.is_empty() {
        "Οι γόμες".to_string()
    } else {
        format!("Γόμες {}", compounds.join(", "))
    };
    let circ = match circuit {
        Some(c) if !c.is_empty() => format!(" στην πίστα {c}"),
        _ => String::new(),
    };
    format!(
        "{lead} για το {race} {season}{circ}: απαιτήσεις πίστας, πιέσεις εκκίνησης, όρια camber και στοιχεία πίστας από την προεπισκόπηση της Pirelli. Ανεπίσημη απεικόνιση."
    )
}

pub fn page_seo_og_alt(race: &str, season: i32) -> String {
    format!(
        "Σύνοψη ελαστικών για το {race} {season}: γόμες, χάραξη πίστας και βαθμολογίες απαιτήσεων της Pirelli"
    )
}

pub fn page_notice_showing(name: &str, season: i32) -> String {
    format!("Εμφανίζεται: {name} {season}")
}

pub fn page_notice_load_failed(name: &str, reason: &str, current: &str, season: i32) -> String {
    format!("Δεν φορτώθηκε το {name} ({reason}). Παραμένει το {current} {season}.")
}

pub const PAGE_NOTICE_BOOT_DAMAGED: &str =
    "Τα ενσωματωμένα δεδομένα της σελίδας είναι κατεστραμμένα. Φορτώνεται η λίστα αγώνων.";
pub const PAGE_NOTICE_MANIFEST_FAILED: &str = "Η λίστα αγώνων δεν φόρτωσε, οπότε οι άλλες προεπισκοπήσεις δεν επιλέγονται τώρα. Τα δεδομένα αυτής της σελίδας είναι πλήρη.";
pub const PAGE_NOTICE_NOT_FOUND: &str =
    "Αυτή η σελίδα δεν υπάρχει. Εμφανίζεται η πιο πρόσφατη προεπισκόπηση.";

pub fn page_notice_resolve(n: &ResolveNotice) -> String {
    match n {
        ResolveNotice::NoRace { race, year } => {
            format!("Δεν υπάρχει προεπισκόπηση «{race}» για το {year}. Εμφανίζεται η πιο πρόσφατη.")
        }
        ResolveNotice::NoYear { year } => {
            format!("Δεν υπάρχουν ακόμη προεπισκοπήσεις για το {year}. Εμφανίζεται η πιο πρόσφατη.")
        }
        ResolveNotice::NoSeason => {
            "Από τον σύνδεσμο λείπει η σεζόν. Εμφανίζεται η πιο πρόσφατη προεπισκόπηση.".to_string()
        }
    }
}

pub const PAGE_VIEWER_FLAT: &str = "Εμφανίζεται το σχέδιο.";
pub const PAGE_VIEWER_LOAD: &str = "Προβολή σε 3D";
pub const PAGE_VIEWER_GRAPHICS_ERROR: &str = "Η τρισδιάστατη προβολή αντιμετώπισε σφάλμα γραφικών.";
pub const PAGE_VIEWER_CONTEXT_LOST: &str =
    "Η τρισδιάστατη προβολή έχασε το γραφικό της περιβάλλον.";
pub const PAGE_VIEWER_BUILD_FAILED: &str = "Η τρισδιάστατη προβολή δεν μπόρεσε να δημιουργηθεί.";

pub fn page_viewer_aria_car(view: &str) -> String {
    format!(
        "Τρισδιάστατο μοντέλο ενός γενικού μονοθεσίου Formula 1. Τα ελαστικά χρωματίζονται κατά «{view}». Παράγωγη απεικόνιση με βάση τα χαρακτηριστικά πίστας της Pirelli. Χρησιμοποίησε τα βελάκια για περιστροφή και τα + και − για ζουμ."
    )
}

pub fn page_viewer_aria_circuit(name: Option<&str>) -> String {
    match name {
        Some(n) if !n.is_empty() => {
            format!("Τρισδιάστατη χάραξη της πίστας {n}. Χρησιμοποίησε τα βελάκια για περιστροφή.")
        }
        _ => "Τρισδιάστατη χάραξη της πίστας. Χρησιμοποίησε τα βελάκια για περιστροφή.".to_string(),
    }
}

pub fn page_viewer_aria_tyres(list: &str) -> String {
    format!("Τρισδιάστατη προβολή των γομών του Σαββατοκύριακου: {list}.")
}

pub const PAGE_EMBED_COPIED: &str = "Αντιγράφηκε. Επικόλλησέ το στο άρθρο.";
pub const PAGE_EMBED_COPY_BLOCKED: &str =
    "Ο browser μπλόκαρε την αντιγραφή. Ο κώδικας είναι επιλεγμένος: πάτα Ctrl/⌘ + C.";
pub const PAGE_EMBED_PREVIEW_FAILED: &str = "Η προεπισκόπηση δεν φόρτωσε.";
pub fn page_embed_iframe_title(title: &str) -> String {
    format!("{title} (F1 Stories TYRES)")
}
