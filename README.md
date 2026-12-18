# TYRES

[TYRES](https://f1-stories.gr/tyres/) turns Pirelli's Formula 1 race-weekend previews into an interactive reference: compound selections, circuit demand ratings, minimum starting pressures, camber limits, track layouts and weekend weather forecasts.

[![TYRES showing the Abu Dhabi Grand Prix compounds, 3D car view and circuit demands](docs/screenshots/tyres.jpg)](https://f1-stories.gr/tyres/)

Each race has its own static page, so links such as [the 2026 Monza preview](https://f1-stories.gr/tyres/2026/monza/) work without JavaScript and keep their compounds, view mode and selected demand in the address. Unofficial project for [F1 Stories](https://f1-stories.gr/); every race page links back to the original Pirelli pressroom release, and missing values stay `"Δεν δόθηκε"` rather than being guessed.

## Run locally

Needs Rust stable (`wasm32-unknown-unknown`, `rustfmt`, `clippy`), [`wasm-pack`](https://rustwasm.github.io/wasm-pack/installer/) and Node.js 24.

```sh
npm ci
npm run dev
```

`npm run check` runs formatting, Clippy, Rust tests and a release build into `dist/`. `npm run test:e2e` runs the Playwright browser suite against `dist/` on desktop and mobile viewports.

## Publishing

f1-stories.gr builds TYRES from a pinned commit of this repository with `npm run build:f1stories`, which serves it from `/tyres/`. To release a change, merge it here, then update the `tyres` entry in the F1 Stories [`config/ecosystem-sources.json`](https://github.com/georgiosbalatzis/f1StoriesPage/blob/main/config/ecosystem-sources.json).

The old github.io address only forwards readers. [`pages-mode.json`](pages-mode.json) is set to `legacy-redirects`, so GitHub Pages publishes redirect pages that send each old URL to the matching page on f1-stories.gr. Setting the mode back to `app` publishes the standalone app there again.

`.github/workflows/update-pirelli.yml` checks Pirelli's pressroom sitemap once at `09:00 UTC` on the day before each 3-day weekend's first session on the 2027 calendar. Automation only writes to `data/generated/`; `data/overrides/` stays human-edited.

## Embedding

Every race builds script-free panel pages and 2× PNGs in Greek (`el`) and English (`en`), plus an interactive 3D panel (`3d`). Append `#dark` to any static embed URL to switch it to the dark theme.

```html
<iframe
  src="https://f1-stories.gr/tyres/embed/el/2026/yas-marina/summary/"
  title="TYRES — Abu Dhabi Grand Prix"
  loading="lazy"
  style="width:100%;height:320px;border:0;"
></iframe>
```

Static PNGs live at `/tyres/img/{el|en}/{season}/{slug}/{panel}.png`. Use the **Ενσωμάτωση** button on any race page to copy a ready-made iframe or image snippet.

## More

- [Architecture](docs/architecture.md)
- [Data pipeline and sources](docs/data.md)
- [Design tokens and shell](docs/design.md)
