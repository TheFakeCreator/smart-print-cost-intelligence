use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use spci_core::{
    CalibrationRecord, CalibrationRepository, ColorChannel, JobAnalysis, JobRepository, JobState,
    JobTicket, LocationTariffProfile, PrinterProfile, PrinterRepository, ProvenanceSource,
    RepositoryError, ShopProfile, ShopRepository, StoredJob,
};
use uuid::Uuid;

const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, RepositoryError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        }
        let conn = Connection::open(path).map_err(map_sql_err)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
            .map_err(map_sql_err)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self, RepositoryError> {
        let conn = Connection::open_in_memory().map_err(map_sql_err)?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, RepositoryError> {
        conn.execute_batch(MIGRATION_001).map_err(map_sql_err)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, RepositoryError> {
        self.conn
            .lock()
            .map_err(|_| RepositoryError::Storage("SQLite mutex poisoned".into()))
    }
}

fn map_sql_err(err: rusqlite::Error) -> RepositoryError {
    RepositoryError::Storage(err.to_string())
}

fn map_serde_err(err: serde_json::Error) -> RepositoryError {
    RepositoryError::Storage(err.to_string())
}

fn channel_to_str(ch: ColorChannel) -> &'static str {
    match ch {
        ColorChannel::Cyan => "Cyan",
        ColorChannel::Magenta => "Magenta",
        ColorChannel::Yellow => "Yellow",
        ColorChannel::Black => "Black",
    }
}

fn str_to_channel(s: &str) -> Result<ColorChannel, RepositoryError> {
    match s {
        "Cyan" => Ok(ColorChannel::Cyan),
        "Magenta" => Ok(ColorChannel::Magenta),
        "Yellow" => Ok(ColorChannel::Yellow),
        "Black" => Ok(ColorChannel::Black),
        other => Err(RepositoryError::Storage(format!("Unknown channel: {other}"))),
    }
}

