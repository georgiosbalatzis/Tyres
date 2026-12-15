use tyres_core::domain::derived_metrics::{CarView, Corner, derive_view, heat_colour};
use tyres_core::domain::schema::{
    Characteristics, CircuitInfo, Compound, DataStatus, Manifest, ManifestRace, ManifestYear,
    RaceInfo, RaceRecord, SCHEMA_VERSION, SetupInfo, SourceInfo, ValidationInfo, cross_check,
    validate_race_record,
};
use tyres_core::domain::selection::{neighbours, pick_latest, race_for_year_change};
use tyres_core::domain::url_state::{
    EmbedLang, EmbedPanel, ResolveNotice, parse_location, race_path, resolve_request,
};
use tyres_core::domain::weekend::{
    SessionId, WeatherDay, WeatherKind, Weekend, WeekendSession, WeekendWeather, local_date,
    weather_condition, weekend_problems,
};
use tyres_core::ui::countdown::{CALENDAR, format_countdown, next_race};
use tyres_core::ui::embed::{EmbedContext, render_embed};
use tyres_core::ui::html::{escape_html, inline_json, safe_url};
use tyres_core::ui::strings::{fmt_distance_km, fmt_num, fmt_published_time};
use tyres_core::ui::templates::{ViewState, data_table, readout, specs};
use tyres_core::ui::weather::weather_preview;

fn sample_race() -> RaceRecord {
    RaceRecord {
        schema_version: SCHEMA_VERSION,
        id: "2026-bh".into(),
        season: 2026,
        round: Some(16),
        slug: "sepang".into(),
        event_code: Some("bh".into()),
        race: RaceInfo {
            name: "Bahrain Grand Prix".into(),
            official_name: None,
            location: Some("Sepang, Malaysia".into()),
            country_code: Some("MY".into()),
            start_date: Some("2026-10-02".into()),
            end_date: Some("2026-10-04".into()),
        },
        circuit: CircuitInfo {
            track_id: Some("sepang".into()),
            name: Some("Sepang International Circuit".into()),
            length_km: Some(5.543),
            laps: Some(56),
            race_distance_km: Some(310.398),
            lap_record: None,
            pit_stop_loss: None,
        },
        compounds: Some(vec![
            Compound {
                race_label: "soft".into(),
                compound: "C5".into(),
            },
            Compound {
                race_label: "hard".into(),
                compound: "C3".into(),
            },
            Compound {
                race_label: "medium".into(),
                compound: "C4".into(),
            },
        ]),
        characteristics: Characteristics {
            traction: Some(4),
            braking: Some(3),
            tyre_stress: Some(5),
            asphalt_abrasion: Some(4),
            asphalt_grip: Some(3),
            lateral: Some(4),
            track_evolution: Some(3),
            downforce: None,
        },
        setup: SetupInfo {
            minimum_starting_pressure_psi: None,
            expected_running_pressure_psi: None,
            camber_limit_deg: None,
        },
        source: SourceInfo {
            publisher: "Pirelli".into(),
            article_title: "Bahrain preview".into(),
            article_url: "https://press.pirelli.com/bahrain/".into(),
            published_at: Some("2026-09-29T10:00:00+02:00".into()),
            preview_asset_url: None,
            retrieved_at: "2026-09-29T12:00:00Z".into(),
        },
        provenance: Default::default(),
        validation: ValidationInfo {
            status: DataStatus::Verified,
            notes: vec![],
        },
    }
}

#[test]
fn validates_race_and_cross_check() {
    let mut r = sample_race();
    assert!(validate_race_record(&r).is_ok());
    assert!(cross_check(&r).is_empty());

    r.circuit.race_distance_km = Some(400.0);
    assert!(!cross_check(&r).is_empty());
}

#[test]
fn parses_and_resolves_url_state() {
    let req = parse_location("/Tyres/2026/sepang/", "", "/Tyres/");
    assert_eq!(req.year, Some(2026));
    assert_eq!(req.race.as_deref(), Some("sepang"));

    let q = parse_location("/Tyres/", "?year=2025&race=marina-bay", "/Tyres/");
    assert_eq!(q.year, Some(2025));
    assert_eq!(q.race.as_deref(), Some("marina-bay"));

    let xss = parse_location("/Tyres/", "?year=2026&race=%3Cscript%3E", "/Tyres/");
    assert_eq!(xss.year, Some(2026));
    assert_eq!(xss.race, None);

    let m = Manifest {
        schema_version: 1,
        generated_at: "2026-10-01T00:00:00Z".into(),
        latest: Some("2026-bh".into()),
        years: vec![ManifestYear {
            year: 2026,
            races: vec![ManifestRace {
                id: "2026-bh".into(),
                slug: "sepang".into(),
                season: 2026,
                round: Some(16),
                name: "Bahrain Grand Prix".into(),
                circuit_name: Some("Sepang".into()),
                location: None,
                start_date: Some("2026-10-02".into()),
                published_at: Some("2026-09-29T10:00:00Z".into()),
                status: DataStatus::Verified,
                compounds: None,
            }],
        }],
    };
    let latest = pick_latest(&m.years[0].races);
    let res = resolve_request(
        &m,
        &parse_location("/Tyres/", "?year=1999&race=atlantis", "/Tyres/"),
        latest.as_ref(),
    );
    assert_eq!(res.race.unwrap().id, "2026-bh");
    assert_eq!(res.notice, Some(ResolveNotice::NoYear { year: 1999 }));
    assert_eq!(race_path("/Tyres/", 2026, "sepang"), "/Tyres/2026/sepang/");
    let (p, n) = neighbours(&m, &m.years[0].races[0]);
    assert!(p.is_none() && n.is_none());
    assert_eq!(race_for_year_change(&m, 2026, None).unwrap().id, "2026-bh");
}

