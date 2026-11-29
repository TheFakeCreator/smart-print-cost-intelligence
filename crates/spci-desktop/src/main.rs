#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use spci_win::WindowsGdiDispatcher;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, WindowBuilder};
use wry::WebViewBuilder;

fn load_window_icon() -> Option<Icon> {
    let bytes = include_bytes!("../../../assets/icon-1024.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

#[derive(Debug, Clone, Copy)]
enum WindowCmd {
    DragStart,
    Show,
    Minimize,
    MaximizeToggle,
    Close,
}

fn parse_cmd(s: &str) -> Option<WindowCmd> {
    match s {
        "drag" | "drag_window" => Some(WindowCmd::DragStart),
        "show" => Some(WindowCmd::Show),
        "minimize" => Some(WindowCmd::Minimize),
        "maximize" => Some(WindowCmd::MaximizeToggle),
        "close" => Some(WindowCmd::Close),
        _ => None,
    }
}

fn resolve_data_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local_app_data).join("SmartPrintCostIntelligence");
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    PathBuf::from(".")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let ipp_addr: SocketAddr = "127.0.0.1:6310".parse()?;
    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("spci.db");
    let capture_dir = data_dir.join("captured_jobs");

    let (addr_tx, addr_rx) = std::sync::mpsc::channel::<SocketAddr>();
    let (win_tx, mut win_rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    let event_loop = EventLoopBuilder::<WindowCmd>::with_user_event().build();
    let http_proxy = event_loop.create_proxy();
    let ipc_proxy = event_loop.create_proxy();

    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("Failed to bind local HTTP UI port");
            let bound = listener.local_addr().unwrap();
            let _ = addr_tx.send(bound);

            tokio::spawn(async move {
                while let Some(cmd_str) = win_rx.recv().await {
                    if let Some(c) = parse_cmd(&cmd_str) {
                        let _ = http_proxy.send_event(c);
                    }
                }
            });

            let dispatcher = Arc::new(WindowsGdiDispatcher::default());
            if let Err(e) = spci_server::run_unified_server_with_listener(
                listener,
                ipp_addr,
                db_path,
                capture_dir,
                dispatcher,
                Some(win_tx),
            )
            .await
            {
                eprintln!("Backend server error: {e}");
            }
        });
    });

    let bound_addr = addr_rx.recv()?;
    let ui_url = format!("http://{bound_addr}");
    eprintln!("Smart Print Desktop UI -> {ui_url}");

    let start_hidden = std::env::args().any(|a| a == "--background");

    let window = WindowBuilder::new()
        .with_title("Smart Print Cost Intelligence")
        .with_window_icon(load_window_icon())
        .with_decorations(false)
        .with_visible(!start_hidden)
        .with_inner_size(tao::dpi::LogicalSize::new(1320.0, 840.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(980.0, 640.0))
        .build(&event_loop)?;

    let webview = WebViewBuilder::new()
        .with_url(&ui_url)
        .with_devtools(true)
        .with_ipc_handler(move |req| {
            if let Some(c) = parse_cmd(req.body().as_str()) {
                let _ = ipc_proxy.send_event(c);
            }
        })
        .build(&window)?;

    let mut webview = Some(webview);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::Focused(true),
                ..
            } => {
                if let Some(wv) = &webview {
                    let _ = wv.focus();
                }
            }
            Event::UserEvent(WindowCmd::DragStart) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(WindowCmd::Show) => {
                window.set_minimized(false);
                window.set_visible(true);
                window.set_focus();
                if let Some(wv) = &webview {
                    let _ = wv.focus();
                }
            }
            Event::UserEvent(WindowCmd::Minimize) => {
                window.set_minimized(true);
            }
            Event::UserEvent(WindowCmd::MaximizeToggle) => {
                window.set_maximized(!window.is_maximized());
            }
            Event::UserEvent(WindowCmd::Close)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if start_hidden {
                    window.set_visible(false);
                } else {
                    let _ = webview.take();
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
