pub mod ipp_codec;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::Router;
use chrono::Utc;
use spci_core::{JobTicket, QualityMode};
use tokio::sync::Mutex;
use tracing::{info, warn};
use uuid::Uuid;

use crate::ipp_codec::*;

#[derive(Debug, Clone)]
pub struct CapturedJobEvent {
    pub ticket: JobTicket,
    pub pdf_path: PathBuf,
}

#[derive(Clone)]
struct IppServerState {
    capture_dir: PathBuf,
    printer_uri: String,
    next_job_id: Arc<AtomicU32>,
    pending_tickets: Arc<Mutex<std::collections::HashMap<i32, JobTicket>>>,
    on_capture: Option<tokio::sync::mpsc::UnboundedSender<CapturedJobEvent>>,
}

pub fn ipp_router(capture_dir: PathBuf, printer_uri: String) -> Router {
    ipp_router_with_events(capture_dir, printer_uri, None)
}

pub fn ipp_router_with_events(
    capture_dir: PathBuf,
    printer_uri: String,
    on_capture: Option<tokio::sync::mpsc::UnboundedSender<CapturedJobEvent>>,
) -> Router {
    let state = IppServerState {
        capture_dir,
        printer_uri,
        next_job_id: Arc::new(AtomicU32::new(100)),
        pending_tickets: Arc::new(Mutex::new(std::collections::HashMap::new())),
        on_capture,
    };

    Router::new()
        .route("/ipp/print", post(handle_ipp))
        .route("/", post(handle_ipp))
        .with_state(state)
}

pub async fn run_ipp_server(addr: SocketAddr, capture_dir: PathBuf) -> std::io::Result<()> {
    run_ipp_server_with_events(addr, capture_dir, None).await
}

pub async fn run_ipp_server_with_events(
    addr: SocketAddr,
    capture_dir: PathBuf,
    on_capture: Option<tokio::sync::mpsc::UnboundedSender<CapturedJobEvent>>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(&capture_dir)?;
    let printer_uri = format!("ipp://{addr}/ipp/print");
    let app = ipp_router_with_events(capture_dir, printer_uri.clone(), on_capture);

    info!("Smart Print Local IPP Virtual Printer listening on {printer_uri}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await
}

async fn handle_ipp(State(state): State<IppServerState>, body: Bytes) -> impl IntoResponse {
    let req = match parse_ipp_request(&body) {
        Ok(r) => r,
        Err(e) => {
            warn!("Malformed IPP request: {e}");
            let resp = IppResponseBuilder::new(2, 0, STATUS_CLIENT_ERROR_BAD_REQUEST, 1).finish();
            return ipp_http_response(resp);
        }
    };

    match req.operation_id {
        OP_GET_PRINTER_ATTRIBUTES => {
            let mut b = IppResponseBuilder::new(req.version_major, req.version_minor, STATUS_OK, req.request_id);
            b.begin_group(TAG_PRINTER_ATTRS);
            b.attr_str(VAL_URI, "printer-uri-supported", &state.printer_uri);
            b.attr_str(VAL_NAME_WITHOUT_LANG, "printer-name", "Smart Print");
            b.attr_str(VAL_TEXT_WITHOUT_LANG, "printer-info", "Smart Print Cost Intelligence Virtual Printer");
            b.attr_str(VAL_KEYWORD, "ipp-versions-supported", "1.1");
            b.attr_str(VAL_KEYWORD, "", "2.0");
            b.attr_str(VAL_MIME_MEDIA_TYPE, "document-format-default", "application/pdf");
            b.attr_str(VAL_MIME_MEDIA_TYPE, "document-format-supported", "application/pdf");
            b.attr_i32(VAL_ENUM, "printer-state", 3); // 3 = idle
            b.attr_str(VAL_KEYWORD, "printer-state-reasons", "none");
            b.attr_bool("printer-is-accepting-jobs", true);
            b.attr_bool("color-supported", true);
            b.attr_str(VAL_KEYWORD, "sides-default", "one-sided");
            b.attr_str(VAL_KEYWORD, "sides-supported", "one-sided");
            b.attr_str(VAL_KEYWORD, "", "two-sided-long-edge");
            b.attr_str(VAL_KEYWORD, "media-default", "iso_a4_210x297mm");
            b.attr_str(VAL_KEYWORD, "media-supported", "iso_a4_210x297mm");
            b.attr_str(VAL_KEYWORD, "", "na_letter_8.5x11in");
            ipp_http_response(b.finish())
        }
        OP_VALIDATE_JOB => {
            let b = IppResponseBuilder::new(req.version_major, req.version_minor, STATUS_OK, req.request_id);
            ipp_http_response(b.finish())
        }
        OP_CREATE_JOB => {
            let job_num = state.next_job_id.fetch_add(1, Ordering::Relaxed) as i32;
            let ticket = extract_ticket(&req);
            state.pending_tickets.lock().await.insert(job_num, ticket);

            let mut b = IppResponseBuilder::new(req.version_major, req.version_minor, STATUS_OK, req.request_id);
            b.begin_group(TAG_JOB_ATTRS);
            b.attr_i32(VAL_INTEGER, "job-id", job_num);
            b.attr_i32(VAL_ENUM, "job-state", 4); // 4 = pending-held
            ipp_http_response(b.finish())
        }
        OP_PRINT_JOB | OP_SEND_DOCUMENT => {
            let job_num = extract_i32(&req, "job-id")
                .unwrap_or_else(|| state.next_job_id.fetch_add(1, Ordering::Relaxed) as i32);

            let ticket = if let Some(existing) = state.pending_tickets.lock().await.remove(&job_num) {
                existing
            } else {
                extract_ticket(&req)
            };

            if !req.payload.is_empty() {
                match persist_captured_job(&state.capture_dir, &ticket, &req.payload) {
                    Ok(pdf_path) => {
                        info!(
                            "Captured print job {} ('{}', {} bytes)",
                            ticket.job_id,
                            ticket.document_name,
                            req.payload.len()
                        );
                        if let Some(tx) = &state.on_capture {
                            let _ = tx.send(CapturedJobEvent {
                                ticket: ticket.clone(),
                                pdf_path,
                            });
                        }
                    }
                    Err(e) => warn!("Failed to persist captured job: {e}"),
                }
            }

            let mut b = IppResponseBuilder::new(req.version_major, req.version_minor, STATUS_OK, req.request_id);
            b.begin_group(TAG_JOB_ATTRS);
            b.attr_i32(VAL_INTEGER, "job-id", job_num);
            b.attr_i32(VAL_ENUM, "job-state", 4);
            ipp_http_response(b.finish())
        }
        other => {
            warn!("Unsupported IPP operation 0x{other:04x}");
            let b = IppResponseBuilder::new(req.version_major, req.version_minor, STATUS_OK, req.request_id);
            ipp_http_response(b.finish())
        }
    }
}

fn ipp_http_response(bytes: Vec<u8>) -> impl IntoResponse {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "application/ipp".parse().unwrap());
    (StatusCode::OK, headers, bytes)
}

