use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use spci_core::{
    DispatchOptions, DispatchReceipt, JobAnalysis, JobRepository, JobState, JobTicket,
    PageCoverage, PrintDispatcher, QualityMode, RepositoryError,
};
use spci_server::{api_router, seed_defaults_if_empty, AppState};
use spci_store::SqliteStore;
use tokio::sync::broadcast;
use tower::ServiceExt;
use uuid::Uuid;

struct MockDispatcher {
    should_fail: AtomicBool,
}

impl PrintDispatcher for MockDispatcher {
    fn dispatch_pdf(
        &self,
        _printer_name: &str,
        _pdf_path: &Path,
        _options: &DispatchOptions,
    ) -> Result<DispatchReceipt, RepositoryError> {
        if self.should_fail.load(Ordering::Relaxed) {
            return Err(RepositoryError::Storage("Simulated printer offline".into()));
        }
        Ok(DispatchReceipt {
            spooler_job_id: 999,
            pages_printed: 2,
        })
    }
}

fn setup_app(should_fail: bool) -> (axum::Router, Arc<SqliteStore>, Uuid) {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    seed_defaults_if_empty(&store);

    let job_id = Uuid::new_v4();
    let ticket = JobTicket {
        job_id,
        document_name: "contract.pdf".into(),
        copies: 1,
        duplex: false,
        requested_color: true,
        quality_mode: QualityMode::Normal,
        paper_size: "A4".into(),
        captured_at: Utc::now(),
    };
    store.create_job(&ticket, "./dummy.pdf").unwrap();
    store
        .save_analysis(
            job_id,
            &JobAnalysis {
                page_count: 2,
                color_pages: 1,
                bw_pages: 1,
                pages: vec![
                    PageCoverage {
                        page_number: 1,
                        width_mm: 210.0,
                        height_mm: 297.0,
                        is_color: false,
                        cyan: 0.0,
                        magenta: 0.0,
                        yellow: 0.0,
                        black: 0.05,
                    },
                    PageCoverage {
                        page_number: 2,
                        width_mm: 210.0,
                        height_mm: 297.0,
                        is_color: true,
                        cyan: 0.12,
                        magenta: 0.08,
                        yellow: 0.04,
                        black: 0.05,
                    },
                ],
            },
        )
        .unwrap();
    store
        .transition_state(job_id, JobState::Analysed, None, None, None)
        .unwrap();
    store
        .transition_state(job_id, JobState::Quoted, None, None, None)
        .unwrap();

    let (events_tx, _) = broadcast::channel(16);
    let state = AppState {
        store: Arc::clone(&store),
        dispatcher: Arc::new(MockDispatcher {
            should_fail: AtomicBool::new(should_fail),
        }),
        preview_dir: std::env::temp_dir().join("spci_test_previews"),
        events_tx,
        window_cmd_tx: None,
        capture_dir: None,
        cap_tx: None,
    };
    (api_router(state), store, job_id)
}

#[tokio::test]
async fn approve_dispatches_and_blocks_duplicate_approval() {
    let (app, store, job_id) = setup_app(false);

    let body = serde_json::json!({
        "printer_id": "color-tank",
        "quality_mode": "Normal"
    });
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/jobs/{job_id}/approve"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(store.get_job(job_id).unwrap().state, JobState::Completed);

    // Duplicate approve must be rejected with 409 Conflict
    let resp_dup = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/jobs/{job_id}/approve"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_dup.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn dispatch_failure_marks_job_failed() {
    let (app, store, job_id) = setup_app(true);

    let body = serde_json::json!({
        "printer_id": "color-tank",
        "quality_mode": "Normal"
    });
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/jobs/{job_id}/approve"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(store.get_job(job_id).unwrap().state, JobState::Failed);
}
