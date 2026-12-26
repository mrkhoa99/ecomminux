# Contract: Background work

## For module developers

```rust
/// Work that a command leaves behind.
pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    const NAME: &'static str;               // <module>.<job>
    const LIMIT: Duration = 5 minutes;      // for one attempt
    const ATTEMPTS: u32 = 10;
    const AT_ONCE: u32 = 4;                 // on each worker
    async fn run(&self, work: &Work) -> Result<(), CommandError>;
}

/// Work for every change.
pub trait Follow: 'static {
    const NAME: &'static str;               // <module>.<follower>
    const KINDS: &'static [&'static str];   // such as catalog.product
    type Update: Command;
    fn update(changes: &[Change]) -> Self::Update;
    async fn build(database: &Database) -> Result<(), CommandError>;
}
```

| Part | Meaning |
|---|---|
| `Module::jobs()` | Lists `JobKind::of::<J>()` for each job |
| `Module::followers()` | Lists `Follower::of::<F>()` for each follower |
| `tx.add_job(&job)` | Adds a job in a command. It is saved with the command |
| `work.id()` | The ID of the job, for services outside the shop |
| `work.database()` | For reading, and for commands that may run twice |
| `work.finish_with(&command)` | Runs a command and ends the job, both or nothing. The last step of a job |

A job that returns `Ok(())` without `finish_with` is ended by the worker.

| Error of a job | What happens |
|---|---|
| `Invalid`, `NotFound`, `NotAllowed` | Given up at once |
| Every other error, a panic, or too much time | Tried again after a pause |

`Temporary::Outside` is the error for a service that does not answer.

## For operators

- Copies of the program with the role `worker` or `all` do background work.
- `/status` on the operator address has `jobs`, with one entry for each kind:
  `{"kind": "catalog.make_sizes", "listed": true, "waiting": 3, "running": 1, "given_up": 0, "oldest_seconds": 2}`.
  `listed` is false if no module in the project has this kind. `oldest_seconds` is about the waiting ones.

| Command | What it does |
|---|---|
| `ecomminux jobs list` | Shows the jobs that were given up, with the reason. At most 1,000 |
| `ecomminux jobs retry <ID>` | Lets one run again, with all of its attempts |
| `ecomminux jobs retry --kind <KIND>` | The same for all of a kind |
| `ecomminux jobs remove <ID>` | Removes one |
