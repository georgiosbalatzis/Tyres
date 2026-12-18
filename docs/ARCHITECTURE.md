# Architecture

TYRES is a static web application built in Rust and WebAssembly. Every race page, article embed, and 404 page is prerendered at build time by `tyres-cli`; the browser loads two small WASM bundles to hydrate interactions and render the 3D scene via `wgpu`.

## Workspace crates

```text
crates/
├── tyres-core     Pure domain logic + HTML/SVG/OG templates (compiled to native + wasm32)
├── tyres-web      wasm-bindgen client app (main page + 3D embed)
├── tyres-viewer   wgpu 3D viewer (WebGPU with WebGL2 fallback)
└── tyres-cli      SSG builder, dev/preview server, data pipeline, PNG runner
```

### `tyres-core`

Shared library with zero DOM or filesystem dependencies:

- `domain::schema` — Serde types for `RaceRecord`, `Manifest`, `TrackShape`, `Weekend`, and optional `schemars` JSON Schema generation.
- `domain::derived_metrics` — computed indicators (overall stress, thermal vs mechanical bias, front/rear axle demand, compound step). Always labelled as derived in the UI.
- `domain::selection` & `domain::url_state` — default race selection (latest verified/upcoming round), clean URL routing (`/{season}/{slug}/`), and query/hash state (`?mode=`, `?compound=`, `?demand=`).
- `domain::weekend` & `domain::format` — session status calculation, Athens/local time formatting, and `null` → `"Δεν δόθηκε"` formatting.
- `ui::*` — typed `Html` string builder (`html.rs`), full page sections (`page.rs`, `templates.rs`), circuit info (`circuit_info.rs`), weather (`weather.rs`), countdown (`countdown.rs`), article embeds (`embed.rs`), 2D SVG fallback (`fallback_svg.rs`), OG cards (`og_card.rs`), and Greek/English copy (`strings.rs`).

### `tyres-web`

Compiled with `wasm-pack --target web` into `pkg/web/`:

- `app.rs` — hydrates the prerendered DOM: season/race pickers, prev/next stepper, view tabs (`Μονοθέσιο`, `Ελαστικά`, `Σεζόν`), compound/demand selection, embed dialog, URL sync (`history.pushState`), and lazy loading of the 3D viewer when the stage enters the viewport.
- `embed3d.rs` — minimal controller for `/embed/{lang}/{season}/{slug}/3d/` that mounts `tyres-viewer` and binds compound/view toggles.

### `tyres-viewer`

Compiled with `wasm-pack --target web` into `pkg/viewer/`:

- `viewer.rs` — single `<canvas>` `wgpu` renderer requesting WebGPU first and falling back to WebGL2 with `adapter.limits()` for software/constrained GPUs. Handles pointer/touch orbit, wheel zoom, keyboard controls, `ResizeObserver`, `IntersectionObserver` pause, and `prefers-reduced-motion`.
- `model.rs` — parses `public/models/f1car.glb` with `gltf`, centres/normalises the mesh, and maps wheel positions.
- `geometry.rs` — procedural tyre geometry (tread, sidewall, rim) with per-vertex axial/tread/sidewall masks and a soft radial contact shadow decal.
- `shader.wgsl` — PBR metallic-roughness lighting with Khronos PBR Neutral tone mapping, compound sidewall colouring, and demand-band heat shading on tyres.

### `tyres-cli`

Native binary handling builds, serving, and data workflows:

- `ssg.rs` — builds `tyres-web` and `tyres-viewer` via `wasm-pack`, merges `data/` into `public/data/`, hashes CSS/fonts/WASM/JS into `dist/assets/` (stripping CSS comments and rewriting font URLs), injects CSP headers and font preloads into `index.html`, `embed.html`, and `embed-3d.html`, and prerenders every race page, embed page, `404.html`, `robots.txt`, and `sitemap.xml`.
- `data_build.rs` & `merge.rs` — merges `data/generated/` + `data/overrides/` + `data/reference/`, validates against schema rules, writes JSON Schemas to `data/schemas/`, and emits `public/data/`.
- `pipeline.rs` — Pirelli pressroom discovery (`data-update`), review/verify/source checks, Open-Meteo + Jolpica weekend refresh (`weekend-update`), circuit outline importer (`track-import`), brand asset drift check (`site-check`), and Playwright PNG batch dispatch (`og` → `scripts/render-pngs.mjs`).
- `legacy_redirects.rs` — generates compatibility redirect HTML (`dist-legacy/`) from `dist/` so old `georgiosbalatzis.github.io/Tyres/` links redirect to `https://f1-stories.gr/tyres/`.
- `serve.rs` — local `axum` static server mirroring GitHub Pages base-path routing.

## Templates and build pipeline

HTML templates (`index.html`, `embed.html`, `embed-3d.html`) use explicit comment markers (`<!--app:head-->`, `<!--app:main-->`, `<!--app:boot-->`, `<!--app:script-->`, `<!--embed:styles-->`, `<!--embed:body-->`, `<!--embed:script-->`) and `%BASE_URL%`. `ssg.rs` resolves every marker at build time; Playwright tests assert no unresolved placeholders remain in rendered HTML.

## Security and runtime guarantees

- **Static-only**: zero backend API calls at runtime. The browser only fetches same-origin JSON (`data/manifest.json`, `data/races/{id}.json`, `data/tracks/{id}.json`, `data/weekends/{id}.json`), `models/f1car.glb`, and hashed assets.
- **Content Security Policy**: injected into every HTML page (`default-src 'self'`, `script-src 'self' 'wasm-unsafe-eval'` on interactive pages; `script-src 'none'` on static embeds).
- **Safe HTML construction**: all rendered strings pass through `tyres_core::ui::html::Html` escaping; URLs are validated with `safe_url`.
- **Single GPU context**: one `<canvas>` per page, resized and paused cleanly via observers, with an inline SVG fallback whenever WebGPU/WebGL2 is unavailable.
- **No fabricated numbers**: missing fields remain `null` in JSON and render as `"Δεν δόθηκε"` (`"Not provided"` in English embeds).

## Deployment modes

- `npm run build:f1stories` builds for `BASE_PATH=/tyres/` with `SITE_URL=https://f1-stories.gr/tyres/`, rewrites `f1-stories.gr` shell links to same-origin paths, and renders OG/panel PNGs. Consumed by `f1StoriesPage`.
- `pages-mode.json` controls `.github/workflows/deploy.yml` on GitHub Pages (`"legacy-redirects"` publishes `dist-legacy/`; `"app"` publishes the full standalone site).
