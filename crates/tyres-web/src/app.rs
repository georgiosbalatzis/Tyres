use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use js_sys::{Array, Function, Object, Reflect};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tyres_core::domain::derived_metrics::{CarView, Corner};
use tyres_core::domain::schema::{
    Manifest, ManifestRace, RaceRecord, TrackShape, parse_manifest, parse_race_record,
    parse_track_shape,
};
use tyres_core::domain::selection::{
    all_races, neighbours, pick_latest, race_for_year_change, races_in_year,
};
use tyres_core::domain::url_state::{
    EmbedLang, EmbedPanel, PANEL_IMAGE_MARGIN, PANEL_IMAGE_WIDTH, embed_image_path, embed_path,
    parse_location, race_path, resolve_request, season_embed_path, season_image_path,
};
use tyres_core::domain::weekend::{Weekend, parse_weekend, weekend_problems};
use tyres_core::ui::circuit_info::circuit_info;
use tyres_core::ui::countdown::{CALENDAR, format_countdown, next_race};
use tyres_core::ui::html::escape_html;
use tyres_core::ui::page::{describe, season_section};
use tyres_core::ui::strings::{
    PAGE_EMBED_COPIED, PAGE_EMBED_COPY_BLOCKED, PAGE_EMBED_PREVIEW_FAILED,
    PAGE_NOTICE_BOOT_DAMAGED, PAGE_NOTICE_MANIFEST_FAILED, PAGE_SCOPE_NEXT, PAGE_SCOPE_PREV,
    PAGE_VIEWER_FLAT, PAGE_VIEWER_LOAD, STRINGS_EL, page_embed_iframe_title, page_mode_label,
    page_notice_load_failed, page_notice_resolve, page_notice_showing, page_seo_title,
};
use tyres_core::ui::templates::{
    Mode, ViewState, band, compounds, data_table, fallback_visual, identity, ratings, readout,
    setup, sorted_compounds, specs, title_block,
};
use tyres_core::ui::weather::weather_preview;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, HtmlAnchorElement, HtmlButtonElement, HtmlDialogElement, HtmlElement,
    HtmlIFrameElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement,
    IntersectionObserver, IntersectionObserverEntry, MouseEvent, Request, RequestInit, Response,
    ScrollBehavior, ScrollToOptions, Url, Window,
};

use crate::{connection_save_data, dynamic_import, has_webgl2, schedule_idle};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BootData {
    record: Option<Value>,
    track: Option<Value>,
    weekend: Option<Value>,
    #[serde(default)]
    not_found: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ViewerConfig<'a> {
    base: &'a str,
    record: &'a RaceRecord,
    track: Option<&'a TrackShape>,
    view: &'a ViewState,
    reduced_motion: bool,
}

