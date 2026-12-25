# Quickstart: Audit Record

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **All audit tests**: `cargo test -p ecomminux-kernel --test audit --test audit_log`. Expected: all pass.
2. **The real program**: `cargo test -p start-tests`. Expected: `audit` shows the entry of `add-owner`, and the changes and entries of 1,000 commands match although the programs are killed.

The API is in [contracts/audit.md](./contracts/audit.md).
