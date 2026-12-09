# Autosub — Logo Guidelines

## 1. The Logo
- **Idea**: Twin sweeping quotation marks (*Fast Quotes*) angled forward in sync like speed wings — uniting spoken words/subtitles and velocity in one compact mark.
- **Versions**:
  - Horizontal lockup (primary): [autosub-horizontal-color.svg](masters/autosub-horizontal-color.svg) · dark UI: [autosub-horizontal-on-dark.svg](masters/autosub-horizontal-on-dark.svg)
  - Stacked lockup: [autosub-stacked-color.svg](masters/autosub-stacked-color.svg)
  - Symbol only: [autosub-symbol-color.svg](masters/autosub-symbol-color.svg) · small-size cut (16–24 px): [autosub-symbol-small.svg](masters/autosub-symbol-small.svg) · reversed: [autosub-symbol-white.svg](masters/autosub-symbol-white.svg)
  - Wordmark only: [autosub-wordmark-color.svg](masters/autosub-wordmark-color.svg)
- **Delivery files**:
  - `masters/` — source-of-truth outlined SVGs (`svg_audit.py` 99–100/100, zero `<text>`, zero filters).
  - `exports/symbol/` — black, white, brand-mono, square avatar, app-icon tile, PNGs (512/1024 px), and full web/PWA icon set (`favicon.ico`, `favicon.svg`, `apple-touch-icon.png`, `icon-192.png`, `icon-512.png`, `maskable-512.png`, `site.webmanifest`, `head-snippet.html`).
  - `exports/horizontal/`, `exports/stacked/`, `exports/wordmark/` — black, white, and `#2454FF` mono SVG + high-res PNGs.
  - `presentation/` — interactive HTML presentation board (`autosub-presentation.html`) and exported slide PNGs (`slides/`).

## 2. Clear Space
Keep a clear zone of **1 × `d`** around the logo on all sides, where **`d`** is the diameter of one circular quote head in the symbol (or the cap height of `A` in wordmark-only uses). Never crowd text, UI borders, or other marks inside this zone.

## 3. Minimum Size
| Version | Screen | Print |
|---|---|---|
| Horizontal lockup | 96 px wide | 25 mm wide |
| Stacked lockup | 64 px wide | 18 mm wide |
| Symbol only | 16 px (use `autosub-symbol-small.svg` / `favicon.ico` below 24 px) | 6 mm |

## 4. Colour
| Name | HEX | RGB | CMYK | Pantone (approx.) | Role |
|---|---|---|---|---|---|
| **Electric Cobalt** | `#2454FF` | `36, 84, 255` | `86, 67, 0, 0` | `2728 C` | Primary brand mark & app-icon tile |
| **Carbon Ink** | `#111318` | `17, 19, 24` | `70, 65, 60, 85` | `Black 6 C` | Wordmark & dark-mode surface |
| **Cobalt Glow** | `#5E82FF` | `94, 130, 255` | — | — | Dark-UI symbol variant (screen only) |
| **Pure White** | `#FFFFFF` | `255, 255, 255` | `0, 0, 0, 0` | — | Reversed mark & light backgrounds |

- **Approved pairs**: Full colour on `#FFFFFF` or `#F4F6FB` · On-dark (`#5E82FF` + `#FFFFFF`) on `#111318` · White (`autosub-symbol-white.svg`) on `#2454FF` or `#111318` · Black (`*-black.svg`) on light/print surfaces.

## 5. Typography
- **Wordmark**: Custom-constructed geometric sans paths (outlined in SVG). **Never retype the wordmark** in a system font.
- **UI & Documentation**: `Inter` (Regular 400, SemiBold 600, Bold 700; SIL Open Font License) paired with `JetBrains Mono` (SIL OFL) for CLI flags, timestamps, and code. Web fallback: `system-ui, -apple-system, sans-serif`.

## 6. Don'ts
Don't stretch or squash · don't recolour outside the approved palette · don't rotate · don't add drop shadows, gradients, or outlines · don't rearrange or resize parts of a lockup · don't place on busy photos without a solid container · don't retype the wordmark.

## 7. Handover & Legal Notes
- All master SVGs pass `svg_audit.py` cleanly (outlined paths, no live `<text>`, no embedded rasters, no filters).
- **Trademark clearance**: Automated design tools cannot guarantee trademark clearance; run a formal trademark and reverse-image search in your target jurisdictions before commercial registration.