#[test]
fn derives_metrics_and_heat_colours() {
    let r = sample_race();
    let v = derive_view(&r, CarView::Longitudinal);
    assert!(
        v.corners.get(Corner::FL).intensity.unwrap() < v.corners.get(Corner::RL).intensity.unwrap()
    );
    assert_eq!(heat_colour(None), "#4a5058");
    assert_eq!(heat_colour(Some(0.0)), "#2f8f9d");
    assert_eq!(heat_colour(Some(1.0)), "#d9412b");
}

#[test]
fn html_safety_and_formatting() {
    assert_eq!(
        escape_html("<script>&\"'"),
        "&lt;script&gt;&amp;&quot;&#39;"
    );
    assert_eq!(
        safe_url(Some("https://f1-stories.gr/")),
        "https://f1-stories.gr/"
    );
    assert_eq!(safe_url(Some("javascript:alert(1)")), "#");
    assert_eq!(safe_url(Some("//evil.com/x")), "#");
    assert_eq!(safe_url(Some("/tyres/")), "/tyres/");
    assert!(!inline_json(&serde_json::json!({"x": "</script>"})).contains("</script>"));
    assert_eq!(
        fmt_num(EmbedLang::El, Some(-3.5), 2, "°").as_deref(),
        Some("−3,50°")
    );
    assert_eq!(fmt_distance_km(EmbedLang::El, Some(310.398)), "310,398");
    assert_eq!(fmt_distance_km(EmbedLang::En, Some(310.398)), "310.398");
    assert_eq!(
        fmt_published_time(EmbedLang::El, Some("2026-09-29T10:00:00+02:00")).as_deref(),
        Some("29 Σεπ 2026, 10:00 UTC+02")
    );
}

#[test]
fn weekend_and_timezone_rendering() {
    let w = Weekend {
        race_id: "2026-bh".into(),
        time_zone: "Asia/Kuala_Lumpur".into(),
        dates: vec![
            "2026-10-02".into(),
            "2026-10-03".into(),
            "2026-10-04".into(),
        ],
        sessions: vec![
            WeekendSession {
                id: SessionId::Fp1,
                start: "2026-10-02T04:30:00Z".into(),
            },
            WeekendSession {
                id: SessionId::Fp2,
                start: "2026-10-02T08:00:00Z".into(),
            },
            WeekendSession {
                id: SessionId::Fp3,
                start: "2026-10-03T04:30:00Z".into(),
            },
            WeekendSession {
                id: SessionId::Qualifying,
                start: "2026-10-03T08:00:00Z".into(),
            },
            WeekendSession {
                id: SessionId::Race,
                start: "2026-10-04T07:00:00Z".into(),
            },
        ],
        schedule_url: "https://www.formula1.com/en/racing/2026/bahrain".into(),
        schedule_retrieved_at: Some("2026-10-01T00:00:00Z".into()),
        weather: Some(WeekendWeather {
            kind: WeatherKind::ArchivedForecast,
            retrieved_at: "2026-10-01T00:00:00Z".into(),
            latitude: 2.76,
            longitude: 101.73,
            source_url: "https://open-meteo.com/".into(),
            days: vec![
                WeatherDay {
                    date: "2026-10-02".into(),
                    code: Some(0),
                    high_c: Some(33.0),
                    low_c: Some(25.0),
                    humidity_pct: Some(70.0),
                    rain_chance_pct: Some(20.0),
                },
                WeatherDay {
                    date: "2026-10-03".into(),
                    code: Some(2),
                    high_c: Some(32.0),
                    low_c: Some(24.0),
                    humidity_pct: Some(75.0),
                    rain_chance_pct: Some(40.0),
                },
                WeatherDay {
                    date: "2026-10-04".into(),
                    code: Some(61),
                    high_c: Some(31.0),
                    low_c: Some(24.0),
                    humidity_pct: Some(80.0),
                    rain_chance_pct: Some(65.0),
                },
            ],
        }),
    };
    assert!(weekend_problems(&w).is_empty());
    assert_eq!(
        local_date("2026-10-02T04:30:00Z", "Asia/Kuala_Lumpur").unwrap(),
        "2026-10-02"
    );
    assert_eq!(weather_condition(Some(61)).as_str(), "rain");
    let athens_html = weather_preview(Some(&w), "Europe/Athens", 0);
    assert!(athens_html.contains("07:30"));
    let kl_html = weather_preview(Some(&w), "Asia/Kuala_Lumpur", 0);
    assert!(kl_html.contains("12:30"));
}

#[test]
fn templates_embeds_and_countdown() {
    let r = sample_race();
    assert!(specs(&r).contains("5,543"));
    assert!(data_table(&r).contains("Όριο camber στο τέλος της ευθείας, πίσω"));
    assert!(readout(&r, None, &ViewState::default()).contains("Παράγωγη απεικόνιση"));
    let tpl = r#"<!doctype html><html lang="en-GB"><head><title>t</title><!--embed:head--></head><body><!--embed:body--></body></html>"#;
    let html = render_embed(
        tpl,
        &EmbedContext {
            record: &r,
            track: None,
            weekend: None,
            panel: EmbedPanel::Summary,
            lang: EmbedLang::En,
            base: "/Tyres/",
            site_url: "https://example.com/Tyres/",
            now_ms: 0,
        },
    );
    assert!(html.contains(r#"<html lang="en">"#));
    assert!(html.contains("Bahrain Grand Prix"));
    assert_eq!(format_countdown((6 * 1440 + 36) * 60_000), "6d 0h 36m");
    assert!(next_race(0, CALENDAR).is_some());
}
