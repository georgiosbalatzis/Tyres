# TYRES. — F1 Stories Race Desk

Interactive reference for Formula 1 tyre compounds, circuit demands, setup limits, circuit layouts, and weekend weather forecasts, built for [F1 Stories](https://f1-stories.gr/).

Live at **[f1-stories.gr/tyres/](https://f1-stories.gr/tyres/)**. Unofficial project; all Pirelli figures are credited to Pirelli Pressroom and link back to the published preview.

## Stack

- **Rust workspace (`crates/`)**:
  - `tyres-core` — data schema, derived metrics, URL/selection logic, weekend/weather formatting, and HTML/SVG/OG renderers shared between SSG and the browser.
  - `tyres-web` — WebAssembly client (`wasm-bindgen` + `web-sys`) hydrating the main page and the 3D embed.
  - `tyres-viewer` — WebAssembly 3D renderer (`wgpu` over WebGPU / WebGL2) for the F1 car and 3-tyre comparison bench.
  - `tyres-cli` — static site generator, local preview server, data pipeline, and PNG card/panel runner.
- **Plain CSS + static assets**: `src/styles/*.css`, self-hosted WOFF2 fonts (`src/assets/fonts/`), blocking theme init (`public/theme.js`), and a single GLB car model (`public/models/f1car.glb`).
- **Node 24 + Playwright**: E2E tests (`tests/e2e/`) and headless Chromium PNG rendering (`scripts/render-pngs.mjs`).

## Prerequisites

- Rust stable with the `wasm32-unknown-unknown` target, `rustfmt`, and `clippy`
- [`wasm-pack`](https://rustwasm.github.io/wasm-pack/installer/)
- Node.js `>= 24`

## Commands

```bash
npm ci
npm run dev              # build dev WASM + static site and serve at http://localhost:5173
npm run build            # release build (BASE_PATH=/ by default)
npm run build:f1stories  # production build for https://f1-stories.gr/tyres/ + OG/panel PNGs
npm run preview          # serve dist/ at http://localhost:4173
npm run lint             # cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
npm test                 # cargo test --workspace
npm run test:e2e         # Playwright E2E suite (desktop + mobile against dist/)
npm run check            # lint + test + release build
```

Data and maintenance commands (all backed by `crates/tyres-cli`):

```bash
npm run data:build          # merge data/generated + data/overrides + reference into public/data/
npm run data:update         # discover new Pirelli pressroom previews (supports -- --dry-run, --since, --max)
npm run data:review         # list records awaiting human verification
npm run data:verify         # cross-check generated vs override files
npm run data:check-sources  # HEAD-check every stored Pirelli URL
npm run weekend:update      # refresh session schedules (Jolpica) and forecasts (Open-Meteo)
npm run track:import        # import a circuit outline from bacinger/f1-circuits
npm run site:check          # check brand assets against f1-stories.gr
npm run og                  # render Open Graph cards and static embed panel PNGs
```

## Publishing

- **Primary site (`https://f1-stories.gr/tyres/`)**: built by [`f1StoriesPage`](https://github.com/georgiosbalatzis/f1StoriesPage) via `npm run build:f1stories` from the commit pinned in `f1StoriesPage/config/ecosystem-sources.json`.
- **Legacy GitHub Pages (`https://georgiosbalatzis.github.io/Tyres/`)**: controlled by [`pages-mode.json`](pages-mode.json) (`"legacy-redirects"`). On `main` pushes after CI passes, `.github/workflows/deploy.yml` publishes redirect pages pointing to `https://f1-stories.gr/tyres/`.
- **Scheduled Pirelli discovery**: `.github/workflows/update-pirelli.yml` runs once at `09:00 UTC` on the day before each 3-day race weekend's first session on the 2027 F1 calendar (plus manual `workflow_dispatch`), opening an auto-merging PR for generated records only — `data/overrides/` is never edited by automation.

## Article embeds

Every race ships static zero-JS panel pages and 2× PNGs in Greek (`el`) and English (`en`), plus an interactive 3D embed:

- Panel page: `https://f1-stories.gr/tyres/embed/{el|en}/{season}/{slug}/{panel}/` (`compounds`, `demands`, `setup`, `track`, `history`, `weather`, `summary`, `season`, `3d`)
- Static PNG: `https://f1-stories.gr/tyres/img/{el|en}/{season}/{slug}/{panel}.png`
- Dark theme for static embeds: append `#dark` to the embed URL.

Use the **Ενσωμάτωση** button on any race page to copy a ready-made iframe or image snippet.

## Repository layout

```text
crates/
  tyres-core/     Domain types, metrics, URL state, HTML/SVG/OG renderers
  tyres-web/      WASM client app and 3D embed controller
  tyres-viewer/   WASM wgpu 3D car & tyre bench renderer
  tyres-cli/      SSG build, local server, Pirelli/weather/track CLI
data/
  generated/      Automated Pirelli preview extractions
  overrides/      Human-verified / transcribed race records
  reference/      Circuit metadata, history, venue coordinates
  schemas/        JSON Schemas generated from tyres-core
  sources/        Classified Pirelli sitemap URL index
  tracks/         Normalized 2D circuit outlines
  weekends/       Session schedules and Open-Meteo forecasts
docs/             Architecture, data pipeline, sources, design system
public/           Brand marks, flags, sponsor logos, theme.js, f1car.glb
scripts/          Headless Chromium PNG renderer (render-pngs.mjs)
src/              CSS stylesheets and self-hosted fonts
tests/            Playwright E2E tests and Pirelli HTML parser fixtures
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Data pipeline](docs/DATA-PIPELINE.md)
- [Data sources](docs/DATA-SOURCES.md)
- [Design system](docs/DESIGN-SYSTEM.md)
