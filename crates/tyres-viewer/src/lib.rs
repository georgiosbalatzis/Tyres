pub mod geometry;
#[cfg(target_arch = "wasm32")]
mod model;
#[cfg(target_arch = "wasm32")]
mod viewer;

#[cfg(target_arch = "wasm32")]
use js_sys::Function;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use web_sys::HtmlElement;

#[cfg(target_arch = "wasm32")]
pub use viewer::ViewerHandle;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn create_viewer(
    host: HtmlElement,
    config_json: String,
    on_pick: Function,
    on_ready: Function,
    on_failure: Function,
) -> Result<ViewerHandle, JsValue> {
    console_error_panic_hook::set_once();
    viewer::create(host, config_json, on_pick, on_ready, on_failure).await
}
