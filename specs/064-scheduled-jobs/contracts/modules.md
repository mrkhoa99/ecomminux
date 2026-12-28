# Contract for modules: Scheduled jobs

```rust
fn jobs(&self) -> Vec<JobKind> {
    vec![JobKind::of::<SendReport>()]
}
fn schedules(&self) -> Vec<Schedule> {
    vec![Schedule::daily(4, 30, &SendReport)]
}
```

- `Schedule::daily(hour, minute, &job)`: once a day, in UTC.
- `Schedule::every(duration, &job)`: whole seconds, at least one minute, counted from midnight in UTC.
- The job must be in `jobs` of the same module. A kind has one schedule at most.
- For servers of your own: `Database::begin_schedules` once, and then `Database::add_scheduled_jobs` again and again. `Worker::run` does both.
- `Database::schedules()` gives the next time of each one.
