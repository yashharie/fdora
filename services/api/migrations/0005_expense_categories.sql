CREATE TABLE expense_categories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(80) NOT NULL UNIQUE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO expense_categories (name)
SELECT DISTINCT BTRIM(category)
FROM expenses
WHERE BTRIM(category) <> ''
ON CONFLICT (name) DO NOTHING;

CREATE INDEX idx_expenses_category_recorded_at
    ON expenses(category, recorded_at DESC);
CREATE INDEX idx_expenses_status_recorded_at
    ON expenses(status, recorded_at DESC);
