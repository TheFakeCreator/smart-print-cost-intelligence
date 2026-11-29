CREATE TABLE IF NOT EXISTS printers (
    id TEXT PRIMARY KEY,
    model TEXT NOT NULL,
    profile_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shop_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    shop_json TEXT,
    location_json TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS print_jobs (
    job_id TEXT PRIMARY KEY,
    document_name TEXT NOT NULL,
    state TEXT NOT NULL,
    pdf_path TEXT NOT NULL,
    ticket_json TEXT NOT NULL,
    analysis_json TEXT,
    selected_printer_id TEXT,
    quoted_price REAL,
    currency TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS calibration_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    printer_id TEXT NOT NULL,
    channel TEXT NOT NULL,
    old_alpha REAL NOT NULL,
    new_alpha REAL NOT NULL,
    actual_consumed REAL NOT NULL,
    estimated_consumed REAL NOT NULL,
    recorded_at TEXT NOT NULL,
    rolled_back INTEGER NOT NULL DEFAULT 0
);
