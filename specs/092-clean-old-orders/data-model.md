# Data model: Clean old orders of deleted customers

`sales.deleted_customer_order` has a new column `cleaned_at`. Null means that the personal data is still in the order.

For a cleaned order, `email`, `name`, `street` and `city` of `sales.purchase` are empty, and `company`, `region`, `postcode` and `phone` are null. Its row in `sales.calculation` is gone.
