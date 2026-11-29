# Smart Print Cost Intelligence — Engineering Roadmap (NITRROSO)

**Architecture Style:** Hexagonal (Ports & Adapters) · **Principles:** SOLID, Typed Domain Units, Local-First Privacy, Zero-Runtime Single Binary

---

## Architectural Guardrails & Conventions
- **Dependency Inversion (DIP):** `spci-core` never depends on `spci-win`, `spci-ipp`, or `rusqlite` concrete types directly—ports are defined as traits (`JobRepository`, `PrinterCatalog`, `PrintDispatcher`, `PageAnalyzer`).
- **Single Responsibility (SRP) & Open/Closed (OCP):** Pricing policies (`Margin`, `Markup`), allocation drivers (`PerPage`, `PerJob`, `PerMinute`), and formula evaluators implement traits so new rules plug in without modifying existing cost formulas.
- **Idempotent State Machine:** `Captured -> Analysed -> Quoted -> Approved -> Dispatched -> Completed | Failed` prevents duplicate physical prints on retries.
- **Developer Experience (DX):** `cargo fmt --check`, `cargo clippy -- -D warnings`, unit + integration tests per crate, explicit error types (`thiserror`), and `tracing` structured logs.

---

## Milestone 1 — Domain Ports, SQLite Persistence & Calibration Store *(Next)*
- Define core repository & service traits in `spci-core::ports`.
- Create `spci-store` crate (`rusqlite` with embedded SQL migrations):
  - `printers`, `consumables`, `wear_components`, `shops`, `locations`
  - `print_jobs` (idempotent state transitions + retention cleanup)
  - `quotations` & `calibration_history` (with rollback support)
- Seed default profiles + CLI/API CRUD & calibration reconciliation commands.

## Milestone 2 — Sandboxed Formula Engine & Precedence Resolver
- Implement a 6-tier precedence resolver (`Global -> Location -> Shop -> Printer -> Consumable/Quality -> Per-Job`), returning provenance & override source per field.
- Build a safe, sandboxed mathematical expression evaluator (Level 2/3 custom rules) using a small recursive-descent AST parser—no `eval`, bounded recursion/operations.

## Milestone 3 — Native Windows GDI/Bitmap Dispatch & Driver Mapping
- Extend `spci-win` beyond RAW PDF submission: render PDFium pages directly to Windows GDI `HDC` (`CreateDCW`, `StartDocW`, `StretchDIBits`) so **every** Windows printer driver (Epson, Canon, HP, Brother, virtual drivers) works reliably.
- Map `JobTicket` (`copies`, `duplex`, `paper_size`, `color`) to `DEVMODEW` safely.

## Milestone 4 — Local Event Bus & Tauri Desktop UI (React + TypeScript)
- Real-time job capture notification (WebSocket/Tauri event from `spci-ipp` -> UI popup).
- Comparison view: page thumbnails, per-page CMYK coverage, compatible printer+quality matrix, confidence badges, and 1-click **"Approve & Print"**.
- Shopkeeper settings: printer profiles, electricity tariffs, calibration reconciliation modal.

## Milestone 5 — Hardening, Packaging & Empirical Paper Validation
- Retention policy auto-cleanup for temp PDFs/PNGs.
- Offline/error recovery & duplicate-print prevention tests.
- Real print-shop pilot & empirical calibration dataset for the NITRROSO research paper.
