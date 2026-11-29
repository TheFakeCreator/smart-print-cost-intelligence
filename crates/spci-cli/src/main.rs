use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use spci_core::{
    analyze_pdf_file, calculate_quote, ColorChannel, ConsumableProfile, DispatchOptions,
    JobTicket, LocationTariffProfile, PowerProfile, PricingPolicy, PrintDispatcher, PrinterProfile,
    ProvenanceSource, QualityMode, ShopProfile, TrackedValue, WearComponent,
};
use spci_win::WindowsGdiDispatcher;
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "spci", about = "Smart Print Cost Intelligence CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the unified Local IPP Listener + Comparison Dashboard UI
    Serve {
        #[arg(long, default_value = "127.0.0.1:7878")]
        http_addr: SocketAddr,
        #[arg(long, default_value = "127.0.0.1:6310")]
        ipp_addr: SocketAddr,
        #[arg(long, default_value = "./spci.db")]
        db_path: PathBuf,
        #[arg(long, default_value = "./captured_jobs")]
        capture_dir: PathBuf,
    },
    /// Start only the Local IPP Virtual Printer listener
    Listen {
        #[arg(long, default_value = "127.0.0.1:6310")]
        addr: SocketAddr,
        #[arg(long, default_value = "./captured_jobs")]
        capture_dir: PathBuf,
    },
    /// List available Windows printer queues
    Printers,
    /// Analyse a captured PDF and optionally export PNG thumbnails
    Analyze {
        pdf: PathBuf,
        #[arg(long)]
        preview_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 150)]
        dpi: u16,
    },
    /// Quote a PDF using sample monochrome & colour printer profiles
    Quote {
        pdf: PathBuf,
        #[arg(long, default_value_t = 1)]
        copies: u32,
        #[arg(long, default_value_t = false)]
        duplex: bool,
    },
    /// Forward a captured PDF to a Windows printer queue via native GDI
    Forward {
        pdf: PathBuf,
        #[arg(long)]
        printer: String,
        #[arg(long, default_value_t = 1)]
        copies: u32,
        #[arg(long, default_value_t = false)]
        duplex: bool,
        #[arg(long, default_value_t = false)]
        bw: bool,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Serve {
            http_addr,
            ipp_addr,
            db_path,
            capture_dir,
        } => {
            let dispatcher = Arc::new(WindowsGdiDispatcher::default());
            if let Err(e) =
                spci_server::run_unified_server(http_addr, ipp_addr, db_path, capture_dir, dispatcher)
                    .await
            {
                eprintln!("Server error: {e}");
                std::process::exit(1);
            }
        }
        Commands::Listen { addr, capture_dir } => {
            if let Err(e) = spci_ipp::run_ipp_server(addr, capture_dir).await {
                eprintln!("IPP server error: {e}");
                std::process::exit(1);
            }
        }
        Commands::Printers => match spci_win::list_printers() {
            Ok(printers) => {
                for p in printers {
                    println!("{} | Driver: {} | Port: {}", p.name, p.driver_name, p.port_name);
                }
            }
            Err(e) => {
                eprintln!("Failed to list printers: {e}");
                std::process::exit(1);
            }
        },
        Commands::Analyze { pdf, preview_dir, dpi } => {
            match analyze_pdf_file(&pdf, preview_dir.as_deref(), dpi) {
                Ok(res) => match serde_json::to_string_pretty(&res) {
                    Ok(json) => println!("{json}"),
                    Err(e) => {
                        eprintln!("Serialization failed: {e}");
                        std::process::exit(1);
                    }
                },
                Err(e) => {
                    eprintln!("Analysis failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Quote { pdf, copies, duplex } => {
            let analysis = match analyze_pdf_file(&pdf, None, 100) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("Analysis failed: {e}");
                    std::process::exit(1);
                }
            };
            let ticket = JobTicket {
                job_id: Uuid::new_v4(),
                document_name: pdf.display().to_string(),
                copies,
                duplex,
                requested_color: analysis.color_pages > 0,
                quality_mode: QualityMode::Normal,
                paper_size: "A4".into(),
                captured_at: chrono::Utc::now(),
            };
            let shop = default_shop();
            let loc = default_location();
            for printer in [default_mono_printer(), default_color_printer()] {
                match calculate_quote(&ticket, &analysis, &printer, &shop, &loc, true) {
                    Ok(q) => println!(
                        "[{}] Price: {:.2} {} (Base: {:.2}, Sheets: {}, Conf: {:.0}%)",
                        printer.model,
                        q.final_price,
                        q.currency,
                        q.base_cost,
                        q.physical_sheets,
                        q.confidence * 100.0
                    ),
                    Err(e) => println!("[{}] Unavailable: {e}", printer.model),
                }
            }
        }
        Commands::Forward {
            pdf,
            printer,
            copies,
            duplex,
            bw,
        } => {
            let dispatcher = WindowsGdiDispatcher::default();
            let opts = DispatchOptions {
                doc_title: pdf.display().to_string(),
                copies,
                duplex,
                color: !bw,
            };
            match dispatcher.dispatch_pdf(&printer, &pdf, &opts) {
                Ok(receipt) => println!(
                    "Dispatched to '{printer}' (Spooler Job ID: {}, Pages: {})",
                    receipt.spooler_job_id, receipt.pages_printed
                ),
                Err(e) => {
                    eprintln!("Forward failed: {e}");
                    std::process::exit(1);
                }
            }
        }
    }
}

fn default_shop() -> ShopProfile {
    ShopProfile {
        shop_name: "NITRROSO Demo Shop".into(),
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
    }
}

fn default_location() -> LocationTariffProfile {
    LocationTariffProfile {
        region: "Raipur, CG".into(),
        currency: "INR".into(),
        tariff_per_kwh: TrackedValue::new(8.0, "INR/kWh", ProvenanceSource::Manual, 0.9),
    }
}

fn default_mono_printer() -> PrinterProfile {
    PrinterProfile {
        id: "mono-laser".into(),
        manufacturer: "Generic".into(),
        model: "Mono Laser (B&W)".into(),
        windows_queue_name: None,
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
    for (id, ch) in [("C", ColorChannel::Cyan), ("M", ColorChannel::Magenta), ("Y", ColorChannel::Yellow)] {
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
