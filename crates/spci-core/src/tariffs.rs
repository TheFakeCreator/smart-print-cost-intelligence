use serde::{Deserialize, Serialize};

use crate::models::{LocationTariffProfile, ProvenanceSource, TrackedValue};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TariffPreset {
    pub id: String,
    pub label: String,
    pub discom: String,
    pub category: String,
    pub profile: LocationTariffProfile,
}

/// Indicative commercial electricity tariff presets across regions.
/// Tagged as `Estimated` so shopkeepers are prompted to verify against their actual bill.
pub fn default_tariff_presets() -> Vec<TariffPreset> {
    vec![
        TariffPreset {
            id: "in-cg-cspdcl".into(),
            label: "Chhattisgarh (CSPDCL) — Commercial".into(),
            discom: "CSPDCL".into(),
            category: "Non-Domestic / Commercial".into(),
            profile: LocationTariffProfile {
                region: "Chhattisgarh, IN (CSPDCL)".into(),
                currency: "INR".into(),
                tariff_per_kwh: TrackedValue::new(8.20, "INR/kWh", ProvenanceSource::Estimated, 0.75),
            },
        },
        TariffPreset {
            id: "in-mh-msedcl".into(),
            label: "Maharashtra (MSEDCL) — Commercial".into(),
            discom: "MSEDCL".into(),
            category: "LT-II Commercial".into(),
            profile: LocationTariffProfile {
                region: "Maharashtra, IN (MSEDCL)".into(),
                currency: "INR".into(),
                tariff_per_kwh: TrackedValue::new(10.50, "INR/kWh", ProvenanceSource::Estimated, 0.75),
            },
        },
        TariffPreset {
            id: "in-dl-brpl".into(),
            label: "Delhi (BSES / TPDDL) — Non-Domestic".into(),
            discom: "BSES / TPDDL".into(),
            category: "Non-Domestic".into(),
            profile: LocationTariffProfile {
                region: "Delhi, IN (BSES/TPDDL)".into(),
                currency: "INR".into(),
                tariff_per_kwh: TrackedValue::new(8.50, "INR/kWh", ProvenanceSource::Estimated, 0.75),
            },
        },
        TariffPreset {
            id: "in-ka-bescom".into(),
            label: "Karnataka (BESCOM) — Commercial".into(),
            discom: "BESCOM".into(),
            category: "LT-3 Commercial".into(),
            profile: LocationTariffProfile {
                region: "Karnataka, IN (BESCOM)".into(),
                currency: "INR".into(),
                tariff_per_kwh: TrackedValue::new(9.25, "INR/kWh", ProvenanceSource::Estimated, 0.75),
            },
        },
        TariffPreset {
            id: "us-commercial".into(),
            label: "United States — Commercial Avg".into(),
            discom: "EIA Commercial".into(),
            category: "Commercial".into(),
            profile: LocationTariffProfile {
                region: "United States".into(),
                currency: "USD".into(),
                tariff_per_kwh: TrackedValue::new(0.13, "USD/kWh", ProvenanceSource::Estimated, 0.70),
            },
        },
    ]
}
