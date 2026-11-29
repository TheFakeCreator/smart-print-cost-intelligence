# ADR-001: OS-Level Print Interception & Forwarding Architecture

- **Status:** Proposed (Pending Phase 0 Validation)
- **Date:** 2026-11-29
- **Context:** Smart Print Cost Intelligence System (NITRROSO)

---

## 1. Context & Problem

The system must capture print jobs from arbitrary Windows applications (Word, Excel, PowerPoint, browsers, PDF readers, image editors) **without** writing per-application parsers, analyse rendered output in a format-independent representation, compare costs across multiple physical printers and settings, and dispatch the approved job to the selected physical printer's existing vendor driver.

## 2. Options Considered

### Option A: Native Physical Queue Interception (Spooler Hooking)
Pause existing physical printer queues (`SetJob` / `PausePrinter` via Winspool), read `.SPL` / `.SHD` files from `%systemroot%\System32\spool\PRINTERS`, analyse, and resume or re-route.
- **Rejected because:**
  1. Physical queues frequently receive **RAW Page Description Languages (PDLs)** (vendor-specific PCL6, ESC/P, UFR II, or host-based GDI) rather than portable EMF/XPS.
  2. A RAW stream rendered for Printer A (e.g., Epson Inkjet) **cannot** be reliably parsed for coverage or re-targeted to Printer B (e.g., HP LaserJet).
  3. Hooking `spoolsv.exe` queues introduces race conditions, permission issues, and risk of stalling shop print queues.

### Option B: Virtual Printer Architecture (Intermediary Queue) — **SELECTED**
Expose a dedicated virtual printer (`Smart Print`) to the OS. Applications print to `Smart Print`, which captures a **normalized, printer-independent representation** (PDF/XPS), runs analysis and cost comparison, and dispatches the approved job to the selected physical printer's native driver.

Two implementation paths exist within Option B:
1. **Path B1 (Short-term PoC / Legacy-compatible):** Windows inbox PostScript/XPS driver routed through a user-mode Port Monitor (e.g., `mfilemon` or custom local port) into a normalized PDF.
   - *Note:* Built-in `Microsoft Print to PDF` is **excluded** because it does not natively support silent programmatic auto-save/folder redirection without triggering a user Save dialog.
2. **Path B2 (Primary / Future-proof Architecture):** **Local IPP (Internet Printing Protocol) Virtual Printer** listening on `localhost` (IPP Everywhere / PDF-over-IPP).
   - *Advantage:* Windows 10/11 natively supports driverless IPP class printers without requiring custom kernel/v4 driver signing (EV/WHQL).
   - *Advantage:* Survives **Windows Protected Print Mode (WPP)** on Windows 11, which blocks third-party v3/v4 virtual printer drivers.
   - *Advantage:* Directly portable to **Linux/CUPS** and **macOS** in future phases.

## 3. Decision

Adopt **Option B (Virtual Printer Architecture)**, targeting **Path B2 (Local IPP Virtual Printer)** as the primary architecture documented in the paper, with **Path B1 (Inbox Driver + Port Monitor)** available as a fallback during Phase 0 if IPP attribute/job-ticket mapping needs incremental validation.

## 4. Consequences & Mitigations

- **Setting Fidelity Risk:** User-selected settings on the virtual printer (copies, duplex, paper size, orientation) must be extracted from IPP attributes / `PrintTicket` and mapped to the target physical printer's `DEVMODE` / `PrintTicket` at dispatch time.
- **Idempotent Dispatch:** Job lifecycle must follow an explicit state machine (`CAPTURED -> ANALYSED -> QUOTED -> APPROVED -> DISPATCHED -> COMPLETED | FAILED`) to prevent duplicate prints on retries or offline-printer recovery.
- **Driver Preservation:** Existing vendor drivers for physical printers remain untouched; our middleware sits strictly upstream of physical dispatch.
