use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProvenanceSource {
    Measured,
    Calibrated,
    ManufacturerRated,
    Estimated,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedValue<T> {
    pub value: T,
    pub unit: String,
    pub source: ProvenanceSource,
    /// Confidence in [0.0, 1.0]
    pub confidence: f64,
    pub description: Option<String>,
}

impl<T> TrackedValue<T> {
    pub fn new(value: T, unit: impl Into<String>, source: ProvenanceSource, confidence: f64) -> Self {
        Self {
            value,
            unit: unit.into(),
            source,
            confidence: confidence.clamp(0.0, 1.0),
            description: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorChannel {
    Cyan,
    Magenta,
    Yellow,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityMode {
    Draft,
    Normal,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobState {
    Captured,
    Analysed,
    Quoted,
    Approved,
    Dispatched,
    Completed,
    Failed,
}

impl JobState {
    /// Enforces the idempotent middleware job lifecycle (ADR-001).
    /// Prevents invalid jumps and duplicate dispatches on retries.
    pub fn can_transition_to(self, next: JobState) -> bool {
        matches!(
            (self, next),
            (JobState::Captured, JobState::Analysed | JobState::Failed)
                | (JobState::Analysed, JobState::Quoted | JobState::Failed)
                | (JobState::Quoted, JobState::Approved | JobState::Failed)
                | (JobState::Approved, JobState::Dispatched | JobState::Failed)
                | (JobState::Dispatched, JobState::Completed | JobState::Failed)
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredJob {
    pub ticket: JobTicket,
    pub state: JobState,
    pub pdf_path: String,
    pub analysis: Option<JobAnalysis>,
    pub selected_printer_id: Option<String>,
    pub quoted_price: Option<f64>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationRecord {
    pub id: i64,
    pub printer_id: String,
    pub channel: ColorChannel,
    pub old_alpha: f64,
    pub new_alpha: f64,
    pub actual_consumed: f64,
    pub estimated_consumed: f64,
    pub recorded_at: DateTime<Utc>,
    pub rolled_back: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumableProfile {
    pub id: String,
    pub channel: ColorChannel,
    pub purchase_price: f64,
    /// Capacity in ml or grams
    pub capacity: f64,
    pub capacity_unit: String,
    /// ISO/IEC 19752 or 24712 5%-coverage rated page yield
    pub rated_yield_pages: u32,
    /// Learned calibration coefficient (1.0 = uncalibrated)
    pub calibration_alpha: TrackedValue<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WearComponent {
    pub name: String,
    pub replacement_cost: f64,
    pub expected_life_pages: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerProfile {
    pub active_watts: TrackedValue<f64>,
    pub idle_watts: TrackedValue<f64>,
    pub warmup_watts: TrackedValue<f64>,
    pub warmup_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterProfile {
    pub id: String,
    pub manufacturer: String,
    pub model: String,
    pub windows_queue_name: Option<String>,
    pub supports_color: bool,
    pub supports_duplex: bool,
    pub rated_ppm: f64,
    pub purchase_price: f64,
    pub residual_value: f64,
    pub useful_life_months: u32,
    pub expected_monthly_pages: u32,
    pub monthly_fixed_maintenance_budget: f64,
    pub consumables: Vec<ConsumableProfile>,
    pub wear_components: Vec<WearComponent>,
    pub power: PowerProfile,
    /// Quality mode multipliers (Draft, Normal, High)
    pub draft_multiplier: f64,
    pub normal_multiplier: f64,
    pub high_multiplier: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationTariffProfile {
    pub region: String,
    pub currency: String,
    pub tariff_per_kwh: TrackedValue<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PricingPolicy {
    Margin,
    Markup,
}

fn default_expected_monthly_pages() -> u32 {
    20_000
}

fn default_volume_discount_floor() -> f64 {
    0.75
}

fn default_volume_discount_decay() -> f64 {
    0.008
}

fn default_paper_gsm() -> u32 {
    75
}

fn default_paper_packet_price() -> f64 {
    225.0
}

fn default_sheets_per_packet() -> u32 {
    500
}

fn default_volume_discount_factor() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShopProfile {
    pub shop_name: String,
    pub monthly_shop_overhead: f64,
    pub expected_monthly_jobs: u32,
    #[serde(default = "default_expected_monthly_pages")]
    pub expected_monthly_pages: u32,
    pub handling_cost_per_job: f64,
    pub setup_cost_per_job: f64,
    pub paper_cost_per_sheet: f64,
    #[serde(default = "default_paper_gsm")]
    pub paper_gsm: u32,
    #[serde(default = "default_paper_packet_price")]
    pub paper_packet_price: f64,
    #[serde(default = "default_sheets_per_packet")]
    pub sheets_per_packet: u32,
    pub paper_wastage_ratio: f64,
    pub pricing_policy: PricingPolicy,
    /// Margin m in [0, 1) or Markup mu >= 0 depending on pricing_policy
    pub margin_or_markup: f64,
    pub tax_rate: f64,
    /// Minimum scale factor phi_min in [0.25, 1.0] for concave bulk volume pricing
    #[serde(default = "default_volume_discount_floor")]
    pub volume_discount_floor: f64,
    /// Exponential decay rate kappa >= 0.0 per printed side for volume scaling
    #[serde(default = "default_volume_discount_decay")]
    pub volume_discount_decay: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobTicket {
    pub job_id: Uuid,
    pub document_name: String,
    pub copies: u32,
    pub duplex: bool,
    pub requested_color: bool,
    pub quality_mode: QualityMode,
    pub paper_size: String,
    pub captured_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageCoverage {
    pub page_number: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub is_color: bool,
    /// Coverage fractions in [0.0, 1.0]
    pub cyan: f64,
    pub magenta: f64,
    pub yellow: f64,
    pub black: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobAnalysis {
    pub page_count: u32,
    pub color_pages: u32,
    pub bw_pages: u32,
    pub pages: Vec<PageCoverage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelCostBreakdown {
    pub channel: ColorChannel,
    pub quantity_used: f64,
    pub unit: String,
    pub cost: f64,
    pub calibration_alpha: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostBreakdown {
    pub fixed_printer: f64,
    pub fixed_maintenance: f64,
    pub fixed_shop: f64,
    pub fixed_job: f64,
    pub total_fixed: f64,

    pub var_consumables: f64,
    pub channel_costs: Vec<ChannelCostBreakdown>,
    pub var_paper: f64,
    pub var_energy: f64,
    pub var_wear: f64,
    pub var_other: f64,
    pub total_variable: f64,

    #[serde(default = "default_volume_discount_factor")]
    pub volume_discount_factor: f64,
    pub base_cost: f64,
    pub final_price: f64,
    pub currency: String,
    pub physical_sheets: u32,
    pub estimated_seconds: f64,
    pub confidence: f64,
    pub warnings: Vec<String>,
}