#[derive(Deserialize)]
struct PickPayload {
    corner: Option<String>,
    compound: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HistoryMode {
    Push,
    Replace,
    None,
}

struct AppState {
    base: String,
    viewer_url: String,
    manifest: Option<Manifest>,
    record: Option<RaceRecord>,
    track: Option<TrackShape>,
    weekend: Option<Weekend>,
    weather_zone: String,
    view: ViewState,
    viewer: Option<JsValue>,
    nav_token: u64,
    race_cache: HashMap<String, RaceRecord>,
    track_cache: HashMap<String, Option<TrackShape>>,
}

fn win() -> Window {
    web_sys::window().expect("window")
}

fn doc() -> Document {
    win().document().expect("document")
}

fn qs(sel: &str) -> Option<Element> {
    doc().query_selector(sel).ok().flatten()
}

fn by_id(id: &str) -> Option<Element> {
    doc().get_element_by_id(id)
}

fn set_html(el: &Element, html: &str) {
    el.set_inner_html(html);
}

fn set_hidden(id: &str, hidden: bool) {
    if let Some(el) = by_id(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        el.set_hidden(hidden);
    }
}

fn reduced_motion() -> bool {
    win()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .map(|m| m.matches())
        .unwrap_or(false)
}

fn notice(msg: Option<&str>) {
    if let Some(el) = by_id("notice") {
        match msg {
            Some(m) => set_html(&el, &format!("<p>{}</p>", escape_html(m))),
            None => el.set_inner_html(""),
        }
    }
}

fn announce(msg: &str) {
    if let Some(el) = by_id("announcer") {
        el.set_text_content(Some(msg));
    }
}

fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

async fn fetch_json(url: &str) -> Result<Value, String> {
    let opts = RequestInit::new();
    let req = Request::new_with_str_and_init(url, &opts).map_err(|e| format!("{e:?}"))?;
    req.headers()
        .set("Accept", "application/json")
        .map_err(|e| format!("{e:?}"))?;
    let resp_val = JsFuture::from(win().fetch_with_request(&req))
        .await
        .map_err(|e| format!("{e:?}"))?;
    let resp: Response = resp_val.dyn_into().map_err(|e| format!("{e:?}"))?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let text = JsFuture::from(resp.text().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?
        .as_string()
        .ok_or_else(|| "non-text response".to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn encode_uri_component(s: &str) -> String {
    js_sys::encode_uri_component(s)
        .as_string()
        .unwrap_or_else(|| s.to_string())
}

async fn load_race(st: &Rc<RefCell<AppState>>, id: &str) -> Result<RaceRecord, String> {
    if let Some(cached) = st.borrow().race_cache.get(id).cloned() {
        return Ok(cached);
    }
    let url = format!(
        "{}data/races/{}.json",
        st.borrow().base,
        encode_uri_component(id)
    );
    let val = fetch_json(&url).await?;
    let rec = parse_race_record(val).map_err(|_| "the race file failed validation".to_string())?;
    st.borrow_mut()
        .race_cache
        .insert(id.to_string(), rec.clone());
    Ok(rec)
}

async fn load_track(st: &Rc<RefCell<AppState>>, id: Option<&str>) -> Option<TrackShape> {
    let id = id?;
    if let Some(cached) = st.borrow().track_cache.get(id).cloned() {
        return cached;
    }
    let url = format!(
        "{}data/tracks/{}.json",
        st.borrow().base,
        encode_uri_component(id)
    );
    match fetch_json(&url).await {
        Ok(val) => {
            let parsed = parse_track_shape(val).ok();
            st.borrow_mut()
                .track_cache
                .insert(id.to_string(), parsed.clone());
            parsed
        }
        Err(_) => None,
    }
}

async fn load_weekend(st: &Rc<RefCell<AppState>>, id: &str) -> Option<Weekend> {
    let url = format!(
        "{}data/weekends/{}.json",
        st.borrow().base,
        encode_uri_component(id)
    );
    let val = fetch_json(&url).await.ok()?;
    if val.is_null() {
        return None;
    }
    let w = parse_weekend(val).ok()?;
    if w.race_id == id && weekend_problems(&w).is_empty() {
        Some(w)
    } else {
        None
    }
}

fn call_viewer_method(viewer: &Option<JsValue>, method: &str, args: &[JsValue]) {
    let Some(v) = viewer else {
        return;
    };
    if let Ok(func) = Reflect::get(v, &JsValue::from_str(method))
        && let Ok(f) = func.dyn_into::<Function>()
    {
        let arr = Array::new();
        for a in args {
            arr.push(a);
        }
        let _ = f.apply(v, &arr);
    }
}

fn read_figures() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(nodes) = doc().query_selector_all("[data-figure]") {
        for i in 0..nodes.length() {
            if let Some(el) = nodes.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok())
                && let Some(key) = el.get_attribute("data-figure")
            {
                map.insert(key, el.text_content().unwrap_or_default());
            }
        }
    }
    map
}

fn tween_figures(before: HashMap<String, String>) {
    let Ok(nodes) = doc().query_selector_all("[data-figure]") else {
        return;
    };
    let Some(perf) = win().performance() else {
        return;
    };
    for i in 0..nodes.length() {
        let Some(el) = nodes.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
            continue;
        };
        let Some(key) = el.get_attribute("data-figure") else {
            continue;
        };
        let to = el.text_content().unwrap_or_default();
        let Some(from) = before.get(&key) else {
            continue;
        };
        let valid_to = !to.is_empty()
            && to.split(',').count() <= 2
            && to
                .split(',')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        if !valid_to {
            continue;
        }
        let Ok(a) = from.replace(',', ".").parse::<f64>() else {
            continue;
        };
        let Ok(b) = to.replace(',', ".").parse::<f64>() else {
            continue;
        };
        if (a - b).abs() < f64::EPSILON {
            continue;
        }
        let digits = to.split(',').nth(1).map(|s| s.len()).unwrap_or(0);
        let t0 = perf.now();
        type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
        let cb_slot: RafSlot = Rc::new(RefCell::new(None));
        let cb_slot_clone = cb_slot.clone();
        let el_clone = el.clone();
        let to_clone = to.clone();
        *cb_slot.borrow_mut() = Some(Closure::new(move |now: f64| {
            let t = ((now - t0) / 550.0).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t).powi(3);
            if t < 1.0 {
                let txt = format!("{:.digits$}", a + (b - a) * e).replace('.', ",");
                el_clone.set_text_content(Some(&txt));
                if let Some(cb) = cb_slot_clone.borrow().as_ref() {
                    let _ = win().request_animation_frame(cb.as_ref().unchecked_ref());
                }
            } else {
                el_clone.set_text_content(Some(&to_clone));
                *cb_slot_clone.borrow_mut() = None;
            }
        }));
        if let Some(cb) = cb_slot.borrow().as_ref() {
            let _ = win().request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }
}

fn render_view(st: &Rc<RefCell<AppState>>) {
    let s = st.borrow();
    let Some(r) = s.record.as_ref() else {
        return;
    };
    if let Some(stage) = by_id("main") {
        let _ = stage.set_attribute("data-mode", s.view.mode.as_str());
    }
    if let Ok(btns) = doc().query_selector_all(".mode") {
        for i in 0..btns.length() {
            if let Some(el) = btns.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let m = el.get_attribute("data-mode").unwrap_or_default();
                let _ = el.set_attribute("aria-pressed", &(m == s.view.mode.as_str()).to_string());
            }
        }
    }
    set_hidden("r-data", s.view.mode != Mode::Data);
    set_hidden("r-circuit-info", s.view.mode != Mode::CircuitInfo);
    set_hidden("r-weather", s.view.mode != Mode::Weather);
    if let Some(el) = by_id("r-readout") {
        set_html(&el, &readout(r, s.track.as_ref(), &s.view));
    }
    if let Some(el) = by_id("r-fallback") {
        set_html(&el, &fallback_visual(r, s.track.as_ref(), &s.view));
    }
    if let Ok(btns) = doc().query_selector_all(".compound") {
        for i in 0..btns.length() {
            if let Some(el) = btns.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let cid = el.get_attribute("data-compound");
                let pressed =
                    s.view.mode == Mode::Tyres && cid.as_deref() == s.view.compound.as_deref();
                let _ = el.set_attribute("aria-pressed", &pressed.to_string());
            }
        }
    }
    if let Ok(view_json) = serde_json::to_string(&s.view) {
        call_viewer_method(&s.viewer, "set_state", &[JsValue::from_str(&view_json)]);
    }
}

fn render_race(st: &Rc<RefCell<AppState>>, animate: bool) {
    let figures_before = read_figures();
    {
        let s = st.borrow();
        let Some(r) = s.record.as_ref() else {
            return;
        };
        if let Some(el) = by_id("r-identity") {
            set_html(&el, &identity(r));
        }
        if let Some(el) = by_id("r-band") {
            set_html(&el, &band(r));
        }
        if let Some(el) = by_id("r-specs") {
            set_html(&el, &specs(r));
        }
        if let Some(el) = by_id("r-ratings") {
            set_html(&el, &ratings(r));
        }
        if let Some(el) = by_id("r-setup") {
            set_html(&el, &setup(r));
        }
        if let Some(el) = by_id("r-compounds") {
            let sel = if s.view.mode == Mode::Tyres {
                s.view.compound.as_deref()
            } else {
                None
            };
            set_html(&el, &compounds(r, sel));
        }
        if let Some(el) = by_id("r-source") {
            set_html(&el, &title_block(r));
        }
        if let (Some(m), Some(el)) = (s.manifest.as_ref(), by_id("r-season")) {
            set_html(&el, &season_section(m, r));
        }
        if let Some(el) = by_id("r-data") {
            set_html(&el, &data_table(r));
        }
        if let Some(el) = by_id("r-circuit-info") {
            set_html(
                &el,
                &circuit_info(r, s.track.as_ref(), &s.base, EmbedLang::El),
            );
        }
        if let Some(el) = by_id("r-weather") {
            set_html(
                &el,
                &weather_preview(s.weekend.as_ref(), &s.weather_zone, now_ms()),
            );
        }
    }
    render_view(st);
    if animate && !reduced_motion() {
        tween_figures(figures_before);
        if let Some(list) = qs("#r-ratings .rating-list") {
            let _ = list.class_list().add_1("is-entering");
            let list_c = list.clone();
            let cb1 = Closure::once(move || {
                let list_c2 = list_c.clone();
                let cb2 = Closure::once(move || {
                    let _ = list_c2.class_list().remove_1("is-entering");
                });
                let _ = win().request_animation_frame(cb2.as_ref().unchecked_ref());
                cb2.forget();
            });
            let _ = win().request_animation_frame(cb1.as_ref().unchecked_ref());
            cb1.forget();
        }
    }
}