impl PrinterRepository for SqliteStore {
    fn save_printer(&self, printer: &PrinterProfile) -> Result<(), RepositoryError> {
        let conn = self.lock_conn()?;
        let json = serde_json::to_string(printer).map_err(map_serde_err)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO printers (id, model, profile_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                model = excluded.model,
                profile_json = excluded.profile_json,
                updated_at = excluded.updated_at",
            params![printer.id, printer.model, json, now],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    fn get_printer(&self, id: &str) -> Result<PrinterProfile, RepositoryError> {
        let conn = self.lock_conn()?;
        let json: Option<String> = conn
            .query_row(
                "SELECT profile_json FROM printers WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_sql_err)?;

        match json {
            Some(j) => serde_json::from_str(&j).map_err(map_serde_err),
            None => Err(RepositoryError::NotFound(format!("Printer '{id}'"))),
        }
    }

    fn list_printers(&self) -> Result<Vec<PrinterProfile>, RepositoryError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT profile_json FROM printers ORDER BY model ASC")
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(map_sql_err)?;

        let mut out = Vec::new();
        for row in rows {
            let j = row.map_err(map_sql_err)?;
            out.push(serde_json::from_str(&j).map_err(map_serde_err)?);
        }
        Ok(out)
    }

    fn delete_printer(&self, id: &str) -> Result<(), RepositoryError> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute("DELETE FROM printers WHERE id = ?1", params![id])
            .map_err(map_sql_err)?;
        if affected == 0 {
            return Err(RepositoryError::NotFound(format!("Printer '{id}'")));
        }
        Ok(())
    }
}

impl ShopRepository for SqliteStore {
    fn save_shop(&self, shop: &ShopProfile) -> Result<(), RepositoryError> {
        let conn = self.lock_conn()?;
        let json = serde_json::to_string(shop).map_err(map_serde_err)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO shop_settings (id, shop_json, updated_at)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET
                shop_json = excluded.shop_json,
                updated_at = excluded.updated_at",
            params![json, now],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    fn get_shop(&self) -> Result<ShopProfile, RepositoryError> {
        let conn = self.lock_conn()?;
        let json: Option<String> = conn
            .query_row(
                "SELECT shop_json FROM shop_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_sql_err)?
            .flatten();

        match json {
            Some(j) => serde_json::from_str(&j).map_err(map_serde_err),
            None => Err(RepositoryError::NotFound("ShopProfile".into())),
        }
    }

    fn save_location(&self, location: &LocationTariffProfile) -> Result<(), RepositoryError> {
        let conn = self.lock_conn()?;
        let json = serde_json::to_string(location).map_err(map_serde_err)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO shop_settings (id, location_json, updated_at)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET
                location_json = excluded.location_json,
                updated_at = excluded.updated_at",
            params![json, now],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    fn get_location(&self) -> Result<LocationTariffProfile, RepositoryError> {
        let conn = self.lock_conn()?;
        let json: Option<String> = conn
            .query_row(
                "SELECT location_json FROM shop_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_sql_err)?
            .flatten();

        match json {
            Some(j) => serde_json::from_str(&j).map_err(map_serde_err),
            None => Err(RepositoryError::NotFound("LocationTariffProfile".into())),
        }
    }
}

impl JobRepository for SqliteStore {
    fn create_job(&self, ticket: &JobTicket, pdf_path: &str) -> Result<StoredJob, RepositoryError> {
        let conn = self.lock_conn()?;
        let id_str = ticket.job_id.to_string();
        let state_json = serde_json::to_string(&JobState::Captured).map_err(map_serde_err)?;
        let ticket_json = serde_json::to_string(ticket).map_err(map_serde_err)?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "INSERT INTO print_jobs (job_id, document_name, state, pdf_path, ticket_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![id_str, ticket.document_name, state_json, pdf_path, ticket_json, now],
        )
        .map_err(map_sql_err)?;

        Ok(StoredJob {
            ticket: ticket.clone(),
            state: JobState::Captured,
            pdf_path: pdf_path.to_string(),
            analysis: None,
            selected_printer_id: None,
            quoted_price: None,
            currency: None,
        })
    }

    fn get_job(&self, job_id: Uuid) -> Result<StoredJob, RepositoryError> {
        let conn = self.lock_conn()?;
        let id_str = job_id.to_string();
        let row = conn
            .query_row(
                "SELECT state, pdf_path, ticket_json, analysis_json, selected_printer_id, quoted_price, currency
                 FROM print_jobs WHERE job_id = ?1",
                params![id_str],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<f64>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(map_sql_err)?;

        let Some((state_s, pdf_path, ticket_s, analysis_s, printer_id, price, currency)) = row else {
            return Err(RepositoryError::NotFound(format!("Job '{job_id}'")));
        };

        Ok(StoredJob {
            ticket: serde_json::from_str(&ticket_s).map_err(map_serde_err)?,
            state: serde_json::from_str(&state_s).map_err(map_serde_err)?,
            pdf_path,
            analysis: analysis_s
                .map(|s| serde_json::from_str(&s))
                .transpose()
                .map_err(map_serde_err)?,
            selected_printer_id: printer_id,
            quoted_price: price,
            currency,
        })
    }

    fn list_jobs(&self, limit: usize) -> Result<Vec<StoredJob>, RepositoryError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT state, pdf_path, ticket_json, analysis_json, selected_printer_id, quoted_price, currency
                 FROM print_jobs ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(map_sql_err)?;

        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<f64>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            })
            .map_err(map_sql_err)?;

        let mut out = Vec::new();
        for row in rows {
            let (state_s, pdf_path, ticket_s, analysis_s, printer_id, price, currency) =
                row.map_err(map_sql_err)?;
            out.push(StoredJob {
                ticket: serde_json::from_str(&ticket_s).map_err(map_serde_err)?,
                state: serde_json::from_str(&state_s).map_err(map_serde_err)?,
                pdf_path,
                analysis: analysis_s
                    .map(|s| serde_json::from_str(&s))
                    .transpose()
                    .map_err(map_serde_err)?,
                selected_printer_id: printer_id,
                quoted_price: price,
                currency,
            });
        }
        Ok(out)
    }

    fn save_analysis(&self, job_id: Uuid, analysis: &JobAnalysis) -> Result<(), RepositoryError> {
        let conn = self.lock_conn()?;
        let id_str = job_id.to_string();
        let analysis_json = serde_json::to_string(analysis).map_err(map_serde_err)?;
        let now = Utc::now().to_rfc3339();
        let affected = conn
            .execute(
                "UPDATE print_jobs SET analysis_json = ?1, updated_at = ?2 WHERE job_id = ?3",
                params![analysis_json, now, id_str],
            )
            .map_err(map_sql_err)?;
        if affected == 0 {
            return Err(RepositoryError::NotFound(format!("Job '{job_id}'")));
        }
        Ok(())
    }

    fn transition_state(
        &self,
        job_id: Uuid,
        next: JobState,
        selected_printer_id: Option<&str>,
        quoted_price: Option<f64>,
        currency: Option<&str>,
    ) -> Result<(), RepositoryError> {
        let conn = self.lock_conn()?;
        let id_str = job_id.to_string();
        let current_s: Option<String> = conn
            .query_row(
                "SELECT state FROM print_jobs WHERE job_id = ?1",
                params![id_str],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql_err)?;

        let Some(current_s) = current_s else {
            return Err(RepositoryError::NotFound(format!("Job '{job_id}'")));
        };
        let current: JobState = serde_json::from_str(&current_s).map_err(map_serde_err)?;
        if !current.can_transition_to(next) {
            return Err(RepositoryError::InvalidStateTransition {
                from: current,
                to: next,
            });
        }

        let next_s = serde_json::to_string(&next).map_err(map_serde_err)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE print_jobs
             SET state = ?1,
                 selected_printer_id = COALESCE(?2, selected_printer_id),
                 quoted_price = COALESCE(?3, quoted_price),
                 currency = COALESCE(?4, currency),
                 updated_at = ?5
             WHERE job_id = ?6",
            params![next_s, selected_printer_id, quoted_price, currency, now, id_str],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    fn purge_expired_jobs(
        &self,
        older_than_hours: i64,
        preview_root: &Path,
    ) -> Result<usize, RepositoryError> {
        let cutoff = (Utc::now() - chrono::Duration::hours(older_than_hours)).to_rfc3339();
        let completed_s = serde_json::to_string(&JobState::Completed).map_err(map_serde_err)?;
        let failed_s = serde_json::to_string(&JobState::Failed).map_err(map_serde_err)?;

        let targets: Vec<(String, String)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn
                .prepare(
                    "SELECT job_id, pdf_path FROM print_jobs
                     WHERE state IN (?1, ?2) AND updated_at <= ?3",
                )
                .map_err(map_sql_err)?;
            let rows = stmt
                .query_map(params![completed_s, failed_s, cutoff], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(map_sql_err)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(map_sql_err)?);
            }
            out
        };

        self.remove_job_targets(&targets, preview_root)?;
        Ok(targets.len())
    }

