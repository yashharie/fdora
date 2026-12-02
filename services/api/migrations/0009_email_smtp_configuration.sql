-- SMTP connection metadata only. Authentication secrets stay in Windows Credential Manager.
ALTER TABLE email_delivery_settings
    ADD COLUMN smtp_host VARCHAR(253) NOT NULL DEFAULT '',
    ADD COLUMN smtp_port INTEGER NOT NULL DEFAULT 587 CHECK (smtp_port BETWEEN 1 AND 65535),
    ADD COLUMN smtp_username VARCHAR(254) NOT NULL DEFAULT '',
    ADD COLUMN sender_email VARCHAR(254) NOT NULL DEFAULT '',
    ADD COLUMN smtp_security VARCHAR(16) NOT NULL DEFAULT 'starttls'
        CHECK (smtp_security IN ('starttls', 'tls'));
