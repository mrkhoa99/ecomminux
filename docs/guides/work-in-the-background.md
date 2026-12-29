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

To do it at a fixed time instead, see [Run at a fixed time](run-at-a-fixed-time.md).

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

```bash
ecomminux jobs list                                # what was given up, and why
ecomminux jobs retry 12                            # after a repair
ecomminux jobs retry --kind people.make_initials   # all of a kind
ecomminux jobs remove 12
```
