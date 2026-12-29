# Contract: over HTTP

Below `/v1/admin/schedule`. Reading needs `schedule.view`, everything else `schedule.edit` and an `Idempotency-Key`.

| Request | What it does |
|---|---|
| `GET /schedules` | All schedules, with `name`, `description`, `every_seconds`, `at`, `usual_at`, `enabled`, `next_at`, `last_run`, `version` |
| `PUT /schedules/{name}` | `{"enabled": true, "at": "04:30", "version": "1"}`. Without `at`, the time of the module counts |
| `POST /schedules/{name}/run` | Starts it now, and answers with the `id` of the run. 409 if it already runs |
| `GET /runs` | The log, newest first. Filters: `name`, `state` |
| `GET /time-zone` | `{"name": "UTC", "version": "1"}` |
| `PUT /time-zone` | `{"name": "Europe/Paris", "version": "1"}` |

`at` and `usual_at` are only there for a daily schedule. `next_at` is `null` if it is switched off.
