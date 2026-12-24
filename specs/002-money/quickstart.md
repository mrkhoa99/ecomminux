# Quickstart: check that money works

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

| # | Do this | Expect |
|---|---|---|
| 1 | `cargo test -p ecomminux-kernel --lib money` | Reading, writing, rounding and errors pass |
| 2 | `cargo test -p ecomminux-kernel --test money` | Every row of [examples.md](./contracts/examples.md), 1,000,000 splits, and PostgreSQL pass |
| 3 | Change one answer in `contracts/examples.md` and repeat step 2 | The test fails and shows the row. Change it back |
| 4 | `grep -rnE "f32\|f64" framework/kernel/src/money` | Nothing is found |