fn update_head(st: &Rc<RefCell<AppState>>) {
    let s = st.borrow();
    let Some(r) = s.record.as_ref() else {
        return;
    };
    doc().set_title(&page_seo_title(&r.race.name, r.season));
    if let Some(meta) = qs(r#"meta[name="description"]"#) {
        let _ = meta.set_attribute("content", &describe(r));
    }
    if let (Some(link), Ok(origin)) = (qs(r#"link[rel="canonical"]"#), win().location().origin()) {
        let path = race_path(&s.base, r.season, &r.slug);
        if let Ok(u) = Url::new_with_base(&path, &origin) {
            let _ = link.set_attribute("href", &u.href());
        }
    }
}

fn option_label(r: &ManifestRace) -> String {
    let venue: String = r
        .slug
        .split('-')
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let prefix = r.round.map(|n| format!("R{n} ")).unwrap_or_default();
    let short_name = if let Some(stripped) = r.name.strip_suffix(" Grand Prix") {
        format!("{stripped} GP")
    } else {
        r.name.clone()
    };
    format!("{prefix}{short_name}, {venue}")
}

fn summary_of(manifest: &Option<Manifest>, id: &str) -> Option<ManifestRace> {
    manifest
        .as_ref()
        .and_then(|m| all_races(m).into_iter().find(|r| r.id == id).cloned())
}

fn latest_of(m: &Manifest) -> Option<ManifestRace> {
    let all: Vec<ManifestRace> = all_races(m).into_iter().cloned().collect();
    if let Some(ref lid) = m.latest
        && let Some(hit) = all.iter().find(|r| &r.id == lid)
    {
        return Some(hit.clone());
    }
    pick_latest(&all)
}

fn sync_controls(st: &Rc<RefCell<AppState>>) {
    let s = st.borrow();
    let Some(year_sel) = by_id("year").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()) else {
        return;
    };
    let Some(race_sel) = by_id("race").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()) else {
        return;
    };
    let Some(prev_el) = by_id("prev").and_then(|e| e.dyn_into::<HtmlAnchorElement>().ok()) else {
        return;
    };
    let Some(next_el) = by_id("next").and_then(|e| e.dyn_into::<HtmlAnchorElement>().ok()) else {
        return;
    };

    let (Some(m), Some(r)) = (s.manifest.as_ref(), s.record.as_ref()) else {
        year_sel.set_disabled(true);
        race_sel.set_disabled(true);
        return;
    };

    let years_html: String = m
        .years
        .iter()
        .map(|y| format!(r#"<option value="{}">{}</option>"#, y.year, y.year))
        .collect();
    year_sel.set_inner_html(&years_html);
    year_sel.set_value(&r.season.to_string());

    let races_html: String = races_in_year(m, r.season)
        .iter()
        .map(|mr| {
            format!(
                r#"<option value="{}">{}</option>"#,
                escape_html(&mr.id),
                escape_html(&option_label(mr))
            )
        })
        .collect();
    race_sel.set_inner_html(&races_html);
    race_sel.set_value(&r.id);
    year_sel.set_disabled(false);
    race_sel.set_disabled(false);

    let cur = summary_of(&s.manifest, &r.id);
    let (p, n) = cur
        .as_ref()
        .map(|c| neighbours(m, c))
        .unwrap_or((None, None));
    let had_focus = doc().active_element();

    for (el, target_race, word) in [
        (&prev_el, p.as_ref(), PAGE_SCOPE_PREV),
        (&next_el, n.as_ref(), PAGE_SCOPE_NEXT),
    ] {
        if let Some(tr) = target_race {
            el.set_href(&race_path(&s.base, tr.season, &tr.slug));
            let _ = el.remove_attribute("aria-disabled");
            let _ = el.set_attribute("aria-label", &format!("{word}: {} {}", tr.name, tr.season));
            let _ = el.set_attribute("data-race", &tr.id);
        } else {
            let _ = el.remove_attribute("href");
            let _ = el.set_attribute("aria-disabled", "true");
            let _ = el.set_attribute("role", "link");
            let _ = el.remove_attribute("aria-label");
            let _ = el.remove_attribute("data-race");
        }
    }

    if let Some(active) = had_focus {
        let is_prev = active == *prev_el.as_ref();
        let is_next = active == *next_el.as_ref();
        if (is_prev || is_next) && !active.has_attribute("href") {
            let fallback = if is_next { &prev_el } else { &next_el };
            if fallback.has_attribute("href") {
                let _ = fallback.focus();
            } else {
                let _ = race_sel.focus();
            }
        }
    }

    let cur_path = race_path(&s.base, r.season, &r.slug);
    if let Ok(links) = doc().query_selector_all(".archive a") {
        for i in 0..links.length() {
            if let Some(a) = links.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                if a.get_attribute("href").as_deref() == Some(cur_path.as_str()) {
                    let _ = a.set_attribute("aria-current", "page");
                } else {
                    let _ = a.remove_attribute("aria-current");
                }
            }
        }
    }
}

