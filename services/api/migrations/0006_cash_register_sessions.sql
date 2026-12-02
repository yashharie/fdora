-- Cash register sessions are tied to Colombo business dates and have one cash drawer session per day.
ALTER TABLE cash_sessions
    ADD COLUMN business_date DATE;

UPDATE cash_sessions
SET business_date = (opened_at AT TIME ZONE 'Asia/Colombo')::date
WHERE business_date IS NULL;

ALTER TABLE cash_sessions
    ALTER COLUMN business_date SET NOT NULL;

CREATE UNIQUE INDEX idx_cash_sessions_one_per_business_date
    ON cash_sessions(business_date);

CREATE UNIQUE INDEX idx_cash_sessions_one_open_register
    ON cash_sessions((closed_at IS NULL))
    WHERE closed_at IS NULL;

ALTER TABLE payments
    ADD COLUMN cash_session_id UUID REFERENCES cash_sessions(id) ON DELETE RESTRICT;

ALTER TABLE expenses
    ADD COLUMN cash_session_id UUID REFERENCES cash_sessions(id) ON DELETE RESTRICT;

CREATE INDEX idx_payments_cash_session
    ON payments(cash_session_id, paid_at DESC)
    WHERE cash_session_id IS NOT NULL;

CREATE INDEX idx_expenses_cash_session
    ON expenses(cash_session_id, recorded_at DESC)
    WHERE cash_session_id IS NOT NULL;