    fn delete_job(&self, job_id: Uuid, preview_root: &Path) -> Result<(), RepositoryError> {
        let id_str = job_id.to_string();
        let targets: Vec<(String, String)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn
                .prepare("SELECT job_id, pdf_path FROM print_jobs WHERE job_id = ?1")
                .map_err(map_sql_err)?;
            let rows = stmt
                .query_map(params![id_str], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(map_sql_err)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(map_sql_err)?);
            }
            out
        };
        if targets.is_empty() {
            return Err(RepositoryError::NotFound(format!("Job {job_id}")));
        }
        self.remove_job_targets(&targets, preview_root)
    }

    fn clear_jobs(&self, only_finished: bool, preview_root: &Path) -> Result<usize, RepositoryError> {
        let targets: Vec<(String, String)> = {
            let conn = self.lock_conn()?;
            let mut out = Vec::new();
            if only_finished {
                let completed_s = serde_json::to_string(&JobState::Completed).map_err(map_serde_err)?;
                let failed_s = serde_json::to_string(&JobState::Failed).map_err(map_serde_err)?;
                let mut stmt = conn
                    .prepare("SELECT job_id, pdf_path FROM print_jobs WHERE state IN (?1, ?2)")
                    .map_err(map_sql_err)?;
                let rows = stmt
                    .query_map(params![completed_s, failed_s], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    })
                    .map_err(map_sql_err)?;
                for row in rows {
                    out.push(row.map_err(map_sql_err)?);
                }
            } else {
                let mut stmt = conn
                    .prepare("SELECT job_id, pdf_path FROM print_jobs")
                    .map_err(map_sql_err)?;
                let rows = stmt
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                    .map_err(map_sql_err)?;
                for row in rows {
                    out.push(row.map_err(map_sql_err)?);
                }
            }
            out
        };
        self.remove_job_targets(&targets, preview_root)?;
        Ok(targets.len())
    }
}

