# Quickstart: Replaceable services

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p ecomminux-kernel --test service`. Expected: all pass, with every order of four modules.
2. **The sample**: `cargo test -p hello`. Expected: the sample module changes how people are greeted.
3. **The list**: `cargo run -p hello -- services`. Expected: the service of the module `people`, and the module that replaces it. It works without `DATABASE_URL` too.
