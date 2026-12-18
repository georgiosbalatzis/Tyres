# Design system

TYRES is the fourth product in the **F1 Stories Race Desk** (`THE GRID · TELEMETRY · GHOST CAR · TYRES`) and shares the visual tokens, masthead, hero, signal band, sponsor strip, and colophon of [f1-stories.gr](https://f1-stories.gr/).

## Visual tokens (`src/styles/tokens.css`)

- **Palette**: warm paper (`#f2eee4` / `#e9e3d6`), ink (`#20251f`), and signal red (`#ed4c32`; readable text accent `#a82e1c` on light, `#ff775f` on dark).
- **Dark theme**: charcoal surfaces (`#1b1a19` / `#242321` / `#2e2c29`) with warm parchment text (`#eee8db`).
- **Always-dark 3D bench**: `.canvas-host` applies the dark token block in both light and dark themes so the studio lighting and tyre sidewall rings keep consistent contrast.
- **Pirelli compound colours**: C1–C6 and race-label colours (Hard white, Medium yellow, Soft red) use dedicated compound tokens with explicit foreground contrast on light and dark surfaces.

## Typography

- **Body & UI**: `IBM Plex Sans` (Latin, Latin-Ext, Greek) with metric-matched `IBM Plex Sans Fallback`, `font-variant-numeric: tabular-nums` globally.
- **Display & headings**: `Barlow Condensed` 700 (uppercase condensed display for `TYRES.`, circuit names, and panel titles).
- Critical WOFF2 fonts are preloaded in `<head>` by `crates/tyres-cli/src/ssg.rs`.

## Theme contract (`public/theme.js`)

- Shared `localStorage` key: `f1stories-theme` (`"light"` or `"dark"`).
- Resolution order: stored choice → OS `prefers-color-scheme` → `"dark"` default.
- Only clicking the theme toggle writes to `localStorage` (legacy `"theme"` key is migrated once if present).
- Blocking script in `<head>` sets `document.documentElement.dataset.theme`, swaps `[data-brand-icon]` favicon, and updates `<meta name="theme-color">` before first paint.

## Shell and layout

- **Masthead (`src/styles/shell.css`)**: fixed top bar with the F1 Stories wordmark, seven main-site links (`Δεδομένα` marked current; Race Desk products never appear in the global nav), next-race countdown, theme toggle, and mobile popover menu (`< 992px`).
- **Race Desk hero & signal band**: kicker `F1 STORIES / RACE DESK`, same-tab four-product switcher (`THE GRID`, `TELEMETRY`, `GHOST CAR`, `TYRES`), single `<h1>` (`TYRES.`), race identity, and a charcoal signal band carrying the race validation status.
- **Product body (`src/styles/app.css`, `bench.css`, `season.css`, `circuit-info.css`, `weather.css`)**:
  - Scope row: season select, Grand Prix select, prev/next stepper, embed dialog button.
  - Stage + sidebar: view tabs (`Μονοθέσιο`, `Ελαστικά`, `Σεζόν`), interactive 3D `wgpu` canvas (or SVG fallback), compound chips, demand bars, and setup limits.
  - Lower panels: derived indicators, circuit map & history, weekend schedule & weather forecast, season compound strip, and archive links.
- **Footer**: partner/sponsor strip (`ΜΑΖΙ ΣΤΗΝ ΕΚΚΙΝΗΣΗ`) and charcoal colophon with links, credits, social sprite (`public/f1stories-social.svg`), and legal links.

## Embeds (`src/styles/embed.css`)

- Fixed-height, non-wrapping rows so iframes keep deterministic heights from `300px` to `968px`.
- Static embeds run zero JavaScript; dark mode is activated via CSS `:target` on `#dark` (`.e-root:target`).
- `embed-3d.html` uses the same token stylesheet plus the minimal `embed3d` WASM module.

## Language and accessibility

- Main site copy lives in `crates/tyres-core/src/ui/strings.rs` in Greek (`lang="el"`), keeping F1 terms, compound codes (`C1`–`C6`), and technical units in English. Embeds support both `el` and `en`.
- WCAG targets: `>= 4.5:1` text contrast, `>= 3:1` control borders (`--c-control`), `>= 44px` interactive targets in the Race Desk switcher and `52px` rows in the mobile nav popover, skip link (`#main`), live announcer (`#announcer`), and `prefers-reduced-motion` support across CSS and the 3D viewer.
