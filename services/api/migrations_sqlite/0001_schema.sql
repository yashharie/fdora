-- F DORA SQLite schema (consolidated from all 9 PostgreSQL migrations)
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner','cashier','waiter')),
    is_active INTEGER NOT NULL DEFAULT 1,
    must_change_password INTEGER NOT NULL DEFAULT 0,
    recovery_email TEXT,
    recovery_key_hash TEXT,
    created_by TEXT REFERENCES users(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_login_at TEXT
);

CREATE TABLE IF NOT EXISTS auth_sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TEXT NOT NULL,
    revoked_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_auth_sessions_token ON auth_sessions(token_hash);

CREATE TABLE IF NOT EXISTS auth_login_attempts (
    username TEXT PRIMARY KEY,
    failed_attempts INTEGER NOT NULL DEFAULT 1,
    locked_until TEXT,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS app_installation (
    singleton_id INTEGER PRIMARY KEY CHECK (singleton_id = 1),
    installation_id TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    registry_enabled INTEGER NOT NULL DEFAULT 0,
    registered_at TEXT
);

INSERT OR IGNORE INTO app_installation(singleton_id) VALUES (1);

CREATE TABLE IF NOT EXISTS product_categories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS products (
    id TEXT PRIMARY KEY,
    category_id TEXT REFERENCES product_categories(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    description TEXT,
    current_price REAL NOT NULL CHECK (current_price >= 0),
    is_available INTEGER NOT NULL DEFAULT 1,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS dining_tables (
    id TEXT PRIMARY KEY,
    table_number TEXT NOT NULL UNIQUE,
    capacity INTEGER NOT NULL DEFAULT 4 CHECK (capacity > 0),
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- order_number is a separate autoincrement counter column
CREATE TABLE IF NOT EXISTS orders (
    id TEXT PRIMARY KEY,
    order_number INTEGER NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('dine_in','takeaway')),
    table_id TEXT REFERENCES dining_tables(id) ON DELETE RESTRICT,
    customer_name TEXT,
    customer_phone TEXT,
    status TEXT NOT NULL DEFAULT 'open'
        CHECK (status IN ('open','submitted','preparing','ready','served','completed','cancelled')),
    notes TEXT,
    opened_by TEXT NOT NULL REFERENCES users(id),
    opened_at TEXT NOT NULL DEFAULT (datetime('now')),
    closed_at TEXT
);

CREATE TABLE IF NOT EXISTS order_number_seq (
    id INTEGER PRIMARY KEY AUTOINCREMENT
);

CREATE INDEX IF NOT EXISTS idx_orders_table_status ON orders(table_id, status);
CREATE INDEX IF NOT EXISTS idx_orders_opened_at ON orders(opened_at DESC);

CREATE TABLE IF NOT EXISTS order_items (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    product_id TEXT REFERENCES products(id) ON DELETE SET NULL,
    product_name_snapshot TEXT NOT NULL,
    unit_price_snapshot REAL NOT NULL CHECK (unit_price_snapshot >= 0),
    quantity REAL NOT NULL CHECK (quantity > 0),
    special_instructions TEXT,
    is_voided INTEGER NOT NULL DEFAULT 0,
    added_by TEXT NOT NULL REFERENCES users(id),
    added_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_order_items_order ON order_items(order_id);

CREATE TABLE IF NOT EXISTS kitchen_ticket_seq (
    id INTEGER PRIMARY KEY AUTOINCREMENT
);

CREATE TABLE IF NOT EXISTS kitchen_tickets (
    id TEXT PRIMARY KEY,
    ticket_number INTEGER NOT NULL,
    order_id TEXT NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','printed','failed')),
    ticket_kind TEXT NOT NULL DEFAULT 'initial' CHECK (ticket_kind IN ('initial','additional','reprint')),
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    printed_at TEXT
);

CREATE TABLE IF NOT EXISTS kitchen_ticket_items (
    ticket_id TEXT NOT NULL REFERENCES kitchen_tickets(id) ON DELETE RESTRICT,
    order_item_id TEXT NOT NULL REFERENCES order_items(id) ON DELETE RESTRICT,
    quantity REAL NOT NULL CHECK (quantity > 0),
    PRIMARY KEY(ticket_id, order_item_id)
);

CREATE TABLE IF NOT EXISTS bill_number_seq (
    id INTEGER PRIMARY KEY AUTOINCREMENT
);

CREATE TABLE IF NOT EXISTS bills (
    id TEXT PRIMARY KEY,
    bill_number INTEGER NOT NULL,
    order_id TEXT NOT NULL UNIQUE REFERENCES orders(id) ON DELETE RESTRICT,
    subtotal REAL NOT NULL CHECK (subtotal >= 0),
    discount_amount REAL NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    total_amount REAL NOT NULL CHECK (total_amount >= 0),
    status TEXT NOT NULL DEFAULT 'issued' CHECK (status IN ('issued','cancelled','refunded')),
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    cancelled_at TEXT,
    cancellation_reason TEXT
);

CREATE INDEX IF NOT EXISTS idx_bills_created_at ON bills(created_at DESC);

CREATE TABLE IF NOT EXISTS cash_sessions (
    id TEXT PRIMARY KEY,
    opened_by TEXT NOT NULL REFERENCES users(id),
    opening_cash REAL NOT NULL CHECK (opening_cash >= 0),
    opened_at TEXT NOT NULL DEFAULT (datetime('now')),
    closed_by TEXT REFERENCES users(id),
    actual_closing_cash REAL,
    expected_closing_cash REAL,
    variance REAL,
    closed_at TEXT,
    business_date TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS payments (
    id TEXT PRIMARY KEY,
    bill_id TEXT NOT NULL REFERENCES bills(id) ON DELETE RESTRICT,
    method TEXT NOT NULL CHECK (method IN ('cash','card','bank_transfer','other')),
    amount REAL NOT NULL CHECK (amount > 0),
    amount_received REAL,
    change_given REAL NOT NULL DEFAULT 0 CHECK (change_given >= 0),
    status TEXT NOT NULL DEFAULT 'paid' CHECK (status IN ('paid','refunded','voided')),
    recorded_by TEXT NOT NULL REFERENCES users(id),
    paid_at TEXT NOT NULL DEFAULT (datetime('now')),
    cash_session_id TEXT REFERENCES cash_sessions(id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_payments_cash_session ON payments(cash_session_id, paid_at DESC);

CREATE TABLE IF NOT EXISTS expense_categories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS expense_number_seq (
    id INTEGER PRIMARY KEY AUTOINCREMENT
);

CREATE TABLE IF NOT EXISTS expenses (
    id TEXT PRIMARY KEY,
    expense_number INTEGER NOT NULL,
    category TEXT NOT NULL,
    description TEXT NOT NULL,
    amount REAL NOT NULL CHECK (amount > 0),
    method TEXT NOT NULL DEFAULT 'cash' CHECK (method IN ('cash','card','bank_transfer','other')),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','cancelled')),
    receipt_reference TEXT,
    recorded_by TEXT NOT NULL REFERENCES users(id),
    recorded_at TEXT NOT NULL DEFAULT (datetime('now')),
    cancelled_by TEXT REFERENCES users(id),
    cancelled_at TEXT,
    cancellation_reason TEXT,
    cash_session_id TEXT REFERENCES cash_sessions(id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_expenses_recorded_at ON expenses(recorded_at DESC);
CREATE INDEX IF NOT EXISTS idx_expenses_cash_session ON expenses(cash_session_id, recorded_at DESC);

CREATE TABLE IF NOT EXISTS audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actor_id TEXT REFERENCES users(id),
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT,
    details TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_created_at ON audit_logs(created_at DESC);

CREATE TABLE IF NOT EXISTS restaurant_settings (
    singleton_id INTEGER PRIMARY KEY CHECK (singleton_id = 1),
    restaurant_name TEXT NOT NULL DEFAULT 'F DORA Restaurant',
    address TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    email TEXT NOT NULL DEFAULT '',
    receipt_footer TEXT NOT NULL DEFAULT 'Thank you for dining with us!',
    updated_by TEXT REFERENCES users(id),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO restaurant_settings(singleton_id) VALUES (1);

CREATE TABLE IF NOT EXISTS email_delivery_settings (
    singleton_id INTEGER PRIMARY KEY CHECK (singleton_id = 1),
    enabled INTEGER NOT NULL DEFAULT 0,
    recipient_email TEXT NOT NULL DEFAULT '',
    send_time TEXT NOT NULL DEFAULT '20:00',
    timezone_name TEXT NOT NULL DEFAULT 'Asia/Colombo',
    smtp_host TEXT NOT NULL DEFAULT '',
    smtp_port INTEGER NOT NULL DEFAULT 587,
    smtp_username TEXT NOT NULL DEFAULT '',
    sender_email TEXT NOT NULL DEFAULT '',
    smtp_security TEXT NOT NULL DEFAULT 'starttls' CHECK (smtp_security IN ('starttls','tls')),
    updated_by TEXT REFERENCES users(id),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO email_delivery_settings(singleton_id) VALUES (1);

CREATE TABLE IF NOT EXISTS email_delivery_jobs (
    id TEXT PRIMARY KEY,
    job_type TEXT NOT NULL DEFAULT 'daily_report',
    business_date TEXT NOT NULL,
    recipient_email TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','processing','sent','failed')),
    attempt_count INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT NOT NULL DEFAULT (datetime('now')),
    locked_at TEXT,
    sent_at TEXT,
    last_error TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (job_type, business_date, recipient_email)
);

CREATE INDEX IF NOT EXISTS idx_email_jobs_due ON email_delivery_jobs(next_attempt_at, created_at)
    WHERE status IN ('pending','failed');