fn write_history(st: &Rc<RefCell<AppState>>, mode: HistoryMode) {
    if mode == HistoryMode::None {
        return;
    }
    let s = st.borrow();
    let Some(r) = s.record.as_ref() else {
        return;
    };
    let url = race_path(&s.base, r.season, &r.slug);
    let loc = win().location();
    let cur_path = loc.pathname().unwrap_or_default();
    let cur_search = loc.search().unwrap_or_default();
    if mode == HistoryMode::Push && cur_path == url && cur_search.is_empty() {
        return;
    }
    let data = Object::new();
    let _ = Reflect::set(&data, &"raceId".into(), &JsValue::from_str(&r.id));
    if let Ok(hist) = win().history() {
        if mode == HistoryMode::Push {
            let _ = hist.push_state_with_url(&data, "", Some(&url));
        } else {
            let _ = hist.replace_state_with_url(&data, "", Some(&url));
        }
    }
}

fn go_to(st: Rc<RefCell<AppState>>, id: String, history: HistoryMode) {
    {
        let mut s = st.borrow_mut();
        if s.record.as_ref().map(|r| r.id.as_str()) == Some(id.as_str()) {
            s.nav_token += 1;
            drop(s);
            if let Some(stage) = by_id("main") {
                let _ = stage.class_list().remove_1("is-switching");
            }
            sync_controls(&st);
            write_history(&st, history);
            return;
        }
        s.nav_token += 1;
    }
    let token = st.borrow().nav_token;
    if let Some(stage) = by_id("main") {
        let _ = stage.class_list().add_1("is-switching");
    }
    if !reduced_motion()
        && let Some(host) = by_id("canvas-host").and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        let _ = host
            .style()
            .set_property("--sweep-to", &format!("{}px", host.client_width()));
        let _ = host.class_list().remove_1("is-sweeping");
        let _ = host.offset_width();
        let _ = host.class_list().add_1("is-sweeping");
    }

    spawn_local(async move {
        let res = load_race(&st, &id).await;
        match res {
            Ok(record) => {
                let tid = record.circuit.track_id.clone();
                let track = load_track(&st, tid.as_deref()).await;
                let weekend = load_weekend(&st, &id).await;
                if st.borrow().nav_token != token {
                    return;
                }
                let (record_name, record_season, view_json, rec_json, trk_json, viewer_opt) = {
                    let mut s = st.borrow_mut();
                    let prev_role = s.record.as_ref().and_then(|r| {
                        r.compounds
                            .as_ref()?
                            .iter()
                            .find(|c| Some(c.compound.as_str()) == s.view.compound.as_deref())
                            .map(|c| c.race_label.clone())
                    });
                    let list = sorted_compounds(&record);
                    let next_compound = prev_role
                        .as_deref()
                        .and_then(|role| list.iter().find(|c| c.race_label == role))
                        .or_else(|| list.get(1))
                        .or_else(|| list.first())
                        .map(|c| c.compound.clone());
                    s.view.compound = next_compound;
                    let rname = record.race.name.clone();
                    let rseason = record.season;
                    let vj = serde_json::to_string(&s.view).unwrap_or_default();
                    let rj = serde_json::to_string(&record).unwrap_or_default();
                    let tj = serde_json::to_string(&track).unwrap_or_else(|_| "null".into());
                    let v = s.viewer.clone();
                    s.record = Some(record);
                    s.track = track;
                    s.weekend = weekend;
                    s.weather_zone = "Europe/Athens".to_string();
                    (rname, rseason, vj, rj, tj, v)
                };
                render_race(&st, true);
                sync_controls(&st);
                update_head(&st);
                write_history(&st, history);
                call_viewer_method(
                    &viewer_opt,
                    "set_race",
                    &[
                        JsValue::from_str(&rec_json),
                        JsValue::from_str(&trk_json),
                        JsValue::from_str(&view_json),
                    ],
                );
                announce(&page_notice_showing(&record_name, record_season));
                notice(None);
            }
            Err(reason) => {
                if st.borrow().nav_token != token {
                    return;
                }
                let (name, cur_name, cur_season) = {
                    let s = st.borrow();
                    let n = summary_of(&s.manifest, &id)
                        .map(|r| r.name)
                        .unwrap_or_else(|| id.clone());
                    let cn = s
                        .record
                        .as_ref()
                        .map(|r| r.race.name.clone())
                        .unwrap_or_default();
                    let cs = s.record.as_ref().map(|r| r.season).unwrap_or(2026);
                    (n, cn, cs)
                };
                notice(Some(&page_notice_load_failed(
                    &name, &reason, &cur_name, cur_season,
                )));
                sync_controls(&st);
            }
        }
        if st.borrow().nav_token == token {
            let cb = Closure::once(move || {
                if let Some(stage) = by_id("main") {
                    let _ = stage.class_list().remove_1("is-switching");
                }
            });
            let _ = win().request_animation_frame(cb.as_ref().unchecked_ref());
            cb.forget();
        }
    });
}

fn on_pick(st: &Rc<RefCell<AppState>>, payload: &str) {
    let Ok(p) = serde_json::from_str::<PickPayload>(payload) else {
        return;
    };
    {
        let mut s = st.borrow_mut();
        if let Some(c_str) = p.corner.as_deref()
            && let Some(c) = Corner::from_str(c_str)
        {
            s.view.corner = if s.view.corner == Some(c) {
                None
            } else {
                Some(c)
            };
        }
        if let Some(comp) = p.compound {
            s.view.compound = Some(comp);
        }
    }
    render_view(st);
}

