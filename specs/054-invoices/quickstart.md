# Quickstart: Invoices and credit notes

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Documents**: `cargo test -p invoicing`.
2. **By hand**: `docs/guides/send-invoices.md`.
