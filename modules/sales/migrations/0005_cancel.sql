ALTER TABLE purchase
    DROP CONSTRAINT purchase_cancel_reason_check,
    ADD CONSTRAINT purchase_cancel_reason CHECK (
        cancel_reason IN ('payment_declined', 'cancelled_by_buyer', 'not_available', 'not_accepted', 'other')
    );
