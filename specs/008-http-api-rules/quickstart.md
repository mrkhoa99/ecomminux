# Quickstart: HTTP API Rules

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p ecomminux-http`. Expected: all pass, including every kind of wrong request.
2. **The sample**: `cargo test -p hello`. Expected: a person is added over HTTP, once, although it is sent twice.
3. **The real program**: `cargo test -p start-tests`. Expected: 1,000 changes have one effect each, although programs are killed.

What a client sees is in [contracts/http.md](./contracts/http.md), and what a module writes in
[contracts/endpoints.md](./contracts/endpoints.md).
