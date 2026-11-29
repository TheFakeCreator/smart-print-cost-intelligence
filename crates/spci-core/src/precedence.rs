use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::models::ProvenanceSource;

/// 6-tier configuration precedence hierarchy (ADR-003 & Handoff Section 8).
/// Higher variants override lower variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PrecedenceTier {
    GlobalDefault = 1,
    LocationProfile = 2,
    ShopProfile = 3,
    PrinterProfile = 4,
    ConsumableQualityProfile = 5,
    PerJobOverride = 6,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedValue<T> {
    pub value: T,
    pub tier: PrecedenceTier,
    pub source: ProvenanceSource,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParameterLayer {
    pub values: HashMap<String, (f64, ProvenanceSource)>,
}

impl ParameterLayer {
    pub fn insert(&mut self, key: impl Into<String>, value: f64, source: ProvenanceSource) {
        self.values.insert(key.into(), (value, source));
    }
}

/// Resolves numeric parameters across ordered (tier, layer) pairs, keeping track of
/// which tier supplied the effective value.
pub fn resolve_numeric_params(
    layers: &[(PrecedenceTier, &ParameterLayer)],
) -> HashMap<String, ResolvedValue<f64>> {
    let mut sorted: Vec<(PrecedenceTier, &ParameterLayer)> = layers.to_vec();
    sorted.sort_by_key(|(tier, _)| *tier);

    let mut effective = HashMap::new();
    for (tier, layer) in sorted {
        for (key, (val, src)) in &layer.values {
            effective.insert(
                key.clone(),
                ResolvedValue {
                    value: *val,
                    tier,
                    source: *src,
                },
            );
        }
    }
    effective
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn higher_tier_overrides_lower_tier_and_preserves_provenance() {
        let mut global = ParameterLayer::default();
        global.insert("margin", 0.20, ProvenanceSource::Estimated);
        global.insert("tax_rate", 0.18, ProvenanceSource::Estimated);

        let mut shop = ParameterLayer::default();
        shop.insert("margin", 0.25, ProvenanceSource::Manual);

        let mut job = ParameterLayer::default();
        job.insert("margin", 0.15, ProvenanceSource::Manual);

        let resolved = resolve_numeric_params(&[
            (PrecedenceTier::PerJobOverride, &job),
            (PrecedenceTier::GlobalDefault, &global),
            (PrecedenceTier::ShopProfile, &shop),
        ]);

        assert!((resolved["margin"].value - 0.15).abs() < 1e-9);
        assert_eq!(resolved["margin"].tier, PrecedenceTier::PerJobOverride);

        assert!((resolved["tax_rate"].value - 0.18).abs() < 1e-9);
        assert_eq!(resolved["tax_rate"].tier, PrecedenceTier::GlobalDefault);
    }
}
