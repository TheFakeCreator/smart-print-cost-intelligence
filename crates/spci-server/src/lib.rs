use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};
use spci_core::{
    analyze_pdf_file, calculate_quote, calibrate_alpha, CalibrationRepository, ColorChannel,
    ConsumableProfile, CostBreakdown, DispatchOptions, JobRepository, JobState, LocationTariffProfile,
    PowerProfile, PricingPolicy, PrintDispatcher, PrinterProfile, PrinterRepository,
    ProvenanceSource, QualityMode, ShopProfile, ShopRepository, StoredJob, TrackedValue,
    WearComponent,
};
use spci_ipp::CapturedJobEvent;
use spci_store::SqliteStore;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tracing::{info, warn};
use uuid::Uuid;

const UI_HTML: &str = include_str!("../ui/index.html");

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<SqliteStore>,
    pub dispatcher: Arc<dyn PrintDispatcher>,
    pub preview_dir: PathBuf,
    pub events_tx: broadcast::Sender<String>,
    pub window_cmd_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
    pub capture_dir: Option<PathBuf>,
    pub cap_tx: Option<tokio::sync::mpsc::UnboundedSender<CapturedJobEvent>>,
}

#[derive(Debug, Serialize)]
pub struct ComparisonOption {
    pub printer_id: String,
    pub printer_model: String,
    pub windows_queue_name: Option<String>,
    pub quality_mode: QualityMode,
    pub supports_color: bool,
    pub supports_duplex: bool,
    pub breakdown: CostBreakdown,
}

#[derive(Debug, Serialize)]
pub struct JobDetailResponse {
    pub job: StoredJob,
    pub preview_urls: Vec<String>,
    pub comparisons: Vec<ComparisonOption>,
}

