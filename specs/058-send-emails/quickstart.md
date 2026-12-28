# Quickstart: Send emails

You need Docker, Rust 1.94 or newer, and `openssl`.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Emails**: `cargo test -p email`. It takes about half a minute, because one test waits for a silent server.
2. **By hand**: `docs/guides/send-emails.md`.
