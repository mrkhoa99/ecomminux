# Contract for modules

| Function | Result |
|---|---|
| `catalog::api::channel_time_zones(db)` | The ID and the time zone of all channels, open or not |
| `schedule::api::new_days::<J>(database, &channels)` | A `NewDay` for each channel with a day that the job `J` has not done |
| `NewDay::done(&self, tx)` | Marks the day. `false` if it is done already |
| `LocalTime::day()` | The day as text, such as `2026-12-31` |

A `NewDay` has `channel`, `day` and `last`, the day that was done before.