fn bind_events(st: &Rc<RefCell<AppState>>) {
    // #year change
    if let Some(el) = by_id("year") {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Some(sel) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            let Ok(year) = sel.value().parse::<i32>() else {
                return;
            };
            let target_id = {
                let s = st_c.borrow();
                let Some(m) = s.manifest.as_ref() else {
                    return;
                };
                let cur = s
                    .record
                    .as_ref()
                    .and_then(|r| summary_of(&s.manifest, &r.id));
                race_for_year_change(m, year, cur.as_ref()).map(|r| r.id)
            };
            if let Some(id) = target_id {
                go_to(st_c.clone(), id, HistoryMode::Push);
            }
        });
        let _ = el.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // #race change
    if let Some(el) = by_id("race") {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Some(sel) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            go_to(st_c.clone(), sel.value(), HistoryMode::Push);
        });
        let _ = el.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // #prev / #next
    for id in ["prev", "next"] {
        if let Some(el) = by_id(id) {
            let st_c = st.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
                let Some(curr) = e
                    .current_target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                else {
                    return;
                };
                let Some(race_id) = curr.get_attribute("data-race") else {
                    return;
                };
                if st_c.borrow().manifest.is_none() {
                    return;
                }
                e.prevent_default();
                go_to(st_c.clone(), race_id, HistoryMode::Push);
            });
            let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
            cb.forget();
        }
    }

    // .archive links
    if let Some(el) = qs(".archive") {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Ok(me) = e.dyn_into::<MouseEvent>() else {
                return;
            };
            if me.meta_key() || me.ctrl_key() || me.shift_key() {
                return;
            }
            let Some(a) = me
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|el| el.closest("a").ok().flatten())
                .and_then(|el| el.dyn_into::<HtmlAnchorElement>().ok())
            else {
                return;
            };
            let hit_id = {
                let s = st_c.borrow();
                let Some(m) = s.manifest.as_ref() else {
                    return;
                };
                let Ok(u) = Url::new(&a.href()) else {
                    return;
                };
                let req = parse_location(&u.pathname(), "", &s.base);
                match (req.year, req.race.as_deref()) {
                    (Some(yr), Some(slug)) => all_races(m)
                        .into_iter()
                        .find(|r| r.season == yr && r.slug == slug)
                        .map(|r| r.id.clone()),
                    _ => None,
                }
            };
            if let Some(id) = hit_id {
                me.prevent_default();
                go_to(st_c.clone(), id, HistoryMode::Push);
                if let Some(main_el) = by_id("main").and_then(|e| e.dyn_into::<HtmlElement>().ok())
                {
                    let _ = main_el.focus();
                }
                let opts = ScrollToOptions::new();
                opts.set_top(0.0);
                opts.set_behavior(if reduced_motion() {
                    ScrollBehavior::Auto
                } else {
                    ScrollBehavior::Smooth
                });
                win().scroll_to_with_scroll_to_options(&opts);
            }
        });
        let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // popstate
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            let target_id = {
                let s = st_c.borrow();
                let Some(m) = s.manifest.as_ref() else {
                    return;
                };
                let loc = win().location();
                let req = parse_location(
                    &loc.pathname().unwrap_or_default(),
                    &loc.search().unwrap_or_default(),
                    &s.base,
                );
                let latest = latest_of(m);
                resolve_request(m, &req, latest.as_ref()).race.map(|r| r.id)
            };
            if let Some(id) = target_id {
                go_to(st_c.clone(), id, HistoryMode::None);
            }
        });
        let _ = win().add_event_listener_with_callback("popstate", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // #main click delegation
    if let Some(el) = by_id("main") {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if let Some(mode_el) = t.closest(".mode").ok().flatten()
                && let Some(m_str) = mode_el.get_attribute("data-mode")
                && let Some(mode) = Mode::from_str(&m_str)
            {
                {
                    let mut s = st_c.borrow_mut();
                    if mode == Mode::Tyres
                        && s.view.compound.is_none()
                        && let Some(r) = s.record.as_ref()
                    {
                        s.view.compound = sorted_compounds(r).get(1).map(|c| c.compound.clone());
                    }
                    s.view.mode = mode;
                }
                render_view(&st_c);
                announce(page_mode_label(mode.as_str()));
                return;
            }
            if let Some(chip) = t.closest(".chip").ok().flatten()
                && let Some(v_str) = chip.get_attribute("data-view")
                && let Some(cv) = CarView::from_str(&v_str)
            {
                st_c.borrow_mut().view.car_view = cv;
                render_view(&st_c);
                return;
            }
            if let Some(corner_el) = t.closest(".corner").ok().flatten()
                && let Some(c_str) = corner_el.get_attribute("data-corner")
                && let Some(c) = Corner::from_str(&c_str)
            {
                {
                    let mut s = st_c.borrow_mut();
                    s.view.corner = if s.view.corner == Some(c) {
                        None
                    } else {
                        Some(c)
                    };
                }
                render_view(&st_c);
                return;
            }
            if let Some(comp_el) = t.closest(".compound").ok().flatten()
                && let Some(cid) = comp_el.get_attribute("data-compound")
            {
                {
                    let mut s = st_c.borrow_mut();
                    s.view.mode = Mode::Tyres;
                    s.view.compound = Some(cid);
                }
                render_view(&st_c);
                return;
            }
            if let Some(tool) = t.closest(".tool").ok().flatten()
                && let Some(action) = tool.get_attribute("data-action")
            {
                if action == "reset" {
                    call_viewer_method(&st_c.borrow().viewer, "reset_camera", &[]);
                } else if action == "rotate" {
                    let on = tool.get_attribute("aria-pressed").as_deref() != Some("true");
                    let _ = tool.set_attribute("aria-pressed", &on.to_string());
                    call_viewer_method(
                        &st_c.borrow().viewer,
                        "set_auto_rotate",
                        &[JsValue::from_bool(on)],
                    );
                }
            }
        });
        let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // #r-weather timezone change
    if let Some(el) = by_id("r-weather") {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Some(sel) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            if sel.id() != "weather-timezone" {
                return;
            }
            let html = {
                let mut s = st_c.borrow_mut();
                let Some(tz) = s.weekend.as_ref().map(|w| w.time_zone.clone()) else {
                    return;
                };
                s.weather_zone = if sel.value() == tz {
                    tz
                } else {
                    "Europe/Athens".to_string()
                };
                weather_preview(s.weekend.as_ref(), &s.weather_zone, now_ms())
            };
            if let Some(w_el) = by_id("r-weather") {
                set_html(&w_el, &html);
            }
            if let Some(tz_el) =
                by_id("weather-timezone").and_then(|e| e.dyn_into::<HtmlElement>().ok())
            {
                let _ = tz_el.focus();
            }
        });
        let _ = el.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn setup_viewer(st: &Rc<RefCell<AppState>>) {
    let Some(host) = by_id("canvas-host") else {
        return;
    };
    let Some(loading) = by_id("loading-3d").and_then(|e| e.dyn_into::<HtmlElement>().ok()) else {
        return;
    };

    let start_viewer = Rc::new({
        let st_c = st.clone();
        let host_c = host.clone();
        let loading_c = loading.clone();
        move || {
            loading_c.set_hidden(false);
            if !has_webgl2() {
                let _ = host_c.set_attribute("data-webgl", "unavailable");
                loading_c.set_text_content(Some(STRINGS_EL.no_gl));
                return;
            }
            let st_async = st_c.clone();
            let host_async = host_c.clone();
            let loading_async = loading_c.clone();
            spawn_local(async move {
                let (viewer_url, config_json) = {
                    let s = st_async.borrow();
                    let Some(r) = s.record.as_ref() else {
                        return;
                    };
                    let cfg = ViewerConfig {
                        base: &s.base,
                        record: r,
                        track: s.track.as_ref(),
                        view: &s.view,
                        reduced_motion: reduced_motion(),
                    };
                    (
                        s.viewer_url.clone(),
                        serde_json::to_string(&cfg).unwrap_or_default(),
                    )
                };

                let mod_res = JsFuture::from(dynamic_import(&viewer_url)).await;
                let Ok(module) = mod_res else {
                    if let Err(err) = mod_res {
                        web_sys::console::warn_2(&"TYRES 3D module load failed:".into(), &err);
                    }
                    let _ = host_async.set_attribute("data-webgl", "failed");
                    loading_async.set_text_content(Some(STRINGS_EL.failed_3d));
                    return;
                };
                let Ok(create_fn) = Reflect::get(&module, &"createViewer".into())
                    .and_then(|f| f.dyn_into::<Function>())
                else {
                    let _ = host_async.set_attribute("data-webgl", "failed");
                    loading_async.set_text_content(Some(STRINGS_EL.failed_3d));
                    return;
                };

                let st_pick = st_async.clone();
                let on_pick_cb = Closure::<dyn FnMut(String)>::new(move |payload: String| {
                    on_pick(&st_pick, &payload);
                });

                let host_ready = host_async.clone();
                let loading_ready = loading_async.clone();
                let on_ready_cb = Closure::<dyn FnMut()>::new(move || {
                    let _ = host_ready.class_list().add_1("has-3d");
                    if let Some(fb) = by_id("r-fallback") {
                        let _ = fb.set_attribute("aria-hidden", "true");
                    }
                    set_hidden("view-tools", false);
                    loading_ready.set_hidden(true);
                });

                let st_fail = st_async.clone();
                let host_fail = host_async.clone();
                let loading_fail = loading_async.clone();
                let on_fail_cb = Closure::<dyn FnMut(String)>::new(move |reason: String| {
                    st_fail.borrow_mut().viewer = None;
                    let _ = host_fail.class_list().remove_1("has-3d");
                    if let Some(fb) = by_id("r-fallback") {
                        let _ = fb.remove_attribute("aria-hidden");
                    }
                    set_hidden("view-tools", true);
                    loading_fail.set_text_content(Some(&format!("{reason} {PAGE_VIEWER_FLAT}")));
                    loading_fail.set_hidden(false);
                });

                let args = Array::new();
                args.push(&host_async);
                args.push(&JsValue::from_str(&config_json));
                args.push(on_pick_cb.as_ref().unchecked_ref());
                args.push(on_ready_cb.as_ref().unchecked_ref());
                args.push(on_fail_cb.as_ref().unchecked_ref());

                on_pick_cb.forget();
                on_ready_cb.forget();
                on_fail_cb.forget();

                match create_fn.apply(&JsValue::NULL, &args) {
                    Ok(promise_val) => {
                        let promise: js_sys::Promise = promise_val.unchecked_into();
                        match JsFuture::from(promise).await {
                            Ok(handle) => {
                                st_async.borrow_mut().viewer = Some(handle);
                            }
                            Err(err) => {
                                web_sys::console::warn_2(
                                    &"TYRES 3D viewer init failed:".into(),
                                    &err,
                                );
                                let msg = format!("{err:?}").to_lowercase();
                                let no_gl = msg.contains("webgl") || msg.contains("context");
                                let _ = host_async.set_attribute(
                                    "data-webgl",
                                    if no_gl { "unavailable" } else { "failed" },
                                );
                                loading_async.set_text_content(Some(if no_gl {
                                    STRINGS_EL.no_gl
                                } else {
                                    STRINGS_EL.failed_3d
                                }));
                            }
                        }
                    }
                    Err(_) => {
                        let _ = host_async.set_attribute("data-webgl", "failed");
                        loading_async.set_text_content(Some(STRINGS_EL.failed_3d));
                    }
                }
            });
        }
    });

    if connection_save_data() {
        set_html(
            &loading,
            &format!(
                r#"<button type="button" class="chip" id="load-3d">{}</button>"#,
                escape_html(PAGE_VIEWER_LOAD)
            ),
        );
        loading.set_hidden(false);
        if let Some(btn) = by_id("load-3d") {
            let sv = start_viewer.clone();
            let cb = Closure::once(move || sv());
            let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
            cb.forget();
        }
        return;
    }

    let io_slot: Rc<RefCell<Option<IntersectionObserver>>> = Rc::new(RefCell::new(None));
    let io_slot_c = io_slot.clone();
    let sv = start_viewer.clone();
    let io_cb = Closure::<dyn FnMut(Array)>::new(move |entries: Array| {
        let mut visible = false;
        for i in 0..entries.length() {
            if let Ok(entry) = entries.get(i).dyn_into::<IntersectionObserverEntry>()
                && entry.is_intersecting()
            {
                visible = true;
                break;
            }
        }
        if !visible {
            return;
        }
        if let Some(obs) = io_slot_c.borrow_mut().take() {
            obs.disconnect();
        }
        let sv2 = sv.clone();
        let idle_cb = Closure::<dyn FnMut()>::new(move || sv2());
        schedule_idle(&idle_cb);
        idle_cb.forget();
    });
    if let Ok(io) = IntersectionObserver::new(io_cb.as_ref().unchecked_ref()) {
        io.observe(&host);
        *io_slot.borrow_mut() = Some(io);
    }
    io_cb.forget();
}