#[derive(Debug, Deserialize)]
pub struct ApproveRequest {
    pub printer_id: String,
    pub quality_mode: QualityMode,
    pub copies: Option<u32>,
    pub duplex: Option<bool>,
    pub allow_grayscale_fallback: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CalibrateRequest {
    pub printer_id: String,
    pub channel: ColorChannel,
    pub actual_consumed: f64,
    pub estimated_consumed: f64,
    pub lambda: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct RollbackRequest {
    pub printer_id: String,
    pub channel: ColorChannel,
}

pub fn seed_defaults_if_empty(store: &SqliteStore) {
    if store.get_shop().is_err() {
        let _ = store.save_shop(&ShopProfile {
            shop_name: "Smart Print Shop".into(),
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
            pricing_policy: PricingPolicy::Margin,
            margin_or_markup: 0.25,
            tax_rate: 0.18,
            volume_discount_floor: 0.75,
            volume_discount_decay: 0.008,
        });
    }
    if store.get_location().is_err() {
        let _ = store.save_location(&LocationTariffProfile {
            region: "Raipur, CG".into(),
            currency: "INR".into(),
            tariff_per_kwh: TrackedValue::new(8.0, "INR/kWh", ProvenanceSource::Manual, 0.9),
        });
    }
    if store.list_printers().map(|p| p.is_empty()).unwrap_or(true) {
        let _ = store.save_printer(&default_mono_printer());
        let _ = store.save_printer(&default_color_printer());
    }
}

pub async fn run_unified_server(
    http_addr: SocketAddr,
    ipp_addr: SocketAddr,
    db_path: PathBuf,
    capture_dir: PathBuf,
    dispatcher: Arc<dyn PrintDispatcher>,
) -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind(http_addr).await?;
    run_unified_server_with_listener(listener, ipp_addr, db_path, capture_dir, dispatcher, None).await
}

pub async fn run_unified_server_with_listener(
    listener: tokio::net::TcpListener,
    ipp_addr: SocketAddr,
    db_path: PathBuf,
    capture_dir: PathBuf,
    dispatcher: Arc<dyn PrintDispatcher>,
    window_cmd_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let store = Arc::new(SqliteStore::open(&db_path)?);
    seed_defaults_if_empty(&store);

    let preview_dir = capture_dir.join("previews");
    std::fs::create_dir_all(&preview_dir)?;

    let (cap_tx, mut cap_rx) = tokio::sync::mpsc::unbounded_channel::<CapturedJobEvent>();
    let (events_tx, _) = broadcast::channel::<String>(64);

    let state = AppState {
        store: Arc::clone(&store),
        dispatcher,
        preview_dir: preview_dir.clone(),
        events_tx: events_tx.clone(),
        window_cmd_tx: window_cmd_tx.clone(),
        capture_dir: Some(capture_dir.clone()),
        cap_tx: Some(cap_tx.clone()),
    };

    // Background worker: Captured -> Analysed -> Quoted + SSE broadcast
    let worker_store = Arc::clone(&store);
    let worker_events = events_tx.clone();
    let worker_previews = preview_dir.clone();
    let worker_win_cmd = window_cmd_tx;
    tokio::spawn(async move {
        while let Some(ev) = cap_rx.recv().await {
            let pdf_str = ev.pdf_path.display().to_string();
            if let Err(e) = worker_store.create_job(&ev.ticket, &pdf_str) {
                warn!("Failed to store captured job: {e}");
                continue;
            }
            // Pop open desktop window & notify UI immediately before heavy PDF rasterization
            if let Some(tx) = &worker_win_cmd {
                let _ = tx.send("show".to_string());
            }
            let _ = worker_events.send(ev.ticket.job_id.to_string());

            let job_preview_dir = worker_previews.join(ev.ticket.job_id.to_string());
            let pdf_path = ev.pdf_path.clone();
            let analysis_res = tokio::task::spawn_blocking(move || {
                analyze_pdf_file(&pdf_path, Some(&job_preview_dir), 120)
            })
            .await;

            match analysis_res {
                Ok(Ok(analysis)) => {
                    let _ = worker_store.save_analysis(ev.ticket.job_id, &analysis);
                    let _ = worker_store.transition_state(
                        ev.ticket.job_id,
                        JobState::Analysed,
                        None,
                        None,
                        None,
                    );
                    let _ = worker_store.transition_state(
                        ev.ticket.job_id,
                        JobState::Quoted,
                        None,
                        None,
                        None,
                    );
                }
                Ok(Err(e)) => {
                    warn!("PDF analysis failed for {}: {e}", ev.ticket.job_id);
                    let _ = worker_store.transition_state(
                        ev.ticket.job_id,
                        JobState::Failed,
                        None,
                        None,
                        None,
                    );
                }
                Err(e) => {
                    warn!("PDF analysis task panicked for {}: {e}", ev.ticket.job_id);
                    let _ = worker_store.transition_state(
                        ev.ticket.job_id,
                        JobState::Failed,
                        None,
                        None,
                        None,
                    );
                }
            }
            let _ = worker_events.send(ev.ticket.job_id.to_string());
        }
    });

    // Spawn Local IPP Virtual Printer
    let ipp_capture = capture_dir.clone();
    tokio::spawn(async move {
        if let Err(e) = spci_ipp::run_ipp_server_with_events(ipp_addr, ipp_capture, Some(cap_tx)).await {
            warn!("IPP server stopped: {e}");
        }
    });

    let http_addr = listener.local_addr()?;
    let app = api_router(state);
    info!("Smart Print Dashboard UI & API ready at http://{http_addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

pub fn api_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(|| async { Html(UI_HTML) }))
        .route("/api/events", get(sse_events))
        .route("/api/jobs", get(list_jobs).delete(clear_jobs))
        .route("/api/jobs/upload", post(upload_pdf_job))
        .route("/api/jobs/{id}", get(get_job_detail).delete(delete_job))
        .route("/api/jobs/{id}/approve", post(approve_job))
        .route("/api/jobs/{id}/cancel", post(cancel_job))
        .route("/api/printers", get(list_printers).post(save_printer))
        .route("/api/windows-printers", get(list_windows_printers))
        .route("/api/windows-printers/properties", post(open_windows_printer_properties))
        .route("/api/shop", get(get_shop).put(save_shop))
        .route("/api/location", put(save_location))
        .route("/api/tariffs", get(list_tariff_presets))
        .route("/api/printer-presets", get(list_printer_presets))
        .route("/api/version", get(get_version))
        .route("/api/update/install", post(install_update))
        .route("/api/calibrate", post(calibrate_printer))
        .route("/api/calibrate/rollback", post(rollback_calibration))
        .route("/api/window/{cmd}", post(handle_window_cmd))
        .route("/previews/{job_id}/{file}", get(serve_preview))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' https://api.github.com;",
        ),
    );
    res
}

