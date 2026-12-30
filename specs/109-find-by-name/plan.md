# Plan: Staff find products by name

- One more filter, `find`, for `GET /v1/admin/catalog/products`. No new permission.
- **An index on an expression**, without a new column. The table is not written again, and the index always fits the name.
- The rules for words are a copy of two small functions of `search`. `search` needs `catalog`, so `catalog` cannot use it, and its index has only products that shoppers can see.

**Constitution**: one module, one small migration that older programs can live with.