fn setup_embed_dialog(st: &Rc<RefCell<AppState>>) {
    let Some(dialog) = by_id("embed-dialog").and_then(|e| e.dyn_into::<HtmlDialogElement>().ok())
    else {
        return;
    };
    let Some(frame) = by_id("embed-preview").and_then(|e| e.dyn_into::<HtmlIFrameElement>().ok())
    else {
        return;
    };
    let Some(code) = by_id("embed-code").and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok())
    else {
        return;
    };
    let Some(copy) = by_id("embed-copy").and_then(|e| e.dyn_into::<HtmlButtonElement>().ok())
    else {
        return;
    };
    let Some(download) =
        by_id("embed-download").and_then(|e| e.dyn_into::<HtmlAnchorElement>().ok())
    else {
        return;
    };
    let Some(status) = by_id("embed-status") else {
        return;
    };
    let Some(open) = by_id("embed-open").and_then(|e| e.dyn_into::<HtmlButtonElement>().ok())
    else {
        return;
    };

    open.set_hidden(false);
    let current_src: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    let choice = {
        let dialog_c = dialog.clone();
        move |name: &str| -> String {
            dialog_c
                .query_selector(&format!(r#"input[name="{name}"]:checked"#))
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                .map(|i| i.value())
                .unwrap_or_default()
        }
    };

    let update = Rc::new({
        let st_c = st.clone();
        let dialog_c = dialog.clone();
        let frame_c = frame.clone();
        let code_c = code.clone();
        let copy_c = copy.clone();
        let download_c = download.clone();
        let status_c = status.clone();
        let src_c = current_src.clone();
        let choice_c = choice.clone();
        move || {
            let s = st_c.borrow();
            let Some(r) = s.record.as_ref() else {
                return;
            };
            let panel_str = choice_c("embed-panel");
            if let Some(img_in) = dialog_c
                .query_selector(r#"input[name="embed-format"][value="image"]"#)
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                let disable = panel_str == "3d";
                img_in.set_disabled(disable);
                if disable
                    && img_in.checked()
                    && let Some(ifr) = dialog_c
                        .query_selector(r#"input[name="embed-format"][value="iframe"]"#)
                        .ok()
                        .flatten()
                        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                {
                    ifr.set_checked(true);
                }
            }
            let lang = EmbedLang::from_str(&choice_c("embed-lang")).unwrap_or(EmbedLang::El);
            let rel = if panel_str == "season" {
                season_embed_path(&s.base, lang, r.season)
            } else {
                let p = EmbedPanel::from_str(&panel_str).unwrap_or(EmbedPanel::Summary);
                embed_path(&s.base, lang, r.season, &r.slug, p)
            };
            let href = win().location().href().unwrap_or_default();
            let full_url = Url::new_with_base(&rel, &href)
                .map(|u| u.href())
                .unwrap_or(rel);
            *src_c.borrow_mut() = full_url.clone();
            copy_c.set_disabled(true);
            download_c.set_hidden(true);
            status_c.set_text_content(Some(""));
            code_c.set_value("");
            frame_c.set_src(&full_url);
        }
    });

    // iframe load
    {
        let st_c = st.clone();
        let frame_c = frame.clone();
        let code_c = code.clone();
        let copy_c = copy.clone();
        let download_c = download.clone();
        let status_c = status.clone();
        let src_c = current_src.clone();
        let choice_c = choice.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            let src = src_c.borrow().clone();
            let s = st_c.borrow();
            let Some(r) = s.record.as_ref() else {
                return;
            };
            let Some(fdoc) = frame_c.content_document() else {
                code_c.set_value("");
                if !src.is_empty() {
                    status_c.set_text_content(Some(PAGE_EMBED_PREVIEW_FAILED));
                }
                return;
            };
            let Some(panel_el) = fdoc.query_selector(".e").ok().flatten() else {
                code_c.set_value("");
                if !src.is_empty() {
                    status_c.set_text_content(Some(PAGE_EMBED_PREVIEW_FAILED));
                }
                return;
            };
            if src.is_empty() {
                return;
            }
            let height = panel_el.get_bounding_client_rect().height().ceil() as u32;
            let _ = frame_c
                .style()
                .set_property("height", &format!("{height}px"));
            let title_raw = fdoc.title();
            let title = title_raw
                .strip_suffix(" | F1 Stories")
                .unwrap_or(&title_raw);

            if choice_c("embed-format") == "image" {
                let lang = EmbedLang::from_str(&choice_c("embed-lang")).unwrap_or(EmbedLang::El);
                let panel_str = choice_c("embed-panel");
                let rel_img = if panel_str == "season" {
                    season_image_path(&s.base, lang, r.season)
                } else {
                    let p = EmbedPanel::from_str(&panel_str).unwrap_or(EmbedPanel::Summary);
                    embed_image_path(&s.base, lang, r.season, &r.slug, p)
                };
                let href = win().location().href().unwrap_or_default();
                let img_url = Url::new_with_base(&rel_img, &href)
                    .map(|u| u.href())
                    .unwrap_or(rel_img);

                let alt = if let Ok(cloned) = panel_el.clone_node_with_deep(true) {
                    // panel_el belongs to the preview iframe's realm, so instanceof window.Element would be false.
                    let cel: Element = cloned.unchecked_into();
                    if let Ok(rm_list) = cel.query_selector_all(r#".e-brand, [aria-hidden="true"]"#)
                    {
                        for i in 0..rm_list.length() {
                            if let Some(node) = rm_list.get(i) {
                                let el: Element = node.unchecked_into();
                                el.remove();
                            }
                        }
                    }
                    cel.text_content()
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    String::new()
                };
                let w_tot = PANEL_IMAGE_WIDTH + 2 * PANEL_IMAGE_MARGIN;
                let h_tot = height + 2 * PANEL_IMAGE_MARGIN;
                code_c.set_value(&format!(
                    r#"<img src="{}" alt="{}" width="{w_tot}" height="{h_tot}" loading="lazy" style="display:block;width:100%;max-width:{w_tot}px;height:auto;" />"#,
                    escape_html(&img_url),
                    escape_html(&alt),
                ));
                download_c.set_href(&img_url);
                download_c.set_hidden(false);
            } else {
                let iframe_title = page_embed_iframe_title(title);
                code_c.set_value(&format!(
                    r#"<iframe src="{}" title="{}" width="100%" height="{height}" loading="lazy" style="border:0;width:100%;max-width:100%;display:block;"></iframe>"#,
                    escape_html(&src),
                    escape_html(&iframe_title),
                ));
            }
            copy_c.set_disabled(false);
        });
        let _ = frame.add_event_listener_with_callback("load", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // open button
    {
        let st_c = st.clone();
        let dialog_c = dialog.clone();
        let upd = update.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            let mode = st_c.borrow().view.mode;
            if matches!(mode, Mode::CircuitInfo | Mode::Weather)
                && let Some(inp) = dialog_c
                    .query_selector(&format!(
                        r#"input[name="embed-panel"][value="{}"]"#,
                        mode.as_str()
                    ))
                    .ok()
                    .flatten()
                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                inp.set_checked(true);
            }
            upd();
            let _ = dialog_c.show_modal();
        });
        let _ = open.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // dialog change & close
    {
        let upd = update.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| upd());
        let _ = dialog.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let frame_c = frame.clone();
        let src_c = current_src.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            *src_c.borrow_mut() = String::new();
            frame_c.set_src("about:blank");
        });
        let _ = dialog.add_event_listener_with_callback("close", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // copy button
    {
        let code_c = code.clone();
        let status_c = status.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            let text = code_c.value();
            let code_a = code_c.clone();
            let status_a = status_c.clone();
            spawn_local(async move {
                let nav = win().navigator();
                let clipboard = nav.clipboard();
                match JsFuture::from(clipboard.write_text(&text)).await {
                    Ok(_) => status_a.set_text_content(Some(PAGE_EMBED_COPIED)),
                    Err(_) => {
                        code_a.select();
                        status_a.set_text_content(Some(PAGE_EMBED_COPY_BLOCKED));
                    }
                }
            });
        });
        let _ = copy.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn start_countdown() {
    let Some(el) = by_id("nav-countdown").and_then(|e| e.dyn_into::<HtmlElement>().ok()) else {
        return;
    };
    let tick = move || {
        let now = now_ms();
        match next_race(now, CALENDAR) {
            None => el.set_hidden(true),
            Some(race) => {
                el.set_hidden(false);
                if let Some(n) = el.query_selector(".nav-countdown-name").ok().flatten() {
                    n.set_text_content(Some(race.name));
                }
                if let Some(t) = el.query_selector(".nav-countdown-time").ok().flatten() {
                    t.set_text_content(Some(&format_countdown(race.start_ms - now)));
                }
            }
        }
    };
    tick();
    let cb = Closure::<dyn FnMut()>::new(tick);
    let _ = win().set_interval_with_callback_and_timeout_and_arguments_0(
        cb.as_ref().unchecked_ref(),
        60_000,
    );
    cb.forget();
}

