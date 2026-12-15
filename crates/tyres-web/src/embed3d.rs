use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Function, Reflect};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tyres_core::domain::derived_metrics::{CarView, Corner};
use tyres_core::domain::schema::{RaceRecord, TrackShape, parse_race_record, parse_track_shape};
use tyres_core::domain::url_state::EmbedLang;
use tyres_core::ui::embed::embed_readout;
use tyres_core::ui::strings::strings;
use tyres_core::ui::templates::{Mode, ViewState, fallback_visual};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, Event, HtmlButtonElement, HtmlElement, Window};

use crate::{dynamic_import, has_webgl2};

#[derive(Deserialize)]
struct EmbedBoot {
    record: Option<Value>,
    track: Option<Value>,
    lang: Option<String>,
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

struct EmbedState {
    base: String,
    viewer_url: String,
    record: RaceRecord,
    track: Option<TrackShape>,
    lang: EmbedLang,
    view: ViewState,
    viewer: Option<JsValue>,
}

fn win() -> Window {
    web_sys::window().expect("window")
}

fn doc() -> Document {
    win().document().expect("document")
}

fn by_id(id: &str) -> Option<Element> {
    doc().get_element_by_id(id)
}

fn call_viewer(viewer: &Option<JsValue>, method: &str, args: &[JsValue]) {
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

fn render(st: &Rc<RefCell<EmbedState>>) {
    let s = st.borrow();
    if let Some(el) = by_id("r-readout") {
        el.set_inner_html(&embed_readout(
            &s.record,
            s.track.as_ref(),
            s.lang,
            s.view.mode,
            s.view.car_view,
        ));
    }
    if let Ok(btns) = doc().query_selector_all(".e-mode") {
        for i in 0..btns.length() {
            if let Some(el) = btns.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let m = el.get_attribute("data-mode").unwrap_or_default();
                let _ = el.set_attribute("aria-pressed", &(m == s.view.mode.as_str()).to_string());
            }
        }
    }
    if s.viewer.is_none()
        && let Some(fb) = by_id("r-fallback")
    {
        fb.set_inner_html(&fallback_visual(&s.record, s.track.as_ref(), &s.view));
    }
    if let Ok(vj) = serde_json::to_string(&s.view) {
        call_viewer(&s.viewer, "set_state", &[JsValue::from_str(&vj)]);
    }
}

pub fn start(base: String, viewer_url: String) {
    let raw = by_id("boot")
        .and_then(|e| e.text_content())
        .unwrap_or_else(|| "{}".into());
    let boot: EmbedBoot = serde_json::from_str(&raw).unwrap_or(EmbedBoot {
        record: None,
        track: None,
        lang: None,
    });
    let Some(record) = boot.record.and_then(|v| parse_race_record(v).ok()) else {
        if let Some(el) = by_id("e-load").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            el.set_hidden(true);
        }
        return;
    };
    let track = boot.track.and_then(|v| parse_track_shape(v).ok());
    let lang = boot
        .lang
        .as_deref()
        .and_then(EmbedLang::from_str)
        .unwrap_or(EmbedLang::El);
    let t = strings(lang);

    let st = Rc::new(RefCell::new(EmbedState {
        base,
        viewer_url,
        record,
        track,
        lang,
        view: ViewState::default(),
        viewer: None,
    }));

