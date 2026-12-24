# Quickstart: check that module setup works

You need Rust 1.94 or newer, and Docker for PostgreSQL. 
```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

| # | Do this | Expect |
|---|---|---|
| 1 | `cargo run -p hello -- run` | The log shows `people` before `greeting`, then "ready" |
| 2 | `curl -s 127.0.0.1:4001/status` | Role `all`, both modules `ready` |
| 3 | Stop it with Ctrl+C and run it again | No changes are applied. Exit code of the first run was `0` |
| 4 | `cargo run -p hello -- run --role worker` | `/status` shows `worker`, and port 4000 is closed |
| 5 | Remove `People` from `main.rs` and run | Exit code `2`, and a message that names both modules |
| 6 | Put it back, edit an applied `.sql` file and run | Exit code `1`, and a message with the module and change number |
| 7 | `docker compose stop postgres` while it runs | `/ready` changes to `503`, and back to `200` after `docker compose start postgres` |
| 8 | `cargo test --workspace` | All tests pass, including the concurrent and killed starts |

To check the Docker image, stop the program and run `docker compose up --build --wait`. Both services become
healthy, and step 2 gives the same answer.

See [contracts/module.md](./contracts/module.md) and [contracts/operator.md](./contracts/operator.md) for details.
