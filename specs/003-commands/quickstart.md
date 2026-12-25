# Quickstart: check that commands work

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

| # | Do this | Expect |
|---|---|---|
| 1 | `cargo test -p ecomminux-kernel --lib command` | Input checks, versions and error kinds pass |
| 2 | `cargo test -p ecomminux-kernel --test command` | Failures, kills, conflicts, deadlocks and time limits pass |
| 3 | `cargo test -p start-tests` | The real program is killed during a command, and no half-saved change is found |
| 4 | Follow `docs/guides/write-a-command.md` with a new command | It works in less than 30 minutes |
