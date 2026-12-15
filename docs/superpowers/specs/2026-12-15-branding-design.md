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
- Fonts: sans-serif only. UI stays Apple's system font (SF Pro). The editor and terminal default to
  SF Mono via WebKit's `ui-monospace` (no font files added: the repo stays small).

## Palette (builder may tune for contrast)
- Orange `#F26B1D` (primary accent), deep orange `#C4501A` (button background, white text >= 4.5:1),
  red `#E5383B` (secondary accent, gradients' end), sky blue `#7CC8F0` (hints only).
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
