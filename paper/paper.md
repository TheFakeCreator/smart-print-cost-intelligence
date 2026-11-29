# Smart Print Cost Intelligence: A Local-First, Printer-Independent OS-Level Print Middleware with Calibrated Costing

**Authors:** *To Be Finalized*  
**Organization:** NITRROSO (National Institute of Technology Raipur Open Source)  
**Status:** Working Paper Draft (v0.1 — Architecture & Mathematical Model)

---

## Abstract

Local photocopy and commercial print shops routinely charge flat per-page rates that fail to reflect actual resource consumption across heterogeneous documents, printer technologies, quality modes, and regional utility tariffs. Existing print-cost tools either operate exclusively on manually uploaded PDF files or rely on proprietary vendor accounting suites tied to specific hardware ecosystems. We present the architecture and mathematical costing model of **Smart Print Cost Intelligence**, a local-first, open-source, printer-independent operating system (OS) print middleware. Rather than parsing proprietary application formats, the system intercepts rendered print jobs at an OS-level virtual print boundary, normalizes job payloads into an inspectable intermediate representation, evaluates multi-printer and multi-setting quotations using a configurable, provenance-tracked cost model, and dispatches the user-approved job to the selected physical printer's native vendor driver. We analyse Windows print pipeline constraints—including legacy GDI/EMF paths, the XPS Print Filter Pipeline, and **Windows Protected Print Mode (WPP)**—and justify a **Local IPP (Internet Printing Protocol) Virtual Printer** design over fragile physical-queue spooler hooking. Finally, we formalize a modular default costing and periodic calibration model that separates fixed overhead allocation from variable consumable, paper, energy, and wear costs while tracking parameter provenance and estimation uncertainty.

**Keywords:** Print Middleware, OS Print Pipeline, IPP Virtual Printer, Ink Coverage Estimation, Cost Accounting, Calibration, Open-Source Software.

---

## 1. Introduction

Small and medium print shops operate heterogeneous fleets—combining monochrome laser printers, colour inkjet tank systems, and multifunction devices—each with distinct cartridge yields, maintenance intervals, paper media costs, and power profiles. Despite this heterogeneity, flat per-page pricing remains standard practice: a sparse text page and a full-bleed photographic page are often billed identically, causing systematic undercharging on high-coverage colour jobs and overcharging on light text jobs.

A naive software solution—building a standalone PDF cost calculator—breaks down in real print-shop workflows where customers submit Microsoft Word, Excel, PowerPoint, web pages, images, and design files. Asking shopkeepers to manually export every document to PDF before quoting introduces friction and alters layout fidelity.

This paper introduces **Smart Print Cost Intelligence**, a local-first print middleware designed to:
1. Intercept print jobs from *any* OS-supported application through a unified virtual print workflow.
2. Analyse rendered page geometry, colour channels, and pixel coverage in a format-independent manner.
3. Estimate and compare job-specific costs across all compatible physical printers and quality/media configurations before physical printing begins.
4. Dispatch the approved job to the selected physical printer's existing vendor driver without replacing vendor drivers.
5. Reconcile estimated vs. actual consumable usage over time through a calibration loop.

---

## 2. System Requirements & Design Principles

1. **Application Independence:** Analyse the OS-rendered print representation rather than building parsers for proprietary file formats (`.docx`, `.xlsx`, `.psd`, etc.).
2. **Printer Independence:** Preserve existing vendor drivers; compare heterogeneous printers (e.g., monochrome laser vs. CMYK inkjet) side-by-side before dispatch.
3. **No Naive Coverage Equivalence:** Visual pixel coverage is *not* a universal physical ink/toner volume measurement. Consumption depends on halftoning, under-colour removal (UCR/GCR), quality mode, media absorbency, and cleaning cycles. Estimates must expose confidence levels and parameter provenance.
4. **No Double Counting:** Fixed overhead (depreciation, shop rent, fixed maintenance) and variable costs (per-page wear, active energy, consumables) must be strictly partitioned.
5. **Local-First Privacy:** Print jobs frequently contain sensitive personal, academic, or legal documents; all rendering, analysis, and storage must execute locally without cloud uploads.
6. **OS-Independent Core:** Pricing, calibration, and comparison logic must be decoupled from Windows-specific spooler/driver adapters to enable future Linux/CUPS and macOS support.

