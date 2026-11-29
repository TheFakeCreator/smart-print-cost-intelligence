use thiserror::Error;

use crate::models::{
    ChannelCostBreakdown, ColorChannel, CostBreakdown, JobAnalysis, JobTicket,
    LocationTariffProfile, PrinterProfile, PricingPolicy, QualityMode, ShopProfile,
};

#[derive(Debug, Error)]
pub enum CostingError {
    #[error("Incompatible printer '{0}': job requires colour output but printer is monochrome-only")]
    ColorUnsupported(String),
    #[error("Invalid margin {0}: margin must be in [0.0, 1.0)")]
    InvalidMargin(f64),
    #[error("Invalid profile parameter: {0}")]
    InvalidParameter(String),
}

/// Computes the full default costing breakdown (ADR-003) for a given job, printer, shop, and tariff.
pub fn calculate_quote(
    ticket: &JobTicket,
    analysis: &JobAnalysis,
    printer: &PrinterProfile,
    shop: &ShopProfile,
    location: &LocationTariffProfile,
    allow_grayscale_fallback: bool,
) -> Result<CostBreakdown, CostingError> {
    let mut warnings = Vec::new();

    if ticket.requested_color && analysis.color_pages > 0 && !printer.supports_color {
        if !allow_grayscale_fallback {
            return Err(CostingError::ColorUnsupported(printer.model.clone()));
        }
        warnings.push("Colour job will be converted to grayscale on monochrome printer.".to_string());
    }

    if printer.expected_monthly_pages == 0 || printer.useful_life_months == 0 {
        return Err(CostingError::InvalidParameter(
            "expected_monthly_pages and useful_life_months must be > 0".to_string(),
        ));
    }
    if shop.expected_monthly_jobs == 0 || shop.expected_monthly_pages == 0 {
        return Err(CostingError::InvalidParameter(
            "expected_monthly_jobs and expected_monthly_pages must be > 0".to_string(),
        ));
    }

    let copies = ticket.copies.max(1);
    let total_printed_sides = analysis.page_count * copies;
    let effective_duplex = ticket.duplex && printer.supports_duplex;
    if ticket.duplex && !printer.supports_duplex {
        warnings.push("Duplex requested but printer is simplex-only; quoting simplex sheets.".to_string());
    }

    let physical_sheets = copies
        * if effective_duplex {
            analysis.page_count.div_ceil(2)
        } else {
            analysis.page_count
        };

    // --- Fixed Costs (F) ---
    let n_pages = total_printed_sides as f64;
    let d_monthly = (printer.purchase_price - printer.residual_value)
        / (printer.useful_life_months as f64);
    let fixed_printer = (d_monthly / printer.expected_monthly_pages as f64) * n_pages;
    let fixed_maintenance =
        (printer.monthly_fixed_maintenance_budget / printer.expected_monthly_pages as f64) * n_pages;
    let fixed_shop = (shop.monthly_shop_overhead / shop.expected_monthly_pages as f64) * n_pages;
    let fixed_job = shop.handling_cost_per_job + shop.setup_cost_per_job;
    let total_fixed = fixed_printer + fixed_maintenance + fixed_shop + fixed_job;

    // --- Variable Costs (V) ---
    let quality_mult = match ticket.quality_mode {
        QualityMode::Draft => printer.draft_multiplier,
        QualityMode::Normal => printer.normal_multiplier,
        QualityMode::High => printer.high_multiplier,
    };

    let mut var_consumables = 0.0;
    let mut channel_costs = Vec::new();
    let mut conf_sum = 0.0;
    let mut conf_count = 0usize;

    for consumable in &printer.consumables {
        if consumable.rated_yield_pages == 0 || consumable.capacity <= 0.0 {
            continue;
        }
        let unit_cost_r = consumable.purchase_price / consumable.capacity;
        let per_5pct_unit = consumable.capacity / consumable.rated_yield_pages as f64;
        let alpha = consumable.calibration_alpha.value;

        let mut channel_qty = 0.0;
        for page in &analysis.pages {
            let cov = match consumable.channel {
                ColorChannel::Cyan => page.cyan,
                ColorChannel::Magenta => page.magenta,
                ColorChannel::Yellow => page.yellow,
                ColorChannel::Black => page.black,
            };
            // Anchor to ISO 5% coverage standard (0.05)
            channel_qty += (cov / 0.05) * per_5pct_unit * quality_mult * alpha;
        }
        channel_qty *= copies as f64;
        let ch_cost = channel_qty * unit_cost_r;
        var_consumables += ch_cost;
        channel_costs.push(ChannelCostBreakdown {
            channel: consumable.channel,
            quantity_used: channel_qty,
            unit: consumable.capacity_unit.clone(),
            cost: ch_cost,
            calibration_alpha: alpha,
        });
        conf_sum += consumable.calibration_alpha.confidence;
        conf_count += 1;
    }

    let effective_sheet_cost = if shop.paper_packet_price > 0.0 && shop.sheets_per_packet > 0 {
        shop.paper_packet_price / shop.sheets_per_packet as f64
    } else {
        shop.paper_cost_per_sheet
    };
    let var_paper =
        (physical_sheets as f64) * (1.0 + shop.paper_wastage_ratio) * effective_sheet_cost;

    // Electricity
    let ppm = printer.rated_ppm.max(1.0);
    let active_seconds = (total_printed_sides as f64 / ppm) * 60.0;
    let warmup_seconds = printer.power.warmup_seconds;
    let idle_seconds = 5.0; // short job boundary idle allowance
    let energy_kwh = (printer.power.active_watts.value * active_seconds
        + printer.power.idle_watts.value * idle_seconds
        + printer.power.warmup_watts.value * warmup_seconds)
        / 3_600_000.0;
    let var_energy = energy_kwh * location.tariff_per_kwh.value;

    // Wear components
    let var_wear: f64 = printer
        .wear_components
        .iter()
        .filter(|w| w.expected_life_pages > 0)
        .map(|w| (w.replacement_cost / w.expected_life_pages as f64) * n_pages)
        .sum();

    let var_other = 0.0;
    let total_variable = var_consumables + var_paper + var_energy + var_wear + var_other;

    // --- Master Formula (ABC + Concave Economies of Scale) ---
    let phi_min = shop.volume_discount_floor.clamp(0.25, 1.0);
    let kappa = shop.volume_discount_decay.clamp(0.0, 0.05);
    let volume_discount_factor = if n_pages <= 1.0 {
        1.0
    } else {
        phi_min + (1.0 - phi_min) * (-kappa * (n_pages - 1.0)).exp()
    };
    let page_proportional_cost = fixed_printer + fixed_maintenance + fixed_shop + total_variable;
    let base_cost = fixed_job + page_proportional_cost * volume_discount_factor;
    let pre_tax = match shop.pricing_policy {
        PricingPolicy::Margin => {
            if !(0.0..1.0).contains(&shop.margin_or_markup) {
                return Err(CostingError::InvalidMargin(shop.margin_or_markup));
            }
            base_cost / (1.0 - shop.margin_or_markup)
        }
        PricingPolicy::Markup => base_cost * (1.0 + shop.margin_or_markup.max(0.0)),
    };
    let final_price = pre_tax * (1.0 + shop.tax_rate.max(0.0));

    let avg_conf = if conf_count > 0 {
        (conf_sum / conf_count as f64 + location.tariff_per_kwh.confidence) / 2.0
    } else {
        0.5
    };

    Ok(CostBreakdown {
        fixed_printer,
        fixed_maintenance,
        fixed_shop,
        fixed_job,
        total_fixed,
        var_consumables,
        channel_costs,
        var_paper,
        var_energy,
        var_wear,
        var_other,
        total_variable,
        volume_discount_factor,
        base_cost,
        final_price,
        currency: location.currency.clone(),
        physical_sheets,
        estimated_seconds: active_seconds + warmup_seconds,
        confidence: avg_conf.clamp(0.0, 1.0),
        warnings,
    })
}