impl SqliteStore {
    fn remove_job_targets(
        &self,
        targets: &[(String, String)],
        preview_root: &Path,
    ) -> Result<(), RepositoryError> {
        for (job_id, pdf_path) in targets {
            let _ = std::fs::remove_file(pdf_path);
            let _ = std::fs::remove_dir_all(preview_root.join(job_id));
            let conn = self.lock_conn()?;
            conn.execute("DELETE FROM print_jobs WHERE job_id = ?1", params![job_id])
                .map_err(map_sql_err)?;
        }
        Ok(())
    }
}

impl CalibrationRepository for SqliteStore {
    fn record_calibration(
        &self,
        printer_id: &str,
        channel: ColorChannel,
        old_alpha: f64,
        new_alpha: f64,
        actual_consumed: f64,
        estimated_consumed: f64,
    ) -> Result<CalibrationRecord, RepositoryError> {
        let mut printer = self.get_printer(printer_id)?;
        for c in &mut printer.consumables {
            if c.channel == channel {
                c.calibration_alpha.value = new_alpha;
                c.calibration_alpha.source = ProvenanceSource::Calibrated;
                c.calibration_alpha.confidence = 0.90;
            }
        }
        self.save_printer(&printer)?;

        let conn = self.lock_conn()?;
        let now = Utc::now();
        let now_s = now.to_rfc3339();
        let ch_s = channel_to_str(channel);
        conn.execute(
            "INSERT INTO calibration_history
             (printer_id, channel, old_alpha, new_alpha, actual_consumed, estimated_consumed, recorded_at, rolled_back)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
            params![
                printer_id,
                ch_s,
                old_alpha,
                new_alpha,
                actual_consumed,
                estimated_consumed,
                now_s
            ],
        )
        .map_err(map_sql_err)?;
        let id = conn.last_insert_rowid();

        Ok(CalibrationRecord {
            id,
            printer_id: printer_id.to_string(),
            channel,
            old_alpha,
            new_alpha,
            actual_consumed,
            estimated_consumed,
            recorded_at: now,
            rolled_back: false,
        })
    }

