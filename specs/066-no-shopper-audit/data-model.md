# Data Model: No audit entries of shoppers

No table changes. `kernel.audit` and `kernel.audit_change` get no new rows whose caller is `visitor ...` or `customer ...`.
