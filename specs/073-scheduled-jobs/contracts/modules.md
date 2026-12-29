# Contract: for modules

```rust
fn hooks(&self) -> Vec<Hook> {
    vec![add_schedules(vec![
        Schedule::daily(4, 30, &SendReport, "Sends the report"),
        Schedule::every(Duration::from_secs(60 * 60), &AskPrices, "Asks for new prices"),
    ])]
}
```

The job is also in `Module::jobs`. Each kind of job has one schedule at most.

# Contract: of the framework

- `Module::rounds`: what every worker repeats, with a name and a pause of at least one second.
- `Module::check`: looks at the whole project before it starts. An error stops the start.
- `Module::follower_of_jobs`: hears of jobs that were added with `Tx::add_followed_job`.
- `Tx::start_job_now(id)`: a waiting job is taken next. The answer is `Soon`, `Running` or `Ended`.
