mod app;
mod embed3d;

use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
export function dynamic_import(url) {
  return import(/* webpackIgnore: true */ url);
}
export function has_webgl2() {
  try {
    const c = document.createElement('canvas');
    const gl = c.getContext('webgl2');
    if (!gl) return false;
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return true;
  } catch {
    return false;
  }
}
export function connection_save_data() {
  try {
    return !!(navigator && navigator.connection && navigator.connection.saveData);
  } catch {
    return false;
  }
}
export function schedule_idle(cb) {
  if (typeof window !== 'undefined' && typeof window.requestIdleCallback === 'function') {
    window.requestIdleCallback(() => cb(), { timeout: 500 });
  } else {
    setTimeout(() => cb(), 200);
  }
}
")]
extern "C" {
    pub(crate) fn dynamic_import(url: &str) -> js_sys::Promise;
    pub(crate) fn has_webgl2() -> bool;
    pub(crate) fn connection_save_data() -> bool;
    pub(crate) fn schedule_idle(cb: &Closure<dyn FnMut()>);
}

#[wasm_bindgen]
pub fn start_app(base: String, viewer_url: String) {
    console_error_panic_hook::set_once();
    app::start(base, viewer_url);
}

#[wasm_bindgen]
pub fn start_embed_3d(base: String, viewer_url: String) {
    console_error_panic_hook::set_once();
    embed3d::start(base, viewer_url);
}