---

## 3. OS-Level Print Interception Analysis (Windows)

### 3.1 Windows Print Subsystem Constraints

In Windows, applications emit print output through GDI (producing Enhanced Metafile, **EMF**, or RAW streams) or the XPS Print API (producing **XPS** packages). The Print Spooler (`spoolsv.exe`) persists jobs as paired `.SPL` (payload) and `.SHD` (metadata) files under `%systemroot%\System32\spool\PRINTERS`, and v4 drivers process XPS streams inside the sandboxed **Print Filter Pipeline** (`printfilterpipelinesvc.exe`).

Crucially, modern Windows 11 introduces **Windows Protected Print Mode (WPP)**, which blocks third-party v3 and v4 printer drivers (including custom virtual printers and PC-Fax drivers) in favour of inbox **IPP Class Drivers** and **Print Support Apps (PSAs)**, while shifting XPS rendering from `SYSTEM` to per-user contexts.

### 3.2 Virtual Printer vs. Native Physical-Queue Interception

We evaluated two candidate interception strategies:

- **Native Physical-Queue Hooking (`SetJob` / `PausePrinter` / `.SPL` inspection):** Intercepting jobs already targeted at a physical printer fails because vendor drivers frequently emit **opaque RAW Page Description Languages (PDLs)** (PCL6, ESC/P, UFR II, or host-based GDI) into the `.SPL` file. A RAW stream generated for Printer A cannot be reliably parsed for CMYK coverage, nor can it be re-targeted to Printer B from a different manufacturer.
- **Virtual Printer Architecture (Selected):** Exposing an intermediary `Smart Print` queue captures a **normalized, printer-independent payload** (PDF/XPS) *before* vendor-specific PDL generation.

Within the Virtual Printer approach, built-in `Microsoft Print to PDF` is unsuitable because it lacks native silent auto-save/redirection and forces an interactive Save dialog per job. Instead, we adopt a **Local IPP (Internet Printing Protocol) Virtual Printer** listening on loopback (`localhost`), which Windows 10/11 natively supports via the inbox IPP Class Driver—avoiding custom kernel/v4 driver signing (EV/WHQL), surviving WPP, and aligning directly with Linux/CUPS. (An inbox PostScript/XPS driver paired with a user-mode Port Monitor such as `mfilemon` remains a fallback for legacy environments.)

### 3.3 End-to-End Job Lifecycle

```text
Application ──► Smart Print (Local IPP Queue) ──► Job Normalizer (PDF + JobTicket)
                                                         │
                                                         ▼
Physical Printer ◄── Native Vendor Driver ◄── Dispatch ◄── Comparison UI ◄── Analysis & Cost Engine
(Selected)                                    (Idempotent)  (User Choice)    (Coverage + Profiles)
```

To prevent duplicate prints on offline-printer recovery or retries, every job transitions through an explicit idempotent state machine:
`CAPTURED -> ANALYSED -> QUOTED -> APPROVED -> DISPATCHED -> COMPLETED | FAILED`.

---

## 4. Default Costing, Allocation & Calibration Model

To keep pricing transparent and auditable for shopkeepers, the system uses a short **master formula** backed by modular sub-formulas.

### 4.1 Master Pricing Formula

For a print job with allocated fixed cost $F$ and variable cost $V$, base cost is:

$$B = F + V$$

Because profit **margin** ($m \in [0, 1)$) and **markup** ($\mu \ge 0$) are mathematically distinct, the engine supports both explicitly, with configurable tax rate $\tau \ge 0$:

