# ADR-002: Open-Source Licensing & Modular Tech Stack

- **Status:** Accepted — **Apache-2.0** selected for NITRROSO (2026-11-29)
- **Date:** 2026-11-29
- **Context:** Smart Print Cost Intelligence System (NITRROSO)

---

## 1. Context & Problem

The project will be developed and maintained as an **open-source project under NITRROSO**. Because print rendering and ink-coverage libraries carry very different license obligations (ranging from permissive BSD/Apache-2.0 to strong copyleft GPL-3.0/AGPL-3.0), the license choice directly dictates which dependencies can be legally integrated.

## 2. Verified Dependency Licenses

| Component | Purpose | Verified License | Compatibility Note |
| :--- | :--- | :--- | :--- |
| **PDFium** (Google/Chromium) | PDF rasterization, page dimensions, preview thumbnails | **BSD 3-Clause / Apache 2.0** | Permissive; compatible with MIT, Apache-2.0, GPL-3.0, and AGPL-3.0. |
| **Ghostscript (`inkcov`)** | Pre-press CMYK ink coverage calculation & PS-to-PDF | **AGPL v3** (or commercial) | Strong copyleft; requires entire combined work to be AGPL v3 if linked/bundled. |
| **clawPDF** | Windows virtual PDF printer (reference / auto-save) | **AGPL v3** | Compatible only if project is AGPL v3. |
| **mfilemon** | Windows Multi-File Port Monitor | **GPL v3** | Copyleft; compatible with GPL v3 / AGPL v3, not MIT/Apache. |
| **Poppler** | PDF utilities (`pdftoppm`, `pdfinfo`) | **GPL v2 / GPL v3** | Copyleft. |

*Proprietary tools mentioned during discovery (`KDMsoft PrintPrice`, `InkCoverage.app`, `HP/OKI Print Accounting`) are excluded as code dependencies.*

## 3. Licensing Options for NITRROSO

- **Option L1 — Permissive (`Apache-2.0` or `MIT`):**
  - Use **PDFium** (BSD/Apache) for rendering + custom RGB-to-CMYK coverage estimator (with UCR/GCR calibration) + **Local IPP Virtual Printer** (no Ghostscript/mfilemon).
  - *Pros:* Maximum adoption, commercial/shop-friendly, clean academic & industry contribution model.
- **Option L2 — Copyleft (`AGPL-3.0`):**
  - Allows direct integration of **Ghostscript (`-sDEVICE=inkcov`)**, `mfilemon`, and `clawPDF` patterns.
  - *Cons:* Prevents proprietary forks; stricter obligations if anyone builds a hosted SaaS extension.

## 4. Modular Stack Decision (OS-Independent Core) — **Rust-First**

- **Status:** Accepted (2026-11-29)

Regardless of Option L1 vs L2, the system enforces a strict separation between the **OS-independent core** and **Windows-specific adapters**, implemented as a **Cargo Workspace in Rust**:

1. **`spci-core` (OS-Independent Core):** Rust library containing typed domain models (explicit units & currency), PDF analysis (`pdfium-render` + `image`), the Default Costing & Calibration Engine, sandboxed formula evaluator, and SQLite (`rusqlite`) persistence.
2. **`spci-ipp` (Virtual Printer Listener):** Local IPP (RFC 8011 / IPP Everywhere) HTTP server (`axum` / `hyper`) capturing incoming print jobs and IPP job attributes (`copies`, `sides`, `media`, `print-quality`).
3. **`spci-win` (Windows Print Adapter):** Native Win32 integration via the official `windows` crate (`winspool.drv` / `OpenPrinterW`, `StartDocPrinterW`, `GetJobW`, `SetJobW`, and PDF-to-printer dispatch).
4. **`spci-cli` & Future Tauri UI (`ui/`):** Phase 0 uses `spci-cli` for fast verification; Phase 3+ wraps `spci-core` directly inside **Tauri (React + TypeScript)** for a single-binary, zero-runtime desktop app.
