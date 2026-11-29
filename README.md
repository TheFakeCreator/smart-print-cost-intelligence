# Smart Print Cost Intelligence

![Smart Print Cost Intelligence](assets/hero-banner.png)

Local-first print job interceptor, CMYK ink coverage meter, and cost quotation desktop app.

Every time you print from Chrome, Word, Acrobat, or any desktop application to the **Smart Print** virtual IPP printer (`127.0.0.1:6310`), Smart Print captures the PDF, pops open the quotation window, renders per-page previews, measures Cyan/Magenta/Yellow/Black coverage via PDFium, compares prices across your configured printers and quality modes, and dispatches the approved job to your physical Windows printer via native GDI.

## Features

- **Local IPP Virtual Printer (`spci-ipp`)**: Captures `Print-Job` and `Get-Printer-Attributes` over IPP/1.1 on `127.0.0.1:6310` with zero cloud upload.
- **Per-Page CMYK Coverage (`spci-core`)**: Renders pages with PDFium, computes exact per-channel ink percentages and PNG thumbnails, and separates color vs B&W pages.
- **Configurable Cost Engine (`spci-core`)**:
  - Fixed costs: hardware depreciation, monthly maintenance budget, shop overhead, job handling.
  - Variable costs: per-cartridge CMYK ink/toner (anchored to ISO 5% yield), paper + wastage, regional electricity tariff (`kWh`), wear components.
  - Supports Margin and Markup pricing policies, tax rate, duplex sheet halving, Draft/Normal/High quality multipliers, and safe custom formula evaluation.
  - Regional electricity tariff presets (CSPDCL, MSEDCL, BSES/TPDDL, BESCOM, US Commercial) or manual rates.
- **Calibration & Rollback (`spci-store`)**: Adjust per-channel calibration factor $\alpha$ from observed cartridge consumption with one-click rollback in SQLite.
- **Native Windows GDI Dispatch (`spci-win`)**: Rasterizes and dispatches approved jobs directly to Windows print queues (`DEVMODEW` copies, duplex, B&W/color) and opens native driver properties dialogs.
- **Desktop App & Utilities (`spci-desktop`, `spci-server`)**:
  - Frameless custom-titlebar desktop app (`tao` + `wry` WebView2) with instant auto-popup on print capture and `--background` listener mode.
  - Direct PDF drag-and-drop / upload, queue search & filtering, clear finished/all queue, live copies/duplex recalculation, preview lightbox, and clipboard quote export.

## Workspace Architecture

| Crate | Purpose |
|---|---|
| `spci-core` | Domain models, PDFium CMYK analyzer, cost model, formula evaluator, tariff presets |
| `spci-store` | SQLite persistence, job state machine, calibration history & rollback |
| `spci-ipp` | IPP/1.1 codec and local Axum virtual printer listener |
| `spci-win` | Windows spooler enumeration, native GDI dispatcher, driver properties |
| `spci-server` | Unified REST API, SSE live events, PDF upload, embedded Web UI |
| `spci-cli` | Headless CLI (`serve`, `listen`, `printers`, `analyze`, `quote`, `forward`) |
| `spci-desktop` | Native frameless desktop wrapper (`tao` + `wry`) with `--background` auto-popup |

## Quick Start (Windows)

### Prerequisites
- Rust toolchain (`stable`, `x86_64-pc-windows-msvc`)
- Microsoft Edge WebView2 Runtime (built into Windows 10/11)
- `pdfium.dll` placed alongside the executable or in `PATH`

### Run Desktop App
```powershell
cargo run --release -p spci-desktop
```

### Register the Windows Virtual Printer
While `spci-desktop` (or `spci-cli -- listen`) is running on `127.0.0.1:6310`, run once in an elevated PowerShell:
```powershell
.\scripts\register_ipp_printer.ps1
```

### Build Installer Bundle
```powershell
.\scripts\package_windows.ps1
.\dist\SmartPrintCostIntelligence-win64\Setup.bat
```
The Setup Wizard lets you choose the install directory, enable/disable Windows login auto-startup (`--background` auto-popup), register the `Smart Print` virtual printer, and create Desktop/Start Menu shortcuts.

## Keyboard Shortcuts

- `Ctrl + K` or `/` — Focus queue search
- `↑` / `↓` — Navigate jobs in queue
- `Ctrl + ,` — Open Settings modal
- `Esc` — Close Settings modal or Preview lightbox

## Security & Privacy

- All PDFs, previews, and SQLite records stay locally on your machine (`%LOCALAPPDATA%\SmartPrintCostIntelligence`).
- Local HTTP server binds to `127.0.0.1` with `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, and strict offline `Content-Security-Policy`.
- Uploads validate `%PDF-` magic bytes and sanitize filenames; preview routes reject path traversal and non-`.png` paths.

## Verification

```powershell
cargo clippy --all-targets -- -D warnings
cargo test
```
