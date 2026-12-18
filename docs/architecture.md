# Architecture

TYRES is a Rust workspace that builds a static site with WebAssembly hydration and a `wgpu` 3D viewer. Every race page, article embed and `404.html` is prerendered at build time by `tyres-cli`.

## Crates

- `crates/tyres-core` holds the shared domain types, derived metrics, URL/selection logic, weekend and weather formatting, Greek/English strings and pure HTML/SVG/OG renderers. It compiles to both native and `wasm32`.
- `crates/tyres-web` compiles to WebAssembly with `wasm-pack` and hydrates the main page (`app.rs`) and the 3D article embed (`embed3d.rs`).
- `crates/tyres-viewer` compiles to WebAssembly and renders the F1 car, procedural tyres and circuit ribbon on a single `<canvas>` via `wgpu` (WebGPU with WebGL2 fallback, falling back to inline SVG when neither is available).
- `crates/tyres-cli` builds `dist/`, serves it locally with Axum, runs the Pirelli / Open-Meteo / Jolpica data commands, generates legacy github.io redirect pages and invokes `scripts/render-pngs.mjs` to capture OG cards and static panel PNGs.

## Build and runtime

`tyres-cli build` merges `data/` into `public/data/`, hashes CSS, WOFF2 fonts and WASM bundles into `dist/assets/`, injects a Content Security Policy and font preloads into `index.html`, `embed.html` and `embed-3d.html`, and writes every prerendered page and embed.

No external API is called in the browser. Runtime fetches are same-origin only (`data/manifest.json`, `data/races/{id}.json`, `data/tracks/{id}.json`, `data/weekends/{id}.json`, `models/f1car.glb` and hashed assets). Interactive pages run with `script-src 'self' 'wasm-unsafe-eval'`; static embeds run with `script-src 'none'`.

`npm run build:f1stories` builds for `BASE_PATH=/tyres/` and `SITE_URL=https://f1-stories.gr/tyres/`, rewrites shell links to same-origin paths and renders the PNGs. `pages-mode.json` controls whether GitHub Pages publishes `dist/` (`"app"`) or redirect pages from `dist-legacy/` (`"legacy-redirects"`).
