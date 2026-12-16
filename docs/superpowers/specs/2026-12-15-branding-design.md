# Branding refresh: "Take control" (design, approved by the owner 2026-12-15)

## Intent
Tenacity should stop looking like stock VS Code. Orange and red are the brand colours; sky blue appears
only as a rare highlight; gradients only for a few special effects. Slogan: **Take control**.

## Decided by the owner
- Option A: **accents only**. Backgrounds stay neutral grey (dark and light themes); orange/red replace
  the blue accent family (buttons, focus, badges, links, cursor, selection accents, progress).
- Sky blue is never a main colour: only small hints, never buttons, focus or backgrounds.
- Gradients (orange -> red, optional thin sky-blue edge) only for effects: the Welcome page title and
  the workbench progress bar. Nowhere else.
- Slogan "Take control" replaces "Editing evolved" (Welcome page subtitle) and appears in the About dialog.
- **The logo / app icon does not change** (`src-tauri/icons/`, any logo SVG).
- Fonts (owner decision 2026-12-16): the editor/terminal font is unchanged from upstream (Menlo on
  macOS). JetBrains Mono (OFL, Regular + Bold WOFF2, family `Tenacity Brand`) is used for branding
  text only: the Welcome title, "Take control" subtitle and section headings. Everyday UI keeps the
  system font (SF Pro).

## Palette (builder may tune for contrast)
- Official palette (2026-12-16: owner supplied the palette image; values read from it): S1 `#C46535`, S2 `#CB6F44`,
  S3 `#D28058`, S4 `#D79070`, S5 `#DB9F84`. Gradients run S1 to S5.
- 2026-12-16: all UI icons orange (`icon.foreground`, activity bar; file-type icons and status bar text unchanged).
- Dark theme: accent S2 (4.89:1 on `#191A1B`), links S4, link-active S5. Button/badge/status background `#B45D31`
  (S1 hue, darker: white on S1 is only 3.99:1; this is 4.61:1), hover `#9C512A`.
- Light theme: accent, links and buttons `#A8572D` (S1 hue, darker for 4.5:1 on light greys), hover `#944D28`.
  Dark errors `#F14C4C` so they stay distinct from the accent.
- 2026-12-16: owner asked for muted pastel/terracotta orange (the old `#F26B1D` family was too bright).
- Every text/background pair meets WCAG AA (4.5:1 text, 3:1 UI outlines). Errors stay red,
  warnings stay distinct from the accent; diff/git colours keep their meaning.

## Approaches considered
- Accents only (picked): readable for long sessions, smallest change.
- Warm-tinted backgrounds: stronger identity, harder on the eyes (rejected by the owner).
- New separate theme files: more code; instead edit the default `2026-dark.json` / `2026-light.json`
  in place and keep their theme ids, so existing settings keep working.

## Left to the builder
Exact shades per key (within the palette and contrast rules), which one or two places get sky-blue hints,
and the user-visible branding sweep (strings still saying VS Code / Code - OSS / Microsoft where the
product is meant; not license text, theme ids or extension-author schema text, see CLAUDE.md).
