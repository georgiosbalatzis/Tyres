# Data sources and licensing

TYRES is an independent, unofficial reference built for [F1 Stories](https://f1-stories.gr/). Every external source is attributed in the UI and checked only at build/update time.

## Sources

| Data | Source | How it is used |
|---|---|---|
| Tyre compounds, 1–5 demands, min pressures, camber limits, preview links | [Pirelli Pressroom](https://press.pirelli.com/) (`sitemap.xml` + English F1 preview articles) | Discovered politely via `tyres-cli data-update` on 2027 pre-weekend dates; graphic-only numbers are transcribed manually into `data/overrides/`. Every race page links back to the original Pirelli article. |
| Session schedules | [Jolpica F1 API](https://api.jolpica.ca/ergast/f1/) | Refreshed by `tyres-cli weekend-update` into `data/weekends/{id}.json`. |
| Weekend weather forecasts | [Open-Meteo](https://open-meteo.com/) | Refreshed by `tyres-cli weekend-update` using circuit coordinates in `data/reference/weekend-venues.json`. |
| 2D circuit outlines | [`bacinger/f1-circuits`](https://github.com/bacinger/f1-circuits) | Normalised GeoJSON stored in `data/tracks/*.json`. Licence preserved in [`data/tracks/LICENSE-f1-circuits.md`](../data/tracks/LICENSE-f1-circuits.md). |
| 3D car model | Sketchfab / CC-BY asset | Single `public/models/f1car.glb`. Attribution and licence in [`public/models/LICENSE-f1car.txt`](../public/models/LICENSE-f1car.txt) and in the page colophon. |
| Country flags | Flag SVG icons (`public/images/flags/`) | Licence in [`public/images/flags/LICENSE`](../public/images/flags/LICENSE). |
| Typography | IBM Plex Sans & Barlow Condensed (`src/assets/fonts/`) | Self-hosted WOFF2 subsets. SIL OFL licences in `src/assets/fonts/`. |
| Site chrome & sponsor assets | [f1-stories.gr](https://f1-stories.gr/) (`public/brand/`, `public/images/sponsors/`, `public/f1stories-social.svg`) | Checked against the main site with `npm run site:check`. |

## Data honesty rules

- **Never fabricate values**: if Pirelli omits a metric (e.g. a camber limit or demand rating), the field remains `null` in JSON and displays as `"Δεν δόθηκε"` (`"Not provided"` in English embeds).
- **Status honesty**: every race displays its `validation.status` (`Επαληθευμένα`, `Μεταγραφή, προς έλεγχο`, `Χρειάζεται έλεγχο`, or `Δοκιμαστικά δεδομένα`) in the signal band and embed metadata.
- **Derived metrics**: values computed by `tyres-core::domain::derived_metrics` (overall stress, thermal vs mechanical balance, front/rear axle bias) are always marked as derived, never presented as official Pirelli ratings.
- **Source links**: `npm run data:check-sources` verifies that stored Pirelli URLs still resolve.
