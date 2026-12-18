# Design tokens and shell

TYRES is the fourth product in the F1 Stories Race Desk (`THE GRID · TELEMETRY · GHOST CAR · TYRES`) and shares the palette, typography, masthead, signal band, sponsor strip and colophon of [f1-stories.gr](https://f1-stories.gr/).

## Tokens and typography

`src/styles/tokens.css` defines the shared paper (`#f2eee4` / `#e9e3d6`), ink (`#20251f`), charcoal (`#1b1a19` / `#242321` / `#2e2c29`) and signal red (`#ed4c32`; accessible text accent `#a82e1c` on light, `#ff775f` on dark) palette, plus Pirelli compound and 1–5 demand heat colours.

Body copy uses self-hosted `IBM Plex Sans` (Latin, Latin-Ext, Greek) with `tabular-nums` and a width-matched fallback; display headings use `Barlow Condensed` 700.

## Theme

`public/theme.js` runs blocking in `<head>` and resolves `data-theme` in the same order as the rest of F1 Stories: stored `f1stories-theme`, then `prefers-color-scheme`, then dark. Only pressing the theme toggle writes to `localStorage`.

The 3D bench (`.canvas-host`) stays dark in both themes so studio lighting and tyre sidewall rings hold contrast. Static article embeds run no JavaScript and switch to dark mode via `.e-root:target` when opened with `#dark`.

## Shell, embeds and copy

`src/styles/shell.css` implements the fixed masthead (seven main-site links with `Δεδομένα` active; Race Desk products stay out of the global nav), the Race Desk switcher, the countdown, the sponsor strip and the charcoal colophon.

`src/styles/embed.css` keeps every static embed row to a single non-wrapping line so copied iframe heights hold across `300px–968px`.

Main page copy (`crates/tyres-core/src/ui/strings.rs`) is Greek (`lang="el"`), keeping F1 terms, compound codes and units in English. Embeds ship in both `el` and `en`.