fn extract_str(req: &IppRequest, key: &str) -> Option<String> {
    req.attributes.get(key)?.iter().find_map(|v| match v {
        IppValue::String(s) => Some(s.clone()),
        _ => None,
    })
}

fn extract_i32(req: &IppRequest, key: &str) -> Option<i32> {
    req.attributes.get(key)?.iter().find_map(|v| match v {
        IppValue::Integer(n) | IppValue::Enum(n) => Some(*n),
        _ => None,
    })
}

fn extract_ticket(req: &IppRequest) -> JobTicket {
    let doc_name = extract_str(req, "job-name").unwrap_or_else(|| "Untitled.pdf".to_string());
    let copies = extract_i32(req, "copies").unwrap_or(1).max(1) as u32;
    let duplex = extract_str(req, "sides")
        .map(|s| s.contains("two-sided"))
        .unwrap_or(false);
    let requested_color = extract_str(req, "print-color-mode")
        .map(|s| s != "monochrome")
        .unwrap_or(true);
    let quality_mode = match extract_i32(req, "print-quality").unwrap_or(4) {
        3 => QualityMode::Draft,
        5 => QualityMode::High,
        _ => QualityMode::Normal,
    };
    let paper_size = extract_str(req, "media").unwrap_or_else(|| "A4".to_string());

    JobTicket {
        job_id: Uuid::new_v4(),
        document_name: doc_name,
        copies,
        duplex,
        requested_color,
        quality_mode,
        paper_size,
        captured_at: Utc::now(),
    }
}

fn persist_captured_job(
    capture_dir: &std::path::Path,
    ticket: &JobTicket,
    payload: &[u8],
) -> std::io::Result<PathBuf> {
    let pdf_path = capture_dir.join(format!("{}.pdf", ticket.job_id));
    let meta_path = capture_dir.join(format!("{}.json", ticket.job_id));
    std::fs::write(&pdf_path, payload)?;
    let json = serde_json::to_string_pretty(ticket).unwrap_or_default();
    std::fs::write(&meta_path, json)?;
    Ok(pdf_path)
}
