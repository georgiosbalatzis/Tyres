# F1 Stories — TYRES.

An unofficial, interactive look at each Formula 1 weekend's tyre challenge: the compounds Pirelli
brings, how hard the circuit works the tyres, setup limits, and the circuit itself — on a generic 3D
single-seater, a circuit model and a fully accessible data table.

TYRES. is the fourth **Race Desk** product of [f1stories.gr](https://f1stories.gr), after THE GRID, TELEMETRY and
GHOST CAR. The page is in Greek and wears the site's masthead, theme and footer; see
[docs/DESIGN-SYSTEM.md](docs/DESIGN-SYSTEM.md).

- Opens on the **latest Pirelli race preview** in the dataset (by publication time).
- Weekend facts link to Pirelli; circuit debut years link to official Formula 1 history. Missing values read "Δεν δόθηκε" (Not provided).
- Static site for **GitHub Pages**: no backend, no runtime calls to Pirelli.

Unofficial. Not affiliated with or endorsed by Pirelli, Formula 1 or the FIA.

## Requirements

Rust (stable + `wasm32-unknown-unknown` target), `wasm-pack`, and Node 24+ / npm (only for Playwright browser E2E tests and PNG social card rendering).

## Install and develop

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack          # if not already installed
npm ci                           # installs Playwright for E2E and OG PNG rendering
npm run dev                      # builds WASM + dist/ via tyres-cli, serves on http://localhost:5173
```

Useful commands:

| Command | What it does |
|---|---|
| `npm run check` | `cargo fmt --check`, `cargo clippy`, `cargo test --workspace`, production Rust/WASM build |
| `npm run test:e2e` | Playwright browser tests (desktop + mobile) against the Rust-built `dist/` served by `tyres-cli serve` |
| `npm run build` | `tyres-cli build` → `public/data/`, WASM (`tyres-web` + lazy `tyres-viewer` `wgpu` 3D engine), hashed CSS/fonts, and prerendered `dist/` (`/{year}/{slug}/`, embeds, `404.html`) |
| `npm run build:f1stories` | Builds for `https://f1-stories.gr/tyres/`: base `/tyres/`, canonical `SITE_URL`, same-origin links, then `og` |
| `npm run weekend:update` | Refresh official F1 session schedules and Open-Meteo weather snapshots (network, build time only) |
| `npm run preview` | Serve `dist/` locally via Axum (`tyres-cli serve`) |
| `npm run site:check` | Network: verify f1stories.gr brand assets haven't drifted |
| `npm run og` | Render Race Desk social cards (`dist/og/`) and static panel images (`dist/img/`) |

First Playwright run: `npx playwright install chromium`.

## How the data works

```
press.pirelli.com ─► data/generated/   (automation, regenerable)
humans           ─► data/overrides/    (manual, never touched by automation)
                     └─► npm run data:build ─► public/data/  (validated, published)
```

Pirelli publishes some values (compounds, circuit length, publication time) in the article
text and metadata, but the 1–5 track ratings, pressures, camber limits, laps and pit-loss appear
**only in the preview graphic**. Automation fills what the text supports and marks the rest for
review. Details: [docs/DATA-SOURCES.md](docs/DATA-SOURCES.md), [docs/DATA-PIPELINE.md](docs/DATA-PIPELINE.md).

### Updating data

```bash
npm run data:update                 # polite discovery since 1 Jan (≤ 40 pages, 5 s apart)
npm run data:update -- --since 2026-09-01 --max 10
npm run data:update -- --url https://press.pirelli.com/<article>/   # one known article
npm run data:build                  # merge + validate; prints conflicts and problems
```

`review-report.md` lists what still needs a human. In CI, the scheduled workflow opens a PR with
generated changes and posts the report to an issue labelled `data-review`.

### Weekend weather

The **Καιρός τριημέρου** tab shows one column per track-local day: conditions,
maximum/minimum air temperature in °C, mean air humidity and maximum rain chance.
Session times default to Greece; switch to track time in the tab. Standard and
Sprint schedules come from Formula1.com, including shifted dates when the chosen
time zone crosses midnight. Past weekends show **archived forecasts**, not
observed track conditions. Missing weather preserves the available schedule;
forecasts older than 24 hours carry a visible notice.

`npm run weekend:update` refreshes `data/weekends/` before `npm run build`.
Published pages and same-origin JSON contain the data; browsers never call a
weather service. Deploys refresh these snapshots, and a six-hour scheduled
redeploy refreshes forecasts on `main`. Forecasts beyond the provider's 16-day
window remain unavailable. Add future venue routing/time zones in
`data/reference/weekend-venues.json` when needed.

### Verifying transcribed values

```bash
npm run data:review                            # writes review-sheet.html: official graphic beside our values
open review-sheet.html
npm run data:verify -- 2026-bh --by "Your Name"   # only after checking every value
```

`data:verify` sets `validation.status` to `verified` with a dated note naming who checked it.

### Manual corrections (overrides)

1. Open the official preview graphic linked in the record's `source.previewAssetUrl`.
2. Create or edit `data/overrides/{season}/{id}.json` (e.g. `data/overrides/2026/2026-bh.json`).
   Only include the fields you are setting; everything else comes from `data/generated/`.
   Use `null` for values Pirelli does not publish for that race.
3. Set `provenance.<group>` to `{ "method": "infographic-transcription" | "manual", "sourceUrl", "retrievedAt" }`.
4. Set `validation.status` to `verified` only after checking every value against the source.
5. `npm run data:build && npm test` — the build rejects out-of-range values and inconsistent
   records (e.g. race distance ≠ laps × length) and names the problem.

The JSON Schemas in `data/schemas/` (generated from `src/domain/schema.ts`) give editor autocompletion.

### Adding track geometry

1. Map the circuit in `data/reference/circuits.json` (track id, names/aliases, upstream id).
2. `npm run track:import -- <upstream-id> <track-id> "<Circuit name>"` — imports a centre-line from
   [bacinger/f1-circuits](https://github.com/bacinger/f1-circuits) (MIT), projects it to metres and
   simplifies it into `data/tracks/<track-id>.json`. `npm run track:import -- --all` imports every
   circuit used by a race record.
3. Sector boundaries stay `null` unless a reliable, licensed source exists.

## Embedding in f1stories.gr articles

Open a race, press **Ενσωμάτωση** (desktop), choose a panel and language, and copy the
iframe snippet into the article. Choose **Image** for a PNG of the same panel
(social posts, newsletters) with ready alt text; images are rendered at deploy.
**Season compounds** embeds the season's compound choices by round. Embeds live at
`/Tyres/embed/{el|en}/{season}/{slug}/{panel}/`, are script-free and keep a fixed
height. Corrections to the data update every embed automatically. Details in
`docs/ARCHITECTURE.md` → Article embeds.

**Στοιχεία πίστας / Circuit information** embeds the complete circuit sheet: host
flag and location, track map, length, first championship Grand Prix, lap record
with driver and year, laps, race distance, and source links. Select this panel
for either an iframe or a PNG; opening **Ενσωμάτωση** from the circuit information
tab selects it automatically. Its route ends in `/circuit-info/` and supports
Greek, English, and the existing `#dark` theme.

## Deployment (GitHub Pages)

1. Push the repository to GitHub.
2. **Settings → Pages → Build and deployment → Source: GitHub Actions.**
3. **Settings → Actions → General → Workflow permissions:** allow GitHub Actions to create pull
   requests (needed by the data-update workflow).
4. Pushes to `main` run **CI**; when it passes, **Deploy to GitHub Pages** builds with the correct
   project base path (from `actions/configure-pages`) and deploys.

Workflows (`.github/workflows/`):

| Workflow | Trigger | Does |
|---|---|---|
| `ci.yml` | push, PR, manual / data updater dispatch | lint, typecheck, data validation, unit tests, build, Playwright |
| `deploy.yml` | CI success on `main`, every 6 h, manual | refresh schedules/weather → build with Pages base path → `actions/deploy-pages` |
| `update-pirelli.yml` | 1 day before each 2027 GP first session (09:00 UTC), manual | discover → normalise → validate → PR + branch CI → merge on green + review issue |

f1StoriesPage can also publish TYRES at `https://f1-stories.gr/tyres/` (`scripts/deployment/sources.json`
there): it builds a reviewed, pinned commit of this repository with `npm run build:f1stories`, takes `data/`
from `main` (recorded by commit and digest) and runs `weekend:update` first, as `deploy.yml` does here. The
standalone Pages deployment above is unchanged.

PRs opened with the default `GITHUB_TOKEN` do not trigger CI automatically (GitHub rule); re-run CI
from the PR or close/reopen it. Actions are pinned by commit SHA; Dependabot keeps them current.

### Moved to f1-stories.gr

[`pages-mode.json`](pages-mode.json) decides what `deploy.yml` publishes at `georgiosbalatzis.github.io/Tyres/`:

- `"app"` (current): the app, as above.
- `"legacy-redirects"`: `npm run build:legacy-redirects` builds the f1-stories.gr version (`build:f1stories`), then
  [`scripts/legacy-redirects.ts`](scripts/legacy-redirects.ts) replaces each of its pages (every race, panel and embed
  page) with one that sends readers to the same page under `https://f1-stories.gr/tyres/` with the query string and
  hash, and links it as canonical (noindex where the f1-stories.gr page is noindex). Social cards, panel images and data
  files stay at their old URLs. Any other old path is handled by `404.html`: the same page when it exists (any case,
  with or without the trailing slash), otherwise the landing page. Schedules and forecasts are not refreshed in this
  mode; the 6-hourly run rebuilds the pages so new races get one.

GitHub Pages cannot send HTTP 301s; these are client-side redirects. Without JavaScript a meta refresh goes to the same
page without the query and hash, and the page shows the link.

Publishing (repository owner): check that `https://f1-stories.gr/tyres/` is live and its scheduled refresh is healthy
(f1StoriesPage), then set `"mode": "legacy-redirects"` in a reviewed PR; CI on `main` then runs `deploy.yml`. Pages
already deploys from GitHub Actions; the `gh-pages` branch is not served.

Rollback: set `"mode": "app"` and merge. Roll this back **before** rolling f1-stories.gr back to a release without
the tools: that release's `/tyres/` pages point to github.io, and with the redirects live here readers would be sent
back and forth.

## Project layout

```
crates/
  tyres-core/    Shared Rust domain (schemas, validation, derived metrics, URL state, weekend) + HTML/SVG/embed templates
  tyres-web/     Browser WASM (wasm-bindgen + web-sys): main app and 3D embed controllers, lazy-loads tyres-viewer
  tyres-viewer/  Browser WASM (wgpu + WGSL + gltf + glam): 3D F1 car, tyre demand shader, circuit ribbon, orbit & picking
  tyres-cli/     Native Rust CLI: SSG → dist/, Axum server, Pirelli/weather/track pipeline, legacy redirects, OG runner
data/            generated/ overrides/ tracks/ reference/ schemas/ sources/
docs/            ARCHITECTURE, DATA-SOURCES, DATA-PIPELINE, DESIGN-SYSTEM, REDESIGN-GUIDE (history)
scripts/         render-pngs.mjs (Playwright Chromium PNG rasteriser invoked by tyres-cli og)
src/styles/      tokens, shell (site chrome), app, bench, season, circuit-info, weather, embed
src/assets/      Self-hosted IBM Plex Sans & Barlow Condensed .woff2 fonts
tests/e2e/       Playwright browser tests (desktop + mobile)
```

## Credits and licences

- Tyre and circuit data: Pirelli Motorsport press area (facts only, always linked).
- Circuit outlines: bacinger/f1-circuits, MIT — `data/tracks/LICENSE-f1-circuits.md`.
- Typefaces: IBM Plex Sans and Barlow Condensed, SIL Open Font Licence 1.1 — `src/assets/fonts/LICENSE-*-OFL.txt`.
- F1 Stories raster wordmarks, icons and default social image (`public/brand/`): the authentic F1 Stories brand kit.
- 3D car: “Low Poly-F1” by salasilma13, CC BY 4.0 (Sketchfab) — `public/models/LICENSE-f1car.txt`; the same model the F1 Stories ghostcar uses. Tyres are procedural (`src/three/tyre.ts`); `src/three/car.ts` is the fallback car.
