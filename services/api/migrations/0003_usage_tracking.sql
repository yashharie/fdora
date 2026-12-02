ALTER TABLE users
    ADD COLUMN created_by UUID REFERENCES users(id) ON DELETE SET NULL,
    ADD COLUMN last_login_at TIMESTAMPTZ;

CREATE INDEX idx_users_created_at ON users(created_at DESC);
CREATE INDEX idx_users_last_login_at ON users(last_login_at DESC);

-- One stable, anonymous identifier per local restaurant installation.
-- Registry transmission remains disabled until the Owner explicitly enables it.
CREATE TABLE app_installation (
    singleton_id SMALLINT PRIMARY KEY DEFAULT 1 CHECK (singleton_id = 1),
    installation_id UUID NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    registry_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    registered_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO app_installation (singleton_id)
VALUES (1)
ON CONFLICT (singleton_id) DO NOTHING;
