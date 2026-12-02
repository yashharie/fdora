-- Durable queue foundation for daily report email delivery.
-- SMTP credentials are deliberately not stored in PostgreSQL; they will be
-- supplied through Windows-protected credential storage by the delivery worker.

CREATE TABLE email_delivery_settings (
    singleton_id SMALLINT PRIMARY KEY DEFAULT 1 CHECK (singleton_id = 1),
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    recipient_email VARCHAR(254) NOT NULL DEFAULT '',
    send_time TIME NOT NULL DEFAULT '20:00:00',
    timezone_name VARCHAR(64) NOT NULL DEFAULT 'Asia/Colombo',
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT email_delivery_recipient_length CHECK (char_length(recipient_email) <= 254)
);

INSERT INTO email_delivery_settings(singleton_id)
VALUES (1)
ON CONFLICT (singleton_id) DO NOTHING;

CREATE TABLE email_delivery_jobs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    job_type VARCHAR(40) NOT NULL,
    business_date DATE NOT NULL,
    recipient_email VARCHAR(254) NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'processing', 'sent', 'failed')),
    attempt_count INTEGER NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    locked_at TIMESTAMPTZ,
    sent_at TIMESTAMPTZ,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT email_delivery_job_type CHECK (job_type IN ('daily_report')),
    CONSTRAINT email_delivery_recipient_length CHECK (char_length(recipient_email) <= 254),
    CONSTRAINT email_delivery_one_daily_report UNIQUE (job_type, business_date, recipient_email)
);

CREATE INDEX email_delivery_jobs_due_idx
    ON email_delivery_jobs(next_attempt_at, created_at)
    WHERE status IN ('pending', 'failed');

CREATE INDEX email_delivery_jobs_stale_lease_idx
    ON email_delivery_jobs(locked_at)
    WHERE status = 'processing';
