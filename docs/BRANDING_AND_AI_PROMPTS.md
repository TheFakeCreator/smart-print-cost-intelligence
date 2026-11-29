# Branding Kit & AI Image Generation Prompts

## 1. Visual Identity & Color System (Prepress Registration Palette)

Smart Print Cost Intelligence uses a **Prepress Registration & CMYK Metering** palette instead of generic SaaS gradients:

| Token | Hex | Role |
|---|---|---|
| Registration Black | `#0B0C10` | Primary app canvas, dark icon ground |
| Press Plate Dark | `#12141A` | Cards, panels, titlebar |
| Bond White | `#F6F7F9` | Primary typography, paper sheet highlights |
| Steel Slate | `#A1A8B8` | Secondary labels, metadata |
| Process Cyan | `#00B4D8` | Primary brand accent, active focus, C channel |
| Process Magenta | `#E11D74` | M channel, destructive actions, alert accents |
| Process Yellow | `#F59E0B` | Y channel, caution banners |
| Registration Emerald | `#10B981` | Best-value quote badge, live IPP status |

## 2. Typography & Icon Geometry (Unmistakable Silhouette)
- **UI Sans:** `Segoe UI Variable`, `Inter`, system sans-serif
- **Numeric / Cost Ledger:** `Cascadia Code`, `JetBrains Mono`, `Consolas` (`font-variant-numeric: tabular-nums`)
- **Brand Mark ("The Sliced Drop"):** Never use a generic printer box or folded paper sheet. The mark is an **asymmetrical ink droplet silhouette sliced cleanly at 45° by a precision metering gap** — recognizable in pure 1-bit black-and-white at 16px:
  - Upper-left blade of the drop: **Bond White (`#F6F7F9`)**
  - Lower-right wedge of the drop: **Process Cyan (`#00B4D8`)** with a **Process Magenta (`#E11D74`)** hairline accent along the cut
  - Ground: **Registration Black (`#0B0C10`)** squircle (`22%` radius)

## 3. Release Branding Checklist (What You Need Before Public Release)
1. `assets/icon.ico` (multi-size 16, 32, 48, 256px) — embed in `spci-desktop.exe` via `winres` in `build.rs`.
2. `assets/icon.icns` (512x512@2x) — for macOS `.app` bundle.
3. `assets/icon-512.png` — for Linux `.desktop` entry & README header.
4. `assets/tray-icon.ico` — crisp monochrome/cyan 16px & 32px icon for background mode.
5. `assets/hero-banner.png` (1280x640) — for GitHub README & release page.
6. `assets/og-card.png` (1200x630) — for social link previews.
7. Code Signing Certificate (optional for Windows SmartScreen trust).

---

## 4. AI Image Generation Prompts (Ready to Copy-Paste)

### Prompt 1 — App Icon (`1024x1024`, `.ico` / `.icns` / `.png`)
> **Prompt:** Iconic minimalist software app icon with an unmistakable bold silhouette, centered inside a deep matte registration black (#0B0C10) rounded-square squircle with a subtle beveled obsidian rim. The symbol is a sharp, heavy geometric ink-drop silhouette sliced cleanly in half by a bold 45-degree diagonal metering gap: the upper-left crescent is solid satin bond white (#F6F7F9), the lower-right wedge is solid process cyan (#00B4D8), and a razor-thin process magenta (#E11D74) accent sits along the inner cut edge. Inspired by Raycast, Linear, and Swiss prepress precision marks. High contrast, zero clutter, instantly recognizable even as a 16x16 monochrome silhouette.
>
> **Negative Prompt:** printer machine, folded paper, document icon, text, letters, numbers, rainbow gradient, glossy bubble, photorealistic, busy background, watermark.
> **Aspect Ratio:** `1:1`

### Prompt 2 — System Tray Icon (`512x512`, High-Contrast Silhouette)
> **Prompt:** Ultra-bold 2-piece geometric glyph for a Windows system tray icon: a clean solid bond white (#F6F7F9) ink-drop silhouette split diagonally at 45 degrees into two crisp shapes with a wide negative-space cut, with the smaller lower-right tip accented in process cyan (#00B4D8). Flat 2D vector, centered on solid #0B0C10 square background, zero gradients, zero shadows, pixel-crisp at 16px.
>
> **Negative Prompt:** printer, paper sheet, 3D, shading, text, tiny details, thin lines.
> **Aspect Ratio:** `1:1`

### Prompt 3 — GitHub README Hero Banner (`1600x800` / `16:9`)
> **Prompt:** Wide editorial technical product banner on a deep matte registration black (#0B0C10) background. On the left half, clean negative space for typography; on the right half, an isometric floating dark glassmorphic print-cost inspection plate (#12141A) showing a crisp white sheet wireframe being scanned by four thin parallel CMYK metering beams in cyan (#00B4D8), magenta (#E11D74), amber (#F59E0B), and white (#F6F7F9), with fine technical tick marks and registration crop marks at the corners. Precision Swiss engineering aesthetic, subtle radial cyan ambient glow behind the plate, zero text.
>
> **Negative Prompt:** text, gibberish letters, numbers, people, hands, cartoon, noisy texture, purple gradient.
> **Aspect Ratio:** `16:9` (or `2:1`)

### Prompt 4 — Windows Installer Sidebar Graphic (`164x314` / `1:2` vertical)
> **Prompt:** Vertical minimalist prepress graphic on deep matte black (#0B0C10) background, subtle vertical CMYK color registration strip along the left edge in cyan (#00B4D8), magenta (#E11D74), amber (#F59E0B), and emerald (#10B981), fading into clean geometric wireframe grid lines and corner crop marks. Sleek utilitarian software installer artwork, zero text, clean dark surfaces.
>
> **Negative Prompt:** text, logos, people, realistic office, bright white background, clutter.
> **Aspect Ratio:** `1:2`

### Prompt 5 — Social / OpenGraph Preview Card (`1200x630`)
> **Prompt:** Clean technical SaaS/desktop OpenGraph card background, matte charcoal-black (#0B0C10) canvas with subtle architectural grid lines, crisp prepress corner crop marks in #A1A8B8, and a minimal glowing emerald (#10B981) and cyan (#00B4D8) calibration waveform rising subtly on the right side. Plenty of clean dark negative space on the left for overlay title text. Zero embedded text.
>
> **Negative Prompt:** text, words, watermark, photographic objects, bright gradients.
> **Aspect Ratio:** `1.91:1` (or `16:9`)
