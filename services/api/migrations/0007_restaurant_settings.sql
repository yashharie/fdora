CREATE TABLE restaurant_settings (
    singleton_id SMALLINT PRIMARY KEY DEFAULT 1 CHECK (singleton_id = 1),
    restaurant_name VARCHAR(120) NOT NULL DEFAULT 'F DORA Restaurant',
    address VARCHAR(500) NOT NULL DEFAULT '',
    phone VARCHAR(40) NOT NULL DEFAULT '',
    email VARCHAR(254) NOT NULL DEFAULT '',
    receipt_footer VARCHAR(300) NOT NULL DEFAULT 'Thank you for dining with us!',
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO restaurant_settings (singleton_id, restaurant_name)
VALUES (1, 'F DORA Restaurant')
ON CONFLICT (singleton_id) DO NOTHING;