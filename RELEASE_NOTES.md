# Release Notes — v0.1.0

## Highlights
- **Instant Auto-Popup Print Interception**: Printing to `Smart Print` (`ipp://127.0.0.1:6310/ipp/print`) immediately brings up the desktop window before PDF rasterization completes, then streams live previews and quotes via SSE.
- **Full CMYK & Cost Engine**: Per-page Cyan/Magenta/Yellow/Black coverage metering via PDFium, per-cartridge cost attribution, regional electricity tariff presets, Margin/Markup pricing, and calibration with rollback.
- **Clean Frameless Desktop UI**: Prepress-inspired dark UI (`#0B0C10` / `#00B4D8` / `#10B981`) with collapsible cost breakdowns, collapsible per-page CMYK bars, direct PDF drag-and-drop, queue search/filter/clear, live copies/duplex recalculation, and preview lightbox.
- **Windows Interactive Setup Wizard**: `Setup.bat` (`SmartPrintSetup.ps1`) lets users pick install location, toggle Windows login auto-startup (`--background`), register the IPP virtual printer, and manage shortcuts + Add/Remove Programs uninstallation.
- **Security Hardening**: Offline CSP, `X-Frame-Options: DENY`, `nosniff`, `%PDF-` upload validation, filename sanitization, preview path-traversal guards, and panic-free API handlers.

## Verification
- `cargo clippy --all-targets -- -D warnings`: 0 warnings
- `cargo test`: 19/19 passed (`spci-core` 11, `spci-ipp` 2, `spci-server` 2, `spci-store` 4)
- Windows x64 release binaries (`spci-desktop.exe`, `spci-cli.exe`) built and packaged into `dist/SmartPrintCostIntelligence-win64/`.
- Cross-platform GitHub Actions workflow configured in `.github/workflows/release.yml` for Windows x64, macOS (`arm64` + `x64`), and Linux x64.

## Runtime Requirements
- Place `pdfium.dll` (Windows) / `libpdfium` (macOS/Linux) alongside the executable or on `PATH`.
- Windows 10/11 requires Microsoft Edge WebView2 Runtime (preinstalled on modern Windows).
