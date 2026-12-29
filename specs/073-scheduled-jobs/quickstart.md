# Quickstart: Scheduled jobs

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Followed jobs and rounds**: `cargo test -p ecomminux-worker`
2. **Schedules, the log, staff and the clean-up**: `cargo test -p schedule`
3. **One million runs** (SC-003): `cargo test --release -p schedule --test speed -- --ignored --nocapture`
