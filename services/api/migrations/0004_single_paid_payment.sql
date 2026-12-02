-- A bill can have only one successful payment in v1 (full payment, no split/partial payments).
CREATE UNIQUE INDEX idx_payments_one_paid_per_bill
    ON payments (bill_id)
    WHERE status = 'paid';