async fn handle_window_cmd(
    State(state): State<AppState>,
    AxumPath(cmd): AxumPath<String>,
) -> impl IntoResponse {
    info!("Window command received over HTTP: {cmd}");
    if let Some(tx) = &state.window_cmd_tx {
        let _ = tx.send(cmd);
    }
    StatusCode::OK
}

async fn sse_events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(job_id) => Some(Ok(Event::default().event("job_captured").data(job_id))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn list_jobs(State(state): State<AppState>) -> impl IntoResponse {
    match state.store.list_jobs(50) {
        Ok(jobs) => (StatusCode::OK, Json(jobs)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct DetailQuery {
    copies: Option<u32>,
    duplex: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct ClearJobsQuery {
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UploadQuery {
    name: Option<String>,
}

async fn clear_jobs(
    State(state): State<AppState>,
    Query(q): Query<ClearJobsQuery>,
) -> impl IntoResponse {
    let only_finished = q.scope.as_deref() != Some("all");
    match state.store.clear_jobs(only_finished, &state.preview_dir) {
        Ok(removed) => (StatusCode::OK, Json(serde_json::json!({ "removed": removed }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn delete_job(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<Uuid>,
) -> impl IntoResponse {
    match state.store.delete_job(id, &state.preview_dir) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

async fn upload_pdf_job(
    State(state): State<AppState>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> impl IntoResponse {
    if body.is_empty() || !body.starts_with(b"%PDF-") {
        return (StatusCode::BAD_REQUEST, "Invalid or empty PDF payload").into_response();
    }
    let (Some(capture_dir), Some(cap_tx)) = (&state.capture_dir, &state.cap_tx) else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Upload pipeline unavailable").into_response();
    };
    if let Err(e) = std::fs::create_dir_all(capture_dir) {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    let job_id = Uuid::new_v4();
    let pdf_path = capture_dir.join(format!("{job_id}.pdf"));
    if let Err(e) = std::fs::write(&pdf_path, &body) {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    let doc_name = q
        .name
        .map(|s| {
            s.chars()
                .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
                .take(200)
                .collect::<String>()
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Uploaded Document.pdf".into());
    let ticket = spci_core::JobTicket {
        job_id,
        document_name: doc_name,
        copies: 1,
        duplex: false,
        requested_color: true,
        quality_mode: QualityMode::Normal,
        paper_size: "A4".into(),
        captured_at: chrono::Utc::now(),
    };
    if let Err(e) = cap_tx.send(CapturedJobEvent { ticket, pdf_path }) {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    (StatusCode::ACCEPTED, Json(serde_json::json!({ "job_id": job_id }))).into_response()
}

async fn get_job_detail(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<Uuid>,
    Query(q): Query<DetailQuery>,
) -> impl IntoResponse {
    let job = match state.store.get_job(id) {
        Ok(j) => j,
        Err(e) => return (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    };

    let shop = match state.store.get_shop() {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let loc = match state.store.get_location() {
        Ok(l) => l,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let printers = state.store.list_printers().unwrap_or_default();

    let mut preview_urls = Vec::new();
    let p_dir = state.preview_dir.join(id.to_string());
    if let Ok(entries) = std::fs::read_dir(&p_dir) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".png"))
            .collect();
        names.sort();
        for name in names {
            preview_urls.push(format!("/previews/{id}/{name}"));
        }
    }

    let mut comparisons = Vec::new();
    if let Some(analysis) = &job.analysis {
        for printer in &printers {
            for q_mode in [QualityMode::Draft, QualityMode::Normal, QualityMode::High] {
                let mut t = job.ticket.clone();
                t.quality_mode = q_mode;
                if let Some(c) = q.copies {
                    t.copies = c.max(1);
                }
                if let Some(d) = q.duplex {
                    t.duplex = d;
                }
                if let Ok(breakdown) = calculate_quote(&t, analysis, printer, &shop, &loc, true) {
                    comparisons.push(ComparisonOption {
                        printer_id: printer.id.clone(),
                        printer_model: printer.model.clone(),
                        windows_queue_name: printer.windows_queue_name.clone(),
                        quality_mode: q_mode,
                        supports_color: printer.supports_color,
                        supports_duplex: printer.supports_duplex,
                        breakdown,
                    });
                }
            }
        }
        comparisons.sort_by(|a, b| {
            a.breakdown
                .final_price
                .partial_cmp(&b.breakdown.final_price)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    (
        StatusCode::OK,
        Json(JobDetailResponse {
            job,
            preview_urls,
            comparisons,
        }),
    )
        .into_response()
}

async fn approve_job(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<Uuid>,
    Json(req): Json<ApproveRequest>,
) -> impl IntoResponse {
    let job = match state.store.get_job(id) {
        Ok(j) => j,
        Err(e) => return (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    };
    let printer = match state.store.get_printer(&req.printer_id) {
        Ok(p) => p,
        Err(e) => return (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    };

    let Some(analysis) = &job.analysis else {
        return (StatusCode::BAD_REQUEST, "Job has not been analysed yet").into_response();
    };
    let shop = match state.store.get_shop() {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let loc = match state.store.get_location() {
        Ok(l) => l,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };

    let mut ticket = job.ticket.clone();
    ticket.quality_mode = req.quality_mode;
    if let Some(c) = req.copies {
        ticket.copies = c.max(1);
    }
    if let Some(d) = req.duplex {
        ticket.duplex = d;
    }

    let quote = match calculate_quote(
        &ticket,
        analysis,
        &printer,
        &shop,
        &loc,
        req.allow_grayscale_fallback.unwrap_or(true),
    ) {
        Ok(q) => q,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };

    if let Err(e) = state.store.transition_state(
        id,
        JobState::Approved,
        Some(&printer.id),
        Some(quote.final_price),
        Some(&quote.currency),
    ) {
        return (StatusCode::CONFLICT, e.to_string()).into_response();
    }

    let target_queue = printer
        .windows_queue_name
        .clone()
        .unwrap_or_else(|| printer.model.clone());

    let opts = DispatchOptions {
        doc_title: ticket.document_name.clone(),
        copies: ticket.copies,
        duplex: ticket.duplex && printer.supports_duplex,
        color: ticket.requested_color && printer.supports_color,
    };

    match state
        .dispatcher
        .dispatch_pdf(&target_queue, std::path::Path::new(&job.pdf_path), &opts)
    {
        Ok(receipt) => {
            let _ = state.store.transition_state(id, JobState::Dispatched, None, None, None);
            let _ = state.store.transition_state(id, JobState::Completed, None, None, None);
            let _ = state.events_tx.send(id.to_string());
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "status": "dispatched",
                    "spooler_job_id": receipt.spooler_job_id,
                    "pages_printed": receipt.pages_printed,
                    "final_price": quote.final_price,
                    "currency": quote.currency,
                })),
            )
                .into_response()
        }
        Err(e) => {
            let _ = state.store.transition_state(id, JobState::Failed, None, None, None);
            let _ = state.events_tx.send(id.to_string());
            (StatusCode::BAD_GATEWAY, format!("Dispatch failed: {e}")).into_response()
        }
    }
}

async fn cancel_job(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<Uuid>,
) -> impl IntoResponse {
    match state.store.transition_state(id, JobState::Failed, None, None, None) {
        Ok(()) => {
            let _ = state.events_tx.send(id.to_string());
            StatusCode::OK.into_response()
        }
        Err(e) => (StatusCode::CONFLICT, e.to_string()).into_response(),
    }
}

async fn list_printers(State(state): State<AppState>) -> impl IntoResponse {
    match state.store.list_printers() {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn save_printer(
    State(state): State<AppState>,
    Json(printer): Json<PrinterProfile>,
) -> impl IntoResponse {
    match state.store.save_printer(&printer) {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PrinterPropertiesRequest {
    pub printer_name: String,
}

async fn open_windows_printer_properties(
    Json(req): Json<PrinterPropertiesRequest>,
) -> impl IntoResponse {
    match spci_win::open_printer_properties(&req.printer_name) {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn list_windows_printers() -> impl IntoResponse {
    match spci_win::list_printers() {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn get_shop(State(state): State<AppState>) -> impl IntoResponse {
    let shop = state.store.get_shop().ok();
    let loc = state.store.get_location().ok();
    Json(serde_json::json!({ "shop": shop, "location": loc }))
}

async fn save_shop(
    State(state): State<AppState>,
    Json(shop): Json<ShopProfile>,
) -> impl IntoResponse {
    match state.store.save_shop(&shop) {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn save_location(
    State(state): State<AppState>,
    Json(location): Json<LocationTariffProfile>,
) -> impl IntoResponse {
    match state.store.save_location(&location) {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn list_tariff_presets() -> impl IntoResponse {
    Json(spci_core::default_tariff_presets())
}

async fn list_printer_presets() -> impl IntoResponse {
    Json(spci_core::default_printer_presets())
}

#[derive(Debug, Serialize)]
struct VersionInfo {
    current_version: &'static str,
    repo: &'static str,
    os: &'static str,
    arch: &'static str,
}

async fn get_version() -> impl IntoResponse {
    Json(VersionInfo {
        current_version: env!("CARGO_PKG_VERSION"),
        repo: "TheFakeCreator/smart-print-cost-intelligence",
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    })
}

#[derive(Debug, Deserialize)]
struct UpdateInstallRequest {
    download_url: String,
}

async fn install_update(Json(req): Json<UpdateInstallRequest>) -> impl IntoResponse {
    const ALLOWED_PREFIX: &str =
        "https://github.com/TheFakeCreator/smart-print-cost-intelligence/releases/";
    if !req.download_url.starts_with(ALLOWED_PREFIX) {
        return (
            StatusCode::BAD_REQUEST,
            "Invalid update URL: must originate from official repository releases",
        )
            .into_response();
    }

    let url = req.download_url;
    tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        {
            if url.ends_with(".exe") {
                let ps_script = format!(
                    "$ProgressPreference='SilentlyContinue'; $out=Join-Path $env:TEMP 'SmartPrintSetup.exe'; Invoke-WebRequest -Uri '{}' -OutFile $out -UseBasicParsing; Start-Process -FilePath $out",
                    url.replace('\'', "''")
                );
                let _ = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
                    .spawn();
            } else {
                let _ = std::process::Command::new("cmd")
                    .args(["/C", "start", "", &url])
                    .spawn();
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(&url).spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "status": "downloading_and_launching" })),
    )
        .into_response()
}

async fn calibrate_printer(
    State(state): State<AppState>,
    Json(req): Json<CalibrateRequest>,
) -> impl IntoResponse {
    let printer = match state.store.get_printer(&req.printer_id) {
        Ok(p) => p,
        Err(e) => return (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    };
    let old_alpha = printer
        .consumables
        .iter()
        .find(|c| c.channel == req.channel)
        .map(|c| c.calibration_alpha.value)
        .unwrap_or(1.0);
    let new_alpha = calibrate_alpha(
        old_alpha,
        req.actual_consumed,
        req.estimated_consumed,
        req.lambda.unwrap_or(0.5),
    );
    match state.store.record_calibration(
        &req.printer_id,
        req.channel,
        old_alpha,
        new_alpha,
        req.actual_consumed,
        req.estimated_consumed,
    ) {
        Ok(rec) => (StatusCode::OK, Json(rec)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn rollback_calibration(
    State(state): State<AppState>,
    Json(req): Json<RollbackRequest>,
) -> impl IntoResponse {
    match state
        .store
        .rollback_last_calibration(&req.printer_id, req.channel)
    {
        Ok(rec) => (StatusCode::OK, Json(rec)).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

async fn serve_preview(
    State(state): State<AppState>,
    AxumPath((job_id, file)): AxumPath<(Uuid, String)>,
) -> impl IntoResponse {
    if file.contains("..") || file.contains('/') || file.contains('\\') || file.contains('\0') || !file.ends_with(".png") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let path = state.preview_dir.join(job_id.to_string()).join(file);
    match std::fs::read(path) {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/png")], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

fn default_mono_printer() -> PrinterProfile {
    PrinterProfile {
        id: "mono-laser".into(),
        manufacturer: "Generic".into(),
        model: "Mono Laser (B&W)".into(),
        windows_queue_name: Some("Microsoft Print to PDF".into()),
        supports_color: false,
        supports_duplex: true,
        rated_ppm: 28.0,
        purchase_price: 18_000.0,
        residual_value: 2_000.0,
        useful_life_months: 36,
        expected_monthly_pages: 5000,
        monthly_fixed_maintenance_budget: 200.0,
        consumables: vec![ConsumableProfile {
            id: "K".into(),
            channel: ColorChannel::Black,
            purchase_price: 900.0,
            capacity: 100.0,
            capacity_unit: "g".into(),
            rated_yield_pages: 2000,
            calibration_alpha: TrackedValue::new(1.0, "ratio", ProvenanceSource::Estimated, 0.7),
        }],
        wear_components: vec![WearComponent {
            name: "Drum".into(),
            replacement_cost: 1200.0,
            expected_life_pages: 12000,
        }],
        power: PowerProfile {
            active_watts: TrackedValue::new(420.0, "W", ProvenanceSource::ManufacturerRated, 0.8),
            idle_watts: TrackedValue::new(8.0, "W", ProvenanceSource::ManufacturerRated, 0.8),
            warmup_watts: TrackedValue::new(600.0, "W", ProvenanceSource::Estimated, 0.5),
            warmup_seconds: 5.0,
        },
        draft_multiplier: 0.8,
        normal_multiplier: 1.0,
        high_multiplier: 1.3,
    }
}

fn default_color_printer() -> PrinterProfile {
    let mut p = default_mono_printer();
    p.id = "color-tank".into();
    p.model = "Color InkTank".into();
    p.supports_color = true;
    p.rated_ppm = 12.0;
    p.power.active_watts = TrackedValue::new(18.0, "W", ProvenanceSource::ManufacturerRated, 0.85);
    p.power.warmup_watts = TrackedValue::new(18.0, "W", ProvenanceSource::Estimated, 0.7);
    p.power.warmup_seconds = 1.0;
    for (id, ch) in [
        ("C", ColorChannel::Cyan),
        ("M", ColorChannel::Magenta),
        ("Y", ColorChannel::Yellow),
    ] {
        p.consumables.push(ConsumableProfile {
            id: id.into(),
            channel: ch,
            purchase_price: 550.0,
            capacity: 70.0,
            capacity_unit: "ml".into(),
            rated_yield_pages: 4500,
            calibration_alpha: TrackedValue::new(1.0, "ratio", ProvenanceSource::Estimated, 0.7),
        });
    }
    p
}