$$P_{\text{margin}} = \left(\frac{B}{1 - m}\right)(1 + \tau), \qquad P_{\text{markup}} = B(1 + \mu)(1 + \tau)$$

### 4.2 Fixed Cost Allocation ($F$)

$$F = F_{\text{printer}} + F_{\text{maintenance}} + F_{\text{shop}} + F_{\text{job}}$$

1. **Printer Depreciation ($F_{\text{printer}}$):**
   $$D_{\text{monthly}} = \frac{\text{Purchase\_price} - \text{Residual\_value}}{\text{Useful\_life\_months}}, \qquad F_{\text{printer}} = \frac{D_{\text{monthly}}}{\text{Expected\_monthly\_pages}} \times N_{\text{pages}}$$
2. **Fixed Maintenance ($F_{\text{maintenance}}$):**
   $$F_{\text{maintenance}} = \frac{\text{Monthly\_fixed\_maintenance\_budget}}{\text{Expected\_monthly\_pages}} \times N_{\text{pages}}$$
   *(Covers periodic servicing; per-page replaceable parts are excluded here to prevent double counting.)*
3. **Shop Overhead ($F_{\text{shop}}$):**
   $$F_{\text{shop}} = \frac{\text{Monthly\_shop\_overhead}}{\text{Expected\_monthly\_jobs}}$$
   *(Configurable allocation driver: per job, per page, or per operating minute.)*
4. **Job Handling / Setup ($F_{\text{job}}$):**
   $$F_{\text{job}} = C_{\text{handling}} + C_{\text{setup}}$$

### 4.3 Variable Cost ($V$)

$$V = C_{\text{consumables}} + C_{\text{paper}} + C_{\text{energy}} + C_{\text{wear}} + C_{\text{other}}$$

1. **Ink / Toner ($C_{\text{consumables}}$):**
   $$C_{\text{consumables}} = \sum_{k \in \{C, M, Y, K, \dots\}} Q_k \cdot R_k$$
   where $R_k$ is the unit cost of channel $k$, and $Q_k$ is estimated consumption. As a calibrated baseline anchored to ISO/IEC 19752 / 24712 5%-coverage rated yields:
   $$Q_k = \sum_{p=1}^{N_{\text{pages}}} \left(\frac{\text{Coverage}_{p,k}}{0.05}\right) \cdot \frac{\text{Capacity}_k}{\text{Rated\_yield}_k} \cdot \gamma_{\text{quality}} \cdot \alpha_{\text{cal}, k}$$
   where $\gamma_{\text{quality}}$ is a device- and mode-specific multiplier (default $1.0$ for Normal) and $\alpha_{\text{cal}, k}$ is the learned calibration coefficient (initialized to $1.0$).

2. **Paper ($C_{\text{paper}}$):** Distinguishes physical sheets from printed sides:
   $$N_{\text{sheets}} = \text{Copies} \times \begin{cases} \lceil N_{\text{pages}} / 2 \rceil & \text{if Duplex} \\ N_{\text{pages}} & \text{if Simplex} \end{cases}$$
   $$C_{\text{paper}} = N_{\text{sheets}} \cdot (1 + w_{\text{paper}}) \cdot C_{\text{sheet}}(\text{size}, \text{media}, \text{GSM})$$
   where $w_{\text{paper}} \ge 0$ accounts for wastage/reprint allowance.

3. **Electricity ($C_{\text{energy}}$):**
   $$E_{\text{job, kWh}} = \frac{P_{\text{active}} t_{\text{active}} + P_{\text{idle}} t_{\text{idle}} + P_{\text{warmup}} t_{\text{warmup}}}{3{,}600{,}000}, \qquad C_{\text{energy}} = E_{\text{job, kWh}} \cdot \text{Tariff}_{\text{location}}$$
   where power $P$ is in Watts, time $t$ is in seconds, and $\text{Tariff}_{\text{location}}$ is the local currency/kWh rate.