pub fn start(base: String, viewer_url: String) {
    start_countdown();

    let boot_raw = by_id("boot")
        .and_then(|e| e.text_content())
        .unwrap_or_else(|| "{}".to_string());
    let boot: BootData = serde_json::from_str(&boot_raw).unwrap_or(BootData {
        record: None,
        track: None,
        weekend: None,
        not_found: false,
    });

    let rec = boot.record.and_then(|v| parse_race_record(v).ok());
    if rec.is_none() {
        notice(Some(PAGE_NOTICE_BOOT_DAMAGED));
    }
    let trk = boot.track.and_then(|v| parse_track_shape(v).ok());
    let wkd = boot
        .weekend
        .and_then(|v| parse_weekend(v).ok())
        .filter(|w| {
            rec.as_ref().map(|r| r.id.as_str()) == Some(w.race_id.as_str())
                && weekend_problems(w).is_empty()
        });

    let not_found = boot.not_found;
    let st = Rc::new(RefCell::new(AppState {
        base,
        viewer_url,
        manifest: None,
        record: rec,
        track: trk,
        weekend: wkd,
        weather_zone: "Europe/Athens".to_string(),
        view: ViewState::default(),
        viewer: None,
        nav_token: 0,
        race_cache: HashMap::new(),
        track_cache: HashMap::new(),
    }));

    bind_events(&st);
    setup_embed_dialog(&st);

    let st_boot = st.clone();
    spawn_local(async move {
        let manifest_url = format!("{}data/manifest.json", st_boot.borrow().base);
        match fetch_json(&manifest_url).await.and_then(parse_manifest) {
            Ok(m) => {
                st_boot.borrow_mut().manifest = Some(m);
            }
            Err(_) => {
                notice(Some(PAGE_NOTICE_MANIFEST_FAILED));
            }
        }

        let resolution = {
            let s = st_boot.borrow();
            s.manifest.as_ref().map(|m| {
                let loc = win().location();
                let req = parse_location(
                    &loc.pathname().unwrap_or_default(),
                    &loc.search().unwrap_or_default(),
                    &s.base,
                );
                let latest = latest_of(m);
                resolve_request(m, &req, latest.as_ref())
            })
        };

        if let Some(res) = resolution {
            let has_rec = st_boot.borrow().record.is_some();
            if !has_rec
                && let Some(ref target) = res.race
                && let Ok(record) = load_race(&st_boot, &target.id).await
            {
                let tid = record.circuit.track_id.clone();
                let track = load_track(&st_boot, tid.as_deref()).await;
                let weekend = load_weekend(&st_boot, &record.id).await;
                {
                    let mut s = st_boot.borrow_mut();
                    s.record = Some(record);
                    s.track = track;
                    s.weekend = weekend;
                }
                render_race(&st_boot, false);
                update_head(&st_boot);
            }
            if st_boot.borrow().record.is_none() {
                return;
            }
            let cur_id = st_boot.borrow().record.as_ref().unwrap().id.clone();
            let search_nonempty = !win().location().search().unwrap_or_default().is_empty();
            if let Some(ref target) = res.race
                && target.id != cur_id
            {
                go_to(st_boot.clone(), target.id.clone(), HistoryMode::Replace);
            } else if search_nonempty && res.race.is_some() {
                write_history(&st_boot, HistoryMode::Replace);
            }
            if let Some(ref msg) = res.notice
                && !not_found
            {
                notice(Some(&page_notice_resolve(msg)));
            }
            if let Some(ref r) = st_boot.borrow().record {
                let data = Object::new();
                let _ = Reflect::set(&data, &"raceId".into(), &JsValue::from_str(&r.id));
                if let Ok(hist) = win().history() {
                    let _ = hist.replace_state_with_url(&data, "", None);
                }
            }
        }
        if st_boot.borrow().record.is_none() {
            return;
        }
        sync_controls(&st_boot);
        setup_viewer(&st_boot);
    });
}
