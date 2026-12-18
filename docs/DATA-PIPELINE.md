# Data pipeline

All race data lives in `data/` as committed JSON files. No external API is called from the browser.

## Layering and merge rule

```text
data/generated/{season}/{id}.json   ← written by automation (tyres-cli data-update)
data/overrides/{season}/{id}.json   ← edited by humans (never touched by automation)
data/reference/*.json               ← circuits, history, weekend venues
data/tracks/{trackId}.json          ← normalised 2D circuit outlines
data/weekends/{id}.json             ← session schedules + Open-Meteo forecasts
                 │
                 ▼  npm run data:build
public/data/
  manifest.json
  races/{id}.json
  tracks/{trackId}.json
  weekends/{id}.json
```

During `data:build`, each record starts from `data/generated/` (if present) and deep-merges `data/overrides/` on top (`merge.rs`). Arrays replace as a whole; explicit `null` clears a value. Records with `validation.status` in `verified`, `transcribed`, or `needs-review` are published; `fixture` records are excluded from production builds unless requested.

> **Override pin integrity:** `f1StoriesPage` verifies specific git blob SHAs under `data/overrides/` in its Race Desk tests. Do not reformat or rewrite unrelated override files.

## Automated Pirelli discovery

`.github/workflows/update-pirelli.yml` runs `tyres-cli data-update`:

- **Schedule**: `09:00 UTC` on the 24 exact dates of the **2027 F1 calendar** — one day before each 3-day race weekend's first session (Wednesday for Las Vegas, Thursday for all other rounds). A gate job skips scheduled runs outside 2027.
- **Manual run**: `workflow_dispatch` accepts optional `since` (`YYYY-MM-DD`) and `max` (article cap).
- **Politeness & caching**: reads `https://press.pirelli.com/sitemap.xml`, skips URLs already classified in `data/sources/pirelli-index.json`, caches conditional GETs (`ETag` / `Last-Modified`) in `.cache/pirelli`, waits 5 seconds between requests, and sends a clear `User-Agent`.
- **What automation extracts**: season, round, event code, article metadata, preview graphic URL, compound trio (when unambiguous), and circuit length/laps when present in text. Anything published only inside Pirelli's preview graphic stays `null` and `validation.status` is set to `"needs-review"`.
- **PR & review loop**: when new or changed generated records appear, the workflow also runs `weekend-update`, validates with `data-build` and `cargo test --workspace`, pushes to branch `data/pirelli-update`, triggers `ci.yml`, auto-merges on green, and posts any unverified records (`review-report.md`) to the `data-review` GitHub issue.

## Transcribing a new race preview

1. Run `npm run data:review` (or read the `data-review` issue) to find races awaiting verification.
2. Open the Pirelli preview article and graphic linked in `data/generated/{season}/{id}.json`.
3. Create or update `data/overrides/{season}/{id}.json` with the exact graphic values (compounds, 1–5 demand ratings, minimum starting pressures in psi, camber limits in degrees, and track notes). Leave anything omitted by Pirelli as `null`.
4. Set `validation.status` to `"verified"`, record `verifiedAt`, and run:
   ```bash
   npm run data:verify
   npm run data:build
   npm test
   ```

## Weekend schedules and weather

`npm run weekend:update` (`tyres-cli weekend-update`) refreshes `data/weekends/{id}.json` for upcoming and active rounds:

- Session times come from the Jolpica F1 API (`api.jolpica.ca/ergast/f1/`).
- Hourly forecasts (temperature, rain probability, precipitation, wind) come from Open-Meteo using coordinates in `data/reference/weekend-venues.json`.
- Completed weekends are kept as-is unless refreshed manually.

## Track outlines

`npm run track:import -- <id> <source-file>` imports a GeoJSON circuit from [`bacinger/f1-circuits`](https://github.com/bacinger/f1-circuits), normalises it into `data/tracks/{trackId}.json`, and attaches circuit metadata.
