pub mod analyzer;
pub mod costing;
pub mod formula;
pub mod models;
pub mod ports;
pub mod precedence;
pub mod presets;
pub mod tariffs;

pub use analyzer::{analyze_pdf_file, analyze_rgb_page, bind_pdfium, AnalysisError};
pub use costing::{calculate_quote, calibrate_alpha, CostingError};
pub use formula::{evaluate_formula, FormulaError};
pub use models::*;
pub use ports::*;
pub use precedence::{resolve_numeric_params, ParameterLayer, PrecedenceTier, ResolvedValue};
pub use presets::{default_printer_presets, PrinterPreset};
pub use tariffs::{default_tariff_presets, TariffPreset};
