# Quickstart: Change Log

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **All log tests**: `cargo test -p ecomminux-kernel --test change`. Expected: all pass, including the test with 10,000 changes, 20 writers and at least 50 kills.
2. **The sample**: `cargo test -p hello`. Expected: `AddPerson` leaves one `people.person`, `created` entry.
3. **The operator's view**: run `cargo run -p hello -- run`, then `curl -s 127.0.0.1:4001/status`. Expected: a `readers` list. It is empty, because the sample has no reader.

The API is in [contracts/change-log.md](./contracts/change-log.md).
