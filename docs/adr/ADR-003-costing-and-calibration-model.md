# ADR-003: Costing, Allocation & Calibration Mathematical Model (Default Formula)

- **Status:** Accepted (Baseline for Paper & Phase 2 Engine)
- **Date:** 2026-11-29
- **Context:** Smart Print Cost Intelligence System (NITRROSO)

---

## 1. Design Principles

1. **Short Master Formula, Modular Sub-Formulas:** Keep top-level pricing transparent (`Base = Fixed + Variable`, then Margin or Markup + Tax).
2. **No Double Counting:** Fixed maintenance/electricity charges and per-page variable wear/energy must never count the same expense twice.
3. **Explicit Margin vs. Markup:** Margin ($m$) and markup ($\mu$) are mathematically distinct and must be separate configuration fields.
4. **Provenance & Uncertainty:** Every input parameter carries a source tag (`Measured`, `Calibrated`, `Manufacturer-rated`, `Estimated`, `Manual`) and confidence score.
5. **Sandboxed Configurability:** Custom formulas (Level 2 & Level 3) must run inside a restricted AST/grammar evaluator—never `eval()` on arbitrary code.

---

## 2. Default Mathematical Model

### 2.1 Master Pricing Formula

Let $F$ be the allocated fixed cost for the job, $V$ be the variable cost, $m \in [0, 1)$ be the target profit margin, $\mu \ge 0$ be the markup, and $\tau \ge 0$ be the applicable tax rate:

$$B = F + V$$

- **Margin-based pricing:**
  $$P_{\text{margin}} = \left(\frac{B}{1 - m}\right)(1 + \tau)$$
- **Markup-based pricing:**
  $$P_{\text{markup}} = B (1 + \mu)(1 + \tau)$$

### 2.2 Fixed Cost Allocation ($F$)

$$F = F_{\text{printer}} + F_{\text{maintenance}} + F_{\text{shop}} + F_{\text{job}}$$

- **Printer Depreciation ($F_{\text{printer}}$):**
  $$D_{\text{monthly}} = \frac{\text{Purchase\_price} - \text{Residual\_value}}{\text{Useful\_life\_months}}$$
  $$F_{\text{printer}} = \frac{D_{\text{monthly}}}{\text{Expected\_monthly\_pages}} \times N_{\text{pages}}$$
- **Fixed Maintenance ($F_{\text{maintenance}}$):**
  $$F_{\text{maintenance}} = \frac{\text{Monthly\_fixed\_maintenance\_budget}}{\text{Expected\_monthly\_pages}} \times N_{\text{pages}}$$
  *(Excludes per-page consumables/wear parts accounted for in $C_{\text{wear}}$.)*
- **Shop Overhead ($F_{\text{shop}}$):**
  $$F_{\text{shop}} = \frac{\text{Monthly\_shop\_overhead}}{\text{Expected\_monthly\_jobs}}$$
  *(Configurable driver: per job, per page, or per operating minute.)*
- **Job Handling / Setup ($F_{\text{job}}$):**
  $$F_{\text{job}} = C_{\text{handling}} + C_{\text{setup}}$$

### 2.3 Variable Cost ($V$)

$$V = C_{\text{consumables}} + C_{\text{paper}} + C_{\text{energy}} + C_{\text{wear}} + C_{\text{other}}$$

- **Ink / Toner ($C_{\text{consumables}}$):**
  $$C_{\text{consumables}} = \sum_{k \in \{C, M, Y, K, \dots\}} Q_k \cdot R_k$$
  where $R_k$ is the unit cost of channel $k$, and $Q_k$ is calibrated consumption:
  $$Q_k = f\big(\text{Coverage}_k, N_{\text{pages}}, \text{Printer}, \text{Quality}, \text{Media}, \alpha_{\text{cal}, k}\big)$$
  *Default baseline (before calibration):* Normalized against ISO/IEC 19752 / 24712 5%-coverage rated yield:
  $$Q_k^{(0)} = \sum_{p=1}^{N_{\text{pages}}} \left(\frac{\text{Coverage}_{p,k}}{0.05}\right) \cdot \frac{\text{Capacity}_k}{\text{Rated\_yield}_k} \cdot \gamma_{\text{quality}} \cdot \alpha_{\text{cal}, k}$$
  where $\gamma_{\text{quality}}$ is a device-specific quality multiplier (default $1.0$ for Normal, marked `Estimated`) and $\alpha_{\text{cal}, k}$ is the learned calibration coefficient (initialized to $1.0$).

- **Paper ($C_{\text{paper}}$):**
  $$N_{\text{sheets}} = \text{Copies} \times \begin{cases} \lceil N_{\text{pages}} / 2 \rceil & \text{if Duplex} \\ N_{\text{pages}} & \text{if Simplex} \end{cases}$$
  $$C_{\text{paper}} = N_{\text{sheets}} \cdot (1 + w_{\text{paper}}) \cdot C_{\text{sheet}}(\text{size}, \text{media}, \text{GSM})$$
  where $w_{\text{paper}}$ is the wastage allowance.

- **Electricity ($C_{\text{energy}}$):**
  $$E_{\text{job, kWh}} = \frac{P_{\text{active}} t_{\text{active}} + P_{\text{idle}} t_{\text{idle}} + P_{\text{warmup}} t_{\text{warmup}}}{3{,}600{,}000}$$
  $$C_{\text{energy}} = E_{\text{job, kWh}} \cdot \text{Tariff}_{\text{location}}$$

- **Wear / Replaceable Components ($C_{\text{wear}}$):**
  $$C_{\text{wear}} = \sum_{r} \frac{\text{Replacement\_cost}_r}{\text{Expected\_life\_pages}_r} \times N_{\text{pages}}$$

- **Other Variable Services ($C_{\text{other}}$):** Optional finishing, binding, lamination, variable labour.

---

## 3. Calibration Loop

Because consumer printers rarely expose per-job ink usage, calibration runs periodically at cartridge/tank replacement:
$$\alpha_{\text{cal}, k}^{\text{new}} = \alpha_{\text{cal}, k}^{\text{old}} \cdot \frac{Q_{k, \text{actual\_period}}}{\sum_{j \in \text{period}} Q_{j, k, \text{estimated}}}$$
with bounded smoothing (e.g., exponential moving average) and full rollback history.
