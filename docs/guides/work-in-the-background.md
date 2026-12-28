# Work in the background

Some work is too slow for a request, or can fail for reasons outside the shop, such as an e-mail or a call to another
website. A command leaves it behind as a **job**, and a worker does it a moment later. This guide adds a job to the sample
project in `examples/hello`. It writes the initials of each new person, such as "AL" for "Ada Lovelace".

For work that follows *every* change, such as a search index, see [Follow changes](follow-changes.md).

**1. Add a place for the result.** Create `examples/hello/migrations/people/0003_initials.sql`:

```sql
ALTER TABLE person ADD COLUMN initials text;
```

**2. Write the job** at the end of `examples/hello/src/people.rs`:

```rust
use ecomminux_kernel::job::{Job, JobKind, Work};

/// Writes the initials of a person.
#[derive(Serialize, Deserialize)]
struct MakeInitials {
    person: i64,
}

impl Job for MakeInitials {
    const NAME: &'static str = "people.make_initials";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let name: Option<String> = sqlx::query_scalar("SELECT name FROM people.person WHERE id = $1")
            .bind(self.person)
            .fetch_optional(work.database().read())
            .await?;
        let name = name.ok_or(CommandError::NotFound("person"))?;
        // Slow work, or a call to another service, belongs here. No transaction is open.
        let initials = name.split_whitespace().filter_map(|word| word.chars().next()).collect();
        work.finish_with(&SetInitials { person: self.person, initials }).await
    }
}
```

**3. Write the command that saves the result:**

```rust
struct SetInitials {
    person: i64,
    initials: String,
}

impl Command for SetInitials {
    const NAME: &'static str = "people.set_initials";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("UPDATE people.person SET initials = $2 WHERE id = $1")
            .bind(self.person)
            .bind(&self.initials)
            .execute(tx.db())
            .await?;
        tx.record("people.person", self.person, "initials_set");
        Ok(())
    }
}
```

**4. List the job** in `impl Module for People`:

```rust
fn jobs(&self) -> Vec<JobKind> {
    vec![JobKind::of::<MakeInitials>()]
}
```

**5. Add it in a command.** In `AddPerson::run`, before `Ok(id)`:

```rust
tx.add_job(&MakeInitials { person: id }).await?;
```

To begin later, use `tx.add_job_after(&job, Duration::from_secs(60))`. This is for work that is usually done by then, such as a check
that a payment has ended.

Start the project and add a person. The initials are there after about a second.

## Run a job at a fixed time

List the job in `jobs` as above, and say in `schedules` of the module when it runs:

```rust
fn schedules(&self) -> Vec<Schedule> {
    vec![
        Schedule::daily(4, 30, &SendReport),                          // every night at 4:30
        Schedule::every(Duration::from_secs(60 * 60), &AskPrices),    // at every full hour
    ]
}
```

- **All times are in UTC.** The shortest time is one minute.
- It is added **once**, however many copies of the program there are, and within about 10 seconds.
- If no worker ran for three days, a daily job runs once, and not three times.
- If the last one has not ended yet, no second one is added.
- A new schedule begins at its next time, and not when the shop starts.

## What the platform does

- The job is saved with the command. If the command fails, there is no job.
- `finish_with` saves the result and the end of the job together, so the result counts **exactly once**.
- If the program crashes, another copy takes the job after a minute. It starts again from the beginning.
- If the job fails, it is tried again after 10 seconds, then 20, 40 and so on, up to 10 times in about 1.5 hours.
- `Invalid`, `NotFound` and `NotAllowed` will not pass, so the worker gives up at once.

## Rules

- **Do outside work first, and `finish_with` last.** After a crash, a call to another service can happen twice. Send
  `work.id()` with it, which is the same in every attempt, so that the service can ignore the second one.
- If another service does not answer, return `CommandError::Temporary(Temporary::Outside)`.
- **To fetch a file from an address that somebody else has written,** use `work.fetch_file(...)`, and never an HTTP client
  of your own. It never reaches machines inside the network of the shop.
- **Put IDs in a job,** and not names, addresses or passwords. A job that fails is kept. It should load the current data anyway.
- **Do not change `NAME`,** or its waiting jobs are lost. A new field needs `#[serde(default)]`, because old jobs do not have it.
- Work that keeps the processor busy, such as making an image smaller, belongs in `tokio::task::spawn_blocking`.
- Jobs have no order. Set `LIMIT`, `ATTEMPTS` and `AT_ONCE` if the usual 5 minutes, 10 attempts and 4 places do not fit.

To test it, build a `Worker` from the crate `ecomminux-worker`, and call `run_waiting_jobs()`. It runs what is waiting and
then returns.

## For operators

One copy of the program does everything. For a larger shop, start some with `--role server` and some with `--role worker`.

Look at `jobs` in `/status` on the operator address. It shows how many jobs of each kind are waiting, running and given up.

`schedules` shows when each scheduled job comes next. The platform has four of its own:

| Time in UTC | Removes |
|---|---|
| 2:10 | Retry keys after 1 day |
| 2:20 | Changes after 7 days. An index or follower that is further behind is built again |
| 2:30 | [Audit entries](read-the-audit-record.md) after 1 year |
| 2:40 | [Files](store-files.md) that nothing has used for a day |

```bash
ecomminux jobs list                                # what was given up, and why
ecomminux jobs retry 12                            # after a repair
ecomminux jobs retry --kind people.make_initials   # all of a kind
ecomminux jobs remove 12
```