    fn list_calibration_history(
        &self,
        printer_id: &str,
    ) -> Result<Vec<CalibrationRecord>, RepositoryError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, printer_id, channel, old_alpha, new_alpha, actual_consumed, estimated_consumed, recorded_at, rolled_back
                 FROM calibration_history WHERE printer_id = ?1 ORDER BY id DESC",
            )
            .map_err(map_sql_err)?;

        let rows = stmt
            .query_map(params![printer_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, f64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            })
            .map_err(map_sql_err)?;

        let mut out = Vec::new();
        for row in rows {
            let (id, pid, ch_s, old_a, new_a, act, est, rec_s, rb) = row.map_err(map_sql_err)?;
            let recorded_at = DateTime::parse_from_rfc3339(&rec_s)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?
                .with_timezone(&Utc);
            out.push(CalibrationRecord {
                id,
                printer_id: pid,
                channel: str_to_channel(&ch_s)?,
                old_alpha: old_a,
                new_alpha: new_a,
                actual_consumed: act,
                estimated_consumed: est,
                recorded_at,
                rolled_back: rb != 0,
            });
        }
        Ok(out)
    }

    fn rollback_last_calibration(
        &self,
        printer_id: &str,
        channel: ColorChannel,
    ) -> Result<CalibrationRecord, RepositoryError> {
        let ch_s = channel_to_str(channel);
        let target = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT id, old_alpha, new_alpha, actual_consumed, estimated_consumed, recorded_at
                 FROM calibration_history
                 WHERE printer_id = ?1 AND channel = ?2 AND rolled_back = 0
                 ORDER BY id DESC LIMIT 1",
                params![printer_id, ch_s],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, f64>(2)?,
                        r.get::<_, f64>(3)?,
                        r.get::<_, f64>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(map_sql_err)?
        };

        let Some((id, old_alpha, new_alpha, actual_consumed, estimated_consumed, rec_s)) = target else {
            return Err(RepositoryError::NotFound(format!(
                "Active calibration record for '{printer_id}' ({ch_s})"
            )));
        };

        let mut printer = self.get_printer(printer_id)?;
        for c in &mut printer.consumables {
            if c.channel == channel {
                c.calibration_alpha.value = old_alpha;
            }
        }
        self.save_printer(&printer)?;

        {
            let conn = self.lock_conn()?;
            conn.execute(
                "UPDATE calibration_history SET rolled_back = 1 WHERE id = ?1",
                params![id],
            )
            .map_err(map_sql_err)?;
        }

        let recorded_at = DateTime::parse_from_rfc3339(&rec_s)
            .map_err(|e| RepositoryError::Storage(e.to_string()))?
            .with_timezone(&Utc);

        Ok(CalibrationRecord {
            id,
            printer_id: printer_id.to_string(),
            channel,
            old_alpha,
            new_alpha,
            actual_consumed,
            estimated_consumed,
            recorded_at,
            rolled_back: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spci_core::{
        ConsumableProfile, PowerProfile, PricingPolicy, QualityMode, TrackedValue, WearComponent,
    };

    fn sample_printer() -> PrinterProfile {
        PrinterProfile {
            id: "epson-l3250".into(),
            manufacturer: "Epson".into(),
            model: "EcoTank L3250".into(),
            windows_queue_name: Some("Epson L3250".into()),
            supports_color: true,
            supports_duplex: false,
            rated_ppm: 10.0,
            purchase_price: 14_000.0,
            residual_value: 1_500.0,
            useful_life_months: 36,
            expected_monthly_pages: 3000,
            monthly_fixed_maintenance_budget: 150.0,
            consumables: vec![ConsumableProfile {
                id: "K".into(),
                channel: ColorChannel::Black,
                purchase_price: 350.0,
                capacity: 65.0,
                capacity_unit: "ml".into(),
                rated_yield_pages: 4500,
                calibration_alpha: TrackedValue::new(1.0, "ratio", ProvenanceSource::Estimated, 0.7),
            }],
            wear_components: vec![WearComponent {
                name: "MaintBox".into(),
                replacement_cost: 600.0,
                expected_life_pages: 15000,
            }],
            power: PowerProfile {
                active_watts: TrackedValue::new(12.0, "W", ProvenanceSource::ManufacturerRated, 0.85),
                idle_watts: TrackedValue::new(4.5, "W", ProvenanceSource::ManufacturerRated, 0.85),
                warmup_watts: TrackedValue::new(12.0, "W", ProvenanceSource::Estimated, 0.7),
                warmup_seconds: 1.0,
            },
            draft_multiplier: 0.75,
            normal_multiplier: 1.0,
            high_multiplier: 1.35,
        }
    }

    #[test]
    fn printer_and_shop_roundtrip() {
        let store = SqliteStore::open_in_memory().unwrap();
        let printer = sample_printer();
        store.save_printer(&printer).unwrap();
        let fetched = store.get_printer("epson-l3250").unwrap();
        assert_eq!(fetched.model, "EcoTank L3250");
        assert_eq!(store.list_printers().unwrap().len(), 1);

        let shop = ShopProfile {
            shop_name: "NITRROSO Print Lab".into(),
            monthly_shop_overhead: 4000.0,
            expected_monthly_jobs: 800,
            expected_monthly_pages: 20_000,
            handling_cost_per_job: 0.50,
            setup_cost_per_job: 0.0,
            paper_cost_per_sheet: 0.45,
            paper_gsm: 75,
            paper_packet_price: 225.0,
            sheets_per_packet: 500,
            paper_wastage_ratio: 0.02,
            pricing_policy: PricingPolicy::Margin,
            margin_or_markup: 0.25,
            tax_rate: 0.18,
            volume_discount_floor: 0.75,
            volume_discount_decay: 0.008,
        };
        store.save_shop(&shop).unwrap();
        assert_eq!(store.get_shop().unwrap().shop_name, "NITRROSO Print Lab");
    }

    #[test]
    fn job_state_machine_prevents_invalid_and_duplicate_dispatch() {
        let store = SqliteStore::open_in_memory().unwrap();
        let ticket = JobTicket {
            job_id: Uuid::new_v4(),
            document_name: "lab_report.pdf".into(),
            copies: 1,
            duplex: false,
            requested_color: false,
            quality_mode: QualityMode::Normal,
            paper_size: "A4".into(),
            captured_at: Utc::now(),
        };
        store.create_job(&ticket, "./captured_jobs/lab_report.pdf").unwrap();

        // Cannot jump directly from Captured -> Dispatched
        let err = store
            .transition_state(ticket.job_id, JobState::Dispatched, None, None, None)
            .unwrap_err();
        assert!(matches!(err, RepositoryError::InvalidStateTransition { .. }));

        // Valid chain: Captured -> Analysed -> Quoted -> Approved -> Dispatched -> Completed
        store.transition_state(ticket.job_id, JobState::Analysed, None, None, None).unwrap();
        store
            .transition_state(ticket.job_id, JobState::Quoted, Some("epson-l3250"), Some(15.5), Some("INR"))
            .unwrap();
        store.transition_state(ticket.job_id, JobState::Approved, None, None, None).unwrap();
        store.transition_state(ticket.job_id, JobState::Dispatched, None, None, None).unwrap();

        // Duplicate dispatch must be rejected
        let dup = store
            .transition_state(ticket.job_id, JobState::Dispatched, None, None, None)
            .unwrap_err();
        assert!(matches!(dup, RepositoryError::InvalidStateTransition { .. }));
    }

    #[test]
    fn calibration_updates_printer_and_supports_rollback() {
        let store = SqliteStore::open_in_memory().unwrap();
        store.save_printer(&sample_printer()).unwrap();

        let rec = store
            .record_calibration("epson-l3250", ColorChannel::Black, 1.0, 1.15, 57.5, 50.0)
            .unwrap();
        assert!(!rec.rolled_back);

        let updated = store.get_printer("epson-l3250").unwrap();
        assert!((updated.consumables[0].calibration_alpha.value - 1.15).abs() < 1e-6);
        assert_eq!(updated.consumables[0].calibration_alpha.source, ProvenanceSource::Calibrated);

        let rolled = store
            .rollback_last_calibration("epson-l3250", ColorChannel::Black)
            .unwrap();
        assert!(rolled.rolled_back);

        let restored = store.get_printer("epson-l3250").unwrap();
        assert!((restored.consumables[0].calibration_alpha.value - 1.0).abs() < 1e-6);
    }

    #[test]
    fn clear_jobs_removes_finished_or_all_jobs() {
        let store = SqliteStore::open_in_memory().unwrap();
        let preview_root = std::env::temp_dir().join("spci_clear_test");
        let make_ticket = |name: &str| JobTicket {
            job_id: Uuid::new_v4(),
            document_name: name.into(),
            copies: 1,
            duplex: false,
            requested_color: false,
            quality_mode: QualityMode::Normal,
            paper_size: "A4".into(),
            captured_at: Utc::now(),
        };

        let t1 = make_ticket("pending.pdf");
        let t2 = make_ticket("done.pdf");
        store.create_job(&t1, "./nonexistent_1.pdf").unwrap();
        store.create_job(&t2, "./nonexistent_2.pdf").unwrap();
        store.transition_state(t2.job_id, JobState::Failed, None, None, None).unwrap();

        assert_eq!(store.clear_jobs(true, &preview_root).unwrap(), 1);
        assert_eq!(store.list_jobs(10).unwrap().len(), 1);
        assert_eq!(store.clear_jobs(false, &preview_root).unwrap(), 1);
        assert!(store.list_jobs(10).unwrap().is_empty());
    }
}