/// Bounded exponential-smoothing calibration update upon cartridge/tank reconciliation.
pub fn calibrate_alpha(
    old_alpha: f64,
    actual_consumed_period: f64,
    estimated_consumed_period: f64,
    lambda: f64,
) -> f64 {
    if estimated_consumed_period <= 0.0 || actual_consumed_period <= 0.0 {
        return old_alpha;
    }
    let lambda = lambda.clamp(0.0, 1.0);
    let ratio = (actual_consumed_period / estimated_consumed_period).clamp(0.25, 4.0);
    (1.0 - lambda) * old_alpha + lambda * (old_alpha * ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        ConsumableProfile, PageCoverage, PowerProfile, ProvenanceSource, TrackedValue,
        WearComponent,
    };
    use chrono::Utc;
    use uuid::Uuid;

    fn sample_printer(supports_color: bool) -> PrinterProfile {
        let mut consumables = vec![ConsumableProfile {
            id: "K".into(),
            channel: ColorChannel::Black,
            purchase_price: 800.0,
            capacity: 100.0,
            capacity_unit: "g".into(),
            rated_yield_pages: 2000,
            calibration_alpha: TrackedValue::new(1.0, "ratio", ProvenanceSource::Estimated, 0.7),
        }];
        if supports_color {
            for (id, ch) in [("C", ColorChannel::Cyan), ("M", ColorChannel::Magenta), ("Y", ColorChannel::Yellow)] {
                consumables.push(ConsumableProfile {
                    id: id.into(),
                    channel: ch,
                    purchase_price: 600.0,
                    capacity: 70.0,
                    capacity_unit: "ml".into(),
                    rated_yield_pages: 4000,
                    calibration_alpha: TrackedValue::new(1.0, "ratio", ProvenanceSource::Estimated, 0.7),
                });
            }
        }
        PrinterProfile {
            id: "p1".into(),
            manufacturer: "Test".into(),
            model: if supports_color { "ColorTank".into() } else { "MonoLaser".into() },
            windows_queue_name: None,
            supports_color,
            supports_duplex: true,
            rated_ppm: 20.0,
            purchase_price: 20_000.0,
            residual_value: 2_000.0,
            useful_life_months: 36,
            expected_monthly_pages: 5000,
            monthly_fixed_maintenance_budget: 250.0,
            consumables,
            wear_components: vec![WearComponent {
                name: "Drum".into(),
                replacement_cost: 1500.0,
                expected_life_pages: 15000,
            }],
            power: PowerProfile {
                active_watts: TrackedValue::new(400.0, "W", ProvenanceSource::ManufacturerRated, 0.8),
                idle_watts: TrackedValue::new(10.0, "W", ProvenanceSource::ManufacturerRated, 0.8),
                warmup_watts: TrackedValue::new(600.0, "W", ProvenanceSource::Estimated, 0.5),
                warmup_seconds: 5.0,
            },
            draft_multiplier: 0.75,
            normal_multiplier: 1.0,
            high_multiplier: 1.35,
        }
    }

    fn sample_shop(policy: PricingPolicy) -> ShopProfile {
        ShopProfile {
            shop_name: "NITRROSO Copy".into(),
            monthly_shop_overhead: 4_000.0,
            expected_monthly_jobs: 1000,
            expected_monthly_pages: 20_000,
            handling_cost_per_job: 0.50,
            setup_cost_per_job: 0.0,
            paper_cost_per_sheet: 0.45,
            paper_gsm: 75,
            paper_packet_price: 225.0,
            sheets_per_packet: 500,
            paper_wastage_ratio: 0.02,
            pricing_policy: policy,
            margin_or_markup: 0.25,
            tax_rate: 0.18,
            volume_discount_floor: 0.75,
            volume_discount_decay: 0.008,
        }
    }

    fn sample_location() -> LocationTariffProfile {
        LocationTariffProfile {
            region: "Chhattisgarh".into(),
            currency: "INR".into(),
            tariff_per_kwh: TrackedValue::new(8.0, "INR/kWh", ProvenanceSource::Manual, 0.9),
        }
    }

    #[test]
    fn duplex_halves_physical_sheets_correctly() {
        let ticket = JobTicket {
            job_id: Uuid::new_v4(),
            document_name: "notes.pdf".into(),
            copies: 2,
            duplex: true,
            requested_color: false,
            quality_mode: QualityMode::Normal,
            paper_size: "A4".into(),
            captured_at: Utc::now(),
        };
        let analysis = JobAnalysis {
            page_count: 5,
            color_pages: 0,
            bw_pages: 5,
            pages: (1..=5)
                .map(|p| PageCoverage {
                    page_number: p,
                    width_mm: 210.0,
                    height_mm: 297.0,
                    is_color: false,
                    cyan: 0.0,
                    magenta: 0.0,
                    yellow: 0.0,
                    black: 0.05,
                })
                .collect(),
        };
        let quote = calculate_quote(&ticket, &analysis, &sample_printer(false), &sample_shop(PricingPolicy::Margin), &sample_location(), false).unwrap();
        // 5 pages duplex = 3 sheets/copy * 2 copies = 6 sheets
        assert_eq!(quote.physical_sheets, 6);
        assert!((quote.var_paper - 2.754).abs() < 1e-6);
    }

    #[test]
    fn margin_and_markup_produce_distinct_prices() {
        let ticket = JobTicket {
            job_id: Uuid::new_v4(),
            document_name: "doc.pdf".into(),
            copies: 1,
            duplex: false,
            requested_color: false,
            quality_mode: QualityMode::Normal,
            paper_size: "A4".into(),
            captured_at: Utc::now(),
        };
        let analysis = JobAnalysis {
            page_count: 1,
            color_pages: 0,
            bw_pages: 1,
            pages: vec![PageCoverage {
                page_number: 1,
                width_mm: 210.0,
                height_mm: 297.0,
                is_color: false,
                cyan: 0.0,
                magenta: 0.0,
                yellow: 0.0,
                black: 0.05,
            }],
        };
        let q_margin = calculate_quote(&ticket, &analysis, &sample_printer(false), &sample_shop(PricingPolicy::Margin), &sample_location(), false).unwrap();
        let q_markup = calculate_quote(&ticket, &analysis, &sample_printer(false), &sample_shop(PricingPolicy::Markup), &sample_location(), false).unwrap();
        // B / 0.80 = 1.25*B vs 1.20*B
        assert!(q_margin.final_price > q_markup.final_price);
    }

    #[test]
    fn monochrome_printer_rejects_color_job_unless_fallback_enabled() {
        let ticket = JobTicket {
            job_id: Uuid::new_v4(),
            document_name: "slides.pptx".into(),
            copies: 1,
            duplex: false,
            requested_color: true,
            quality_mode: QualityMode::Normal,
            paper_size: "A4".into(),
            captured_at: Utc::now(),
        };
        let analysis = JobAnalysis {
            page_count: 1,
            color_pages: 1,
            bw_pages: 0,
            pages: vec![PageCoverage {
                page_number: 1,
                width_mm: 210.0,
                height_mm: 297.0,
                is_color: true,
                cyan: 0.15,
                magenta: 0.10,
                yellow: 0.05,
                black: 0.05,
            }],
        };
        let err = calculate_quote(&ticket, &analysis, &sample_printer(false), &sample_shop(PricingPolicy::Margin), &sample_location(), false).unwrap_err();
        assert!(matches!(err, CostingError::ColorUnsupported(_)));

        let ok = calculate_quote(&ticket, &analysis, &sample_printer(false), &sample_shop(PricingPolicy::Margin), &sample_location(), true).unwrap();
        assert!(!ok.warnings.is_empty());
    }

    #[test]
    fn calibration_smooths_alpha_toward_observed_ratio() {
        let next = calibrate_alpha(1.0, 120.0, 100.0, 0.5);
        assert!((next - 1.1).abs() < 1e-6);
    }

    fn make_mono_job(page_count: u32, black_cov: f64) -> (JobTicket, JobAnalysis) {
        let ticket = JobTicket {
            job_id: Uuid::new_v4(),
            document_name: format!("job_{page_count}p.pdf"),
            copies: 1,
            duplex: false,
            requested_color: false,
            quality_mode: QualityMode::Normal,
            paper_size: "A4".into(),
            captured_at: Utc::now(),
        };
        let analysis = JobAnalysis {
            page_count,
            color_pages: 0,
            bw_pages: page_count,
            pages: (1..=page_count)
                .map(|p| PageCoverage {
                    page_number: p,
                    width_mm: 210.0,
                    height_mm: 297.0,
                    is_color: false,
                    cyan: 0.0,
                    magenta: 0.0,
                    yellow: 0.0,
                    black: black_cov,
                })
                .collect(),
        };
        (ticket, analysis)
    }

    #[test]
    fn three_page_job_realistic_pricing() {
        let (ticket, analysis) = make_mono_job(3, 0.05);
        let quote = calculate_quote(
            &ticket,
            &analysis,
            &sample_printer(false),
            &sample_shop(PricingPolicy::Margin),
            &sample_location(),
            false,
        )
        .unwrap();
        // Realistic 3-page mono print should be around INR 5-8 total, not INR 20+
        assert!(
            quote.final_price >= 4.0 && quote.final_price <= 9.0,
            "unexpected 3-page price: {}",
            quote.final_price
        );
    }

    #[test]
    fn bulk_volume_scaling_is_monotonic_and_concave() {
        let printer = sample_printer(false);
        let shop = sample_shop(PricingPolicy::Margin);
        let loc = sample_location();

        let quotes: Vec<(u32, f64)> = [3, 10, 50, 200]
            .into_iter()
            .map(|n| {
                let (ticket, analysis) = make_mono_job(n, 0.05);
                let q = calculate_quote(&ticket, &analysis, &printer, &shop, &loc, false).unwrap();
                (n, q.final_price)
            })
            .collect();

        // Total price strictly increases with page count
        for w in quotes.windows(2) {
            assert!(
                w[1].1 > w[0].1,
                "total price did not increase: {}p={} vs {}p={}",
                w[0].0,
                w[0].1,
                w[1].0,
                w[1].1
            );
            // Per-page price strictly decreases (concave economies of scale)
            let pp0 = w[0].1 / w[0].0 as f64;
            let pp1 = w[1].1 / w[1].0 as f64;
            assert!(
                pp1 < pp0,
                "per-page price did not decrease: {}p={:.3}/pg vs {}p={:.3}/pg",
                w[0].0,
                pp0,
                w[1].0,
                pp1
            );
        }
    }

    #[test]
    fn paper_packet_price_and_presets_work() {
        let mut shop = sample_shop(PricingPolicy::Margin);
        shop.paper_gsm = 80;
        shop.paper_packet_price = 250.0;
        shop.sheets_per_packet = 500;
        shop.paper_wastage_ratio = 0.0;
        let (ticket, analysis) = make_mono_job(2, 0.05);
        let q = calculate_quote(
            &ticket,
            &analysis,
            &sample_printer(false),
            &shop,
            &sample_location(),
            false,
        )
        .unwrap();
        // 2 sheets * (250 / 500) = 1.00
        assert!((q.var_paper - 1.0).abs() < 1e-6);
        assert!(crate::presets::default_printer_presets().len() >= 6);
    }
}
