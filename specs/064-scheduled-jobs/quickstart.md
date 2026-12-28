# Quickstart: Scheduled jobs

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Schedules and the clean-up**: `cargo test -p ecomminux-worker --test schedules`
2. **Wrong schedules**: `cargo test -p ecomminux-kernel --lib a_wrong_schedule_is_named`
3. **By hand**: `docs/guides/work-in-the-background.md`
