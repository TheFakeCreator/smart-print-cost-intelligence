use std::path::Path;
use thiserror::Error;
use uuid::Uuid;

use crate::models::{
    CalibrationRecord, ColorChannel, JobAnalysis, JobState, JobTicket, LocationTariffProfile,
    PrinterProfile, ShopProfile, StoredJob,
};

#[derive(Debug, Clone)]
pub struct DispatchOptions {
    pub doc_title: String,
    pub copies: u32,
    pub duplex: bool,
    pub color: bool,
}

#[derive(Debug, Clone)]
pub struct DispatchReceipt {
    pub spooler_job_id: u32,
    pub pages_printed: u32,
}

pub trait PrintDispatcher: Send + Sync {
    fn dispatch_pdf(
        &self,
        printer_name: &str,
        pdf_path: &Path,
        options: &DispatchOptions,
    ) -> Result<DispatchReceipt, RepositoryError>;
}

#[derive(Debug, Error)]
pub enum RepositoryError {
    #[error("Entity not found: {0}")]
    NotFound(String),
    #[error("Invalid job state transition from {from:?} to {to:?}")]
    InvalidStateTransition { from: JobState, to: JobState },
    #[error("Persistence error: {0}")]
    Storage(String),
}

pub trait PrinterRepository: Send + Sync {
    fn save_printer(&self, printer: &PrinterProfile) -> Result<(), RepositoryError>;
    fn get_printer(&self, id: &str) -> Result<PrinterProfile, RepositoryError>;
    fn list_printers(&self) -> Result<Vec<PrinterProfile>, RepositoryError>;
    fn delete_printer(&self, id: &str) -> Result<(), RepositoryError>;
}

pub trait ShopRepository: Send + Sync {
    fn save_shop(&self, shop: &ShopProfile) -> Result<(), RepositoryError>;
    fn get_shop(&self) -> Result<ShopProfile, RepositoryError>;
    fn save_location(&self, location: &LocationTariffProfile) -> Result<(), RepositoryError>;
    fn get_location(&self) -> Result<LocationTariffProfile, RepositoryError>;
}

pub trait JobRepository: Send + Sync {
    fn create_job(&self, ticket: &JobTicket, pdf_path: &str) -> Result<StoredJob, RepositoryError>;
    fn get_job(&self, job_id: Uuid) -> Result<StoredJob, RepositoryError>;
    fn list_jobs(&self, limit: usize) -> Result<Vec<StoredJob>, RepositoryError>;
    fn save_analysis(&self, job_id: Uuid, analysis: &JobAnalysis) -> Result<(), RepositoryError>;
    fn transition_state(
        &self,
        job_id: Uuid,
        next: JobState,
        selected_printer_id: Option<&str>,
        quoted_price: Option<f64>,
        currency: Option<&str>,
    ) -> Result<(), RepositoryError>;
    fn purge_expired_jobs(&self, older_than_hours: i64, preview_root: &Path) -> Result<usize, RepositoryError>;
    fn delete_job(&self, job_id: Uuid, preview_root: &Path) -> Result<(), RepositoryError>;
    fn clear_jobs(&self, only_finished: bool, preview_root: &Path) -> Result<usize, RepositoryError>;
}

pub trait CalibrationRepository: Send + Sync {
    fn record_calibration(
        &self,
        printer_id: &str,
        channel: ColorChannel,
        old_alpha: f64,
        new_alpha: f64,
        actual_consumed: f64,
        estimated_consumed: f64,
    ) -> Result<CalibrationRecord, RepositoryError>;
    fn list_calibration_history(&self, printer_id: &str) -> Result<Vec<CalibrationRecord>, RepositoryError>;
    fn rollback_last_calibration(
        &self,
        printer_id: &str,
        channel: ColorChannel,
    ) -> Result<CalibrationRecord, RepositoryError>;
}