4. **Wear / Replaceable Components ($C_{\text{wear}}$):**
   $$C_{\text{wear}} = \sum_{r \in \{\text{drum, fuser, printhead, rollers, maint\_box}\}} \frac{\text{Replacement\_cost}_r}{\text{Expected\_life\_pages}_r} \times N_{\text{pages}}$$

5. **Other Variable Costs ($C_{\text{other}}$):** Optional job-specific finishing (binding, lamination, cutting, variable labour).

### 4.4 Parameter Provenance & Periodic Calibration

Every parameter in a quotation carries a provenance tag from $\{\text{Measured}, \text{Calibrated}, \text{Manufacturer-rated}, \text{Estimated}, \text{Manual}\}$ and an associated confidence indicator. Because consumer printers rarely expose exact per-job ink usage, calibration occurs periodically at cartridge/tank replacement:

$$\alpha_{\text{cal}, k}^{\text{new}} = (1 - \lambda)\,\alpha_{\text{cal}, k}^{\text{old}} + \lambda \left(\alpha_{\text{cal}, k}^{\text{old}} \cdot \frac{Q_{k, \text{actual\_period}}}{\sum_{j \in \text{period}} Q_{j, k, \text{estimated}}}\right)$$

where $\lambda \in (0, 1]$ is a smoothing factor to prevent single-cycle noise from destabilizing estimates, with full history and rollback support.

### 4.5 Configurable Formula Precedence

Pricing parameters resolve via a deterministic 6-tier precedence hierarchy:
`Global Defaults -> Location/Tariff Profile -> Shop Profile -> Printer Profile -> Consumable/Quality Profile -> Per-Job Overrides`.
User-defined custom formulas (Level 2/3) are evaluated inside a sandboxed AST/grammar evaluator—never via arbitrary code execution.

---

## 5. Open-Source Licensing & Dependency Strategy

As an open-source project under **NITRROSO**, dependency licensing governs distribution:
- **Permissive Path (MIT / Apache-2.0):** Uses **PDFium** (BSD 3-Clause / Apache 2.0) for PDF rasterization and thumbnailing alongside a custom RGB-to-CMYK coverage estimator and a Local IPP Virtual Printer.
- **Copyleft Path (AGPL-3.0):** Permits direct integration of **Ghostscript** (`-sDEVICE=inkcov`, AGPL-3.0) for pre-press CMYK coverage and **mfilemon** (GPL-3.0) / **clawPDF** (AGPL-3.0) patterns.

Proprietary commercial tools (e.g., *KDMsoft PrintPrice*, *InkCoverage.app*, vendor accounting suites) are strictly excluded as dependencies.

---

## 6. Phase 0 Evaluation Plan & Key Risks

Before full UI or multi-printer billing development, a **Phase 0 Technical Feasibility Spike** will validate:
1. **Cross-Application Capture:** Printing representative documents from Microsoft Word, Excel, Chrome/Edge, a PDF reader, and an image viewer through the virtual printer.
2. **Metadata & Fidelity Preservation:** Verifying page count, page dimensions, orientation, copies, and duplex intent.
3. **Analysis & Preview:** Generating per-page PNG thumbnails, colour/B&W classification, and per-page channel coverage.
4. **Physical Dispatch:** Forwarding the captured job to a physical printer's native vendor driver without layout distortion.

**Primary Technical Risks:** (a) Mapping virtual-printer `PrintTicket` settings to heterogeneous physical driver `DEVMODE` structures; (b) handling complex transparencies/fonts from design apps; (c) printer-offline/retry duplicate prevention; and (d) divergence between visual coverage and physical ink consumption prior to shop-level calibration.

---

## 7. Conclusion & Future Work

Smart Print Cost Intelligence bridges the gap between flat-rate guesswork and enterprise print accounting by combining OS-level virtual print interception with a transparent, calibratable, local-first costing engine. Future work includes implementing the Phase 0 Windows PoC, empirical calibration trials with local print shops, multi-printer job splitting (routing monochrome pages to laser and colour pages to inkjet), and porting the adapter layer to Linux/CUPS.