    // Document click delegation for mode and car-view chips
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Some(el) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|el| el.closest("[data-mode], [data-view]").ok().flatten())
            else {
                return;
            };
            {
                let mut s = st_c.borrow_mut();
                if let Some(m) = el
                    .get_attribute("data-mode")
                    .and_then(|v| Mode::from_str(&v))
                {
                    s.view.mode = m;
                }
                if let Some(v) = el
                    .get_attribute("data-view")
                    .and_then(|v| CarView::from_str(&v))
                {
                    s.view.car_view = v;
                }
            }
            render(&st_c);
        });
        let _ = doc().add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Some(el) = by_id("e-load").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        el.set_hidden(false);
    }

    let fail = Rc::new({
        let st_c = st.clone();
        move |msg: &str| {
            st_c.borrow_mut().viewer = None;
            if let Some(host) = by_id("canvas-host") {
                let _ = host.class_list().remove_1("has-3d");
            }
            if let Some(load) = by_id("load-3d").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
                load.set_hidden(true);
            }
            if let Some(reset) = by_id("e-reset").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
                reset.set_hidden(true);
            }
            if let Some(note) = by_id("e-load-note") {
                note.set_text_content(Some(msg));
            }
        }
    });

    if let Some(load_btn) = by_id("load-3d").and_then(|e| e.dyn_into::<HtmlButtonElement>().ok()) {
        let st_c = st.clone();
        let fail_c = fail.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            load_btn.set_disabled(true);
            if let Some(note) = by_id("e-load-note") {
                note.set_text_content(Some(t.loading_3d));
            }
            if !has_webgl2() {
                fail_c(t.no_gl);
                return;
            }
            let st_a = st_c.clone();
            let fail_a = fail_c.clone();
            spawn_local(async move {
                let Some(host) = by_id("canvas-host") else {
                    fail_a(t.failed_3d);
                    return;
                };
                let (viewer_url, config_json) = {
                    let s = st_a.borrow();
                    let reduced = win()
                        .match_media("(prefers-reduced-motion: reduce)")
                        .ok()
                        .flatten()
                        .map(|m| m.matches())
                        .unwrap_or(false);
                    let cfg = ViewerConfig {
                        base: &s.base,
                        record: &s.record,
                        track: s.track.as_ref(),
                        view: &s.view,
                        reduced_motion: reduced,
                    };
                    (
                        s.viewer_url.clone(),
                        serde_json::to_string(&cfg).unwrap_or_default(),
                    )
                };

                let Ok(module) = JsFuture::from(dynamic_import(&viewer_url)).await else {
                    fail_a(t.failed_3d);
                    return;
                };
                let Ok(create_fn) = Reflect::get(&module, &"createViewer".into())
                    .and_then(|f| f.dyn_into::<Function>())
                else {
                    fail_a(t.failed_3d);
                    return;
                };

                let st_pick = st_a.clone();
                let on_pick = Closure::<dyn FnMut(String)>::new(move |payload: String| {
                    if let Ok(p) = serde_json::from_str::<PickPayload>(&payload) {
                        {
                            let mut s = st_pick.borrow_mut();
                            if let Some(c) = p.corner.as_deref().and_then(Corner::from_str) {
                                s.view.corner = Some(c);
                            }
                            if let Some(comp) = p.compound {
                                s.view.compound = Some(comp);
                            }
                        }
                        render(&st_pick);
                    }
                });

                let on_ready = Closure::<dyn FnMut()>::new(move || {
                    if let Some(h) = by_id("canvas-host") {
                        let _ = h.class_list().add_1("has-3d");
                    }
                    if let Some(fb) = by_id("r-fallback") {
                        let _ = fb.set_attribute("aria-hidden", "true");
                    }
                    if let Some(el) = by_id("e-load").and_then(|e| e.dyn_into::<HtmlElement>().ok())
                    {
                        el.set_hidden(true);
                    }
                    if let Some(el) =
                        by_id("e-reset").and_then(|e| e.dyn_into::<HtmlElement>().ok())
                    {
                        el.set_hidden(false);
                    }
                });

                let fail_cb_rc = fail_a.clone();
                let on_fail = Closure::<dyn FnMut(String)>::new(move |_: String| {
                    fail_cb_rc(t.failed_3d);
                });

                let args = Array::new();
                args.push(&host);
                args.push(&JsValue::from_str(&config_json));
                args.push(on_pick.as_ref().unchecked_ref());
                args.push(on_ready.as_ref().unchecked_ref());
                args.push(on_fail.as_ref().unchecked_ref());
                on_pick.forget();
                on_ready.forget();
                on_fail.forget();

                match create_fn.apply(&JsValue::NULL, &args) {
                    Ok(p_val) => {
                        let promise: js_sys::Promise = p_val.unchecked_into();
                        match JsFuture::from(promise).await {
                            Ok(handle) => {
                                st_a.borrow_mut().viewer = Some(handle);
                            }
                            Err(err) => {
                                let msg = format!("{err:?}").to_lowercase();
                                let no_gl = msg.contains("webgl") || msg.contains("context");
                                fail_a(if no_gl { t.no_gl } else { t.failed_3d });
                            }
                        }
                    }
                    Err(_) => fail_a(t.failed_3d),
                }
            });
        });
        let _ = by_id("load-3d")
            .unwrap()
            .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Some(reset) = by_id("e-reset") {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            call_viewer(&st_c.borrow().viewer, "reset_camera", &[]);
        });
        let _ = reset.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}
