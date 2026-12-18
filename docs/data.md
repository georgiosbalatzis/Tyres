# Data pipeline and sources

Race data is stored as committed JSON under `data/`. Nothing is fetched from third-party APIs in the browser.

## How records are built

`npm run data:build` merges `data/generated/{season}/{id}.json` with `data/overrides/{season}/{id}.json`, validates cross-field rules and writes the published bundle to `public/data/`. Overrides win key-by-key, arrays replace as a whole, and an explicit `null` clears a value. Records marked `verified`, `transcribed` or `needs-review` are published; `fixture` records are omitted from production builds.

`f1StoriesPage` checks specific git blob SHAs under `data/overrides/` in its Race Desk tests, so avoid reformatting unrelated override files.

## Pirelli updates

`.github/workflows/update-pirelli.yml` runs `tyres-cli data-update` at `09:00 UTC` on the day before each 3-day weekend's first session on the 2027 F1 calendar (Wednesday for Las Vegas, Thursday for every other round; gated to 2027, plus manual `workflow_dispatch`).

The updater reads `https://press.pirelli.com/sitemap.xml`, skips URLs already classified in `data/sources/pirelli-index.json`, caches conditional GETs (`ETag` / `Last-Modified`) in `.cache/pirelli` and waits 5 seconds between requests. Values Pirelli publishes only inside the preview graphic stay `null` until transcribed into `data/overrides/`.

To transcribe a preview:

1. Check `npm run data:review` or the open `data-review` issue.
2. Add the verified graphic values (compounds, 1–5 demands, minimum pressures, camber limits) to `data/overrides/{season}/{id}.json`, leaving omitted fields `null`.
3. Set `validation.status` to `"verified"` and run `npm run data:verify && npm run data:build && npm test`.

## Schedules, weather and tracks

`npm run weekend:update` refreshes upcoming and active rounds in `data/weekends/{id}.json` using session times from Jolpica and hourly forecasts from Open-Meteo (with circuit coordinates in `data/reference/weekend-venues.json`).

`cargo run --release -p tyres-cli -- track-import <id> <geojson>` imports and normalises a circuit outline from [`bacinger/f1-circuits`](https://github.com/bacinger/f1-circuits) into `data/tracks/`.

## Sources and attribution

| Data | Source | Notes |
|---|---|---|
| Tyre compounds, demands, pressures, camber | [Pirelli Pressroom](https://press.pirelli.com/) | Linked from every race page; missing figures display as `"Δεν δόθηκε"` (`"Not provided"` in English embeds). |
| Session schedules | [Jolpica F1 API](https://api.jolpica.ca/ergast/f1/) | Refreshed into `data/weekends/`. |
| Weather forecasts | [Open-Meteo](https://open-meteo.com/) | Refreshed into `data/weekends/`. |
| Circuit outlines | [`bacinger/f1-circuits`](https://github.com/bacinger/f1-circuits) | Licence in [`data/tracks/LICENSE-f1-circuits.md`](../data/tracks/LICENSE-f1-circuits.md). |
| 3D car model | `public/models/f1car.glb` | CC-BY attribution in [`public/models/LICENSE-f1car.txt`](../public/models/LICENSE-f1car.txt) and the page colophon. |
| Flags & fonts | `public/images/flags/`, `src/assets/fonts/` | Licences stored alongside each asset directory. |

Derived indicators computed by `tyres-core` (overall stress, thermal vs mechanical bias, front/rear axle balance) are always labelled as derived in the UI.
