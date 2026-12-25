# Contract: Operator

## Command

```text
ecomminux run [--role server|worker|all]
```

| Flag | Environment | Default |
|---|---|---|
| `--role` | `ECOMMINUX_ROLE` | `all` |
| `--database-url` | `DATABASE_URL` | required |
| `--listen` | `ECOMMINUX_LISTEN` | `127.0.0.1:4000` (not opened in role `worker`) |
| `--ops-listen` | `ECOMMINUX_OPS_LISTEN` | `127.0.0.1:4001` |
| `--database-wait` | `ECOMMINUX_DATABASE_WAIT` | `30` seconds |

The database address contains a password. It must never appear in logs, errors or the status.

## Operator address

| Path | Answer |
|---|---|
| `GET /live` | `200` while the process runs |
| `GET /ready` | `200` when every module is ready and the database answers, otherwise `503` |
| `GET /status` | `200` with the details below |

```json
{
  "role": "all",
  "ready": true,
  "database": "ok",
  "modules": [
    { "name": "people", "state": "ready" },
    { "name": "greeting", "state": "ready" }
  ]
}
```

The public address serves the endpoints of the modules, see
[what a client sees](../../008-http-api-rules/contracts/http.md).

## End of the process

| Exit code | Meaning |
|---|---|
| `0` | Stopped normally, by Ctrl+C or a termination signal |
| `1` | A problem while running or setting up, such as a failed change or no database |
| `2` | A mistake in the module list or settings. Storage was not touched |

Example message:

```text
error: module "greeting" needs module "people", which is not in the module list
```
