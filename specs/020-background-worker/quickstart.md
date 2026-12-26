# Quickstart: Background worker

**Needs**: PostgreSQL at `DATABASE_URL`, see [the README](../../README.md).

| Check | Command | Expected |
|---|---|---|
| Jobs, failures, followers | `cargo test -p ecomminux-worker` | All tests pass |
| Killed programs (SC-001, SC-004) | `cargo test -p start-tests --test background` | All tests pass |
| Speed (SC-003) | `cargo test --release -p ecomminux-worker --test speed -- --ignored --nocapture` | Less than 10 ms |
| By hand | Follow [the guide](../../docs/guides/work-in-the-background.md) | The job runs within 2 seconds |

The rules are in the [contract](./contracts/background.md) and the [data model](./data-model.md).
