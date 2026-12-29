//! Runs the lines of a file, some at a time. After each group, one transaction saves how far it is.
//!
//! A line that changes something saves its result in `import.fresh`, together with the change. If a worker ends before the
//! group is saved, the group runs again. Its lines are `unchanged` then, but `import.fresh` still knows what they did.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller, MAINTAIN};
use ecomminux_kernel::api::{
    KeepLoaded, Keeping, Line, LineResult, LoadResult, Loaded, RunLines, Split,
};
use ecomminux_kernel::command::{Command, CommandError, Tx};
use ecomminux_kernel::job::{Job, Work};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use tokio::time::Instant;

use crate::api::{FILE, MOST_REFUSED};
use crate::end::{End, Ending, end};
use crate::start::save_job;

/// How much of the file is in memory at once.
const PIECE: u64 = 4 * 1024 * 1024;

/// After this time, a new job continues. So a new version of the program never waits long.
const PART: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize)]
pub(crate) struct Load {
    pub(crate) import: i64,
}

#[derive(sqlx::FromRow)]
struct Row {
    load: String,
    fields: Json<BTreeMap<String, String>>,
    caller: String,
    file: Option<i64>,
    cancel: bool,
    line: i32,
    size: Option<i64>,
}

/// What comes after a part.
enum Next {
    End(Ending),
    /// Another job goes on.
    Continue,
    /// It has ended, or another worker has it.
    Nothing,
}

impl Job for Load {
    const NAME: &'static str = "import.load";
    /// A part ends after a minute, but first it reads everything that is done.
    const LIMIT: Duration = Duration::from_secs(15 * 60);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let import = self.import;
        let next = match self.part(work).await {
            Ok(next) => next,
            Err(error) if work.is_last_attempt() => Next::End(Ending::because(&error)),
            Err(error) => return Err(error),
        };
        match next {
            Next::End(ending) => work.finish_with(&End { import, ending }).await,
            Next::Continue => work.finish_with(&Continue { import }).await,
            Next::Nothing => Ok(()),
        }
    }
}

impl Load {
    async fn part(&self, work: &Work) -> Result<Next, CommandError> {
        let database = work.database();
        let find = sqlx::query_as(
            "SELECT load, fields, caller, file, cancel, line,
                 (SELECT size FROM kernel.file f WHERE f.id = i.file) AS size
             FROM import.import i WHERE id = $1 AND state = 'running'",
        );
        let row: Option<Row> = find
            .bind(self.import)
            .fetch_optional(database.read())
            .await?;
        let Some(row) = row else {
            return Ok(Next::Nothing);
        };
        if row.cancel {
            return Ok(Next::End(Ending::Cancelled));
        }
        let gone = || {
            let reason = "the file is no longer there";
            Ok(Next::End(Ending::failed("file_missing", reason)))
        };
        let (Some(file), Some(size)) = (row.file, row.size) else {
            return gone();
        };
        let known = database.loads().iter().find(|kind| kind.name() == row.load);
        let Some(kind) = known else {
            let reason = format!("no module of the shop offers {}", row.load);
            return Ok(Next::End(Ending::failed("unknown_load", reason)));
        };
        let caller = Caller::from_earlier(&row.caller);
        let caller = caller.ok_or_else(|| CommandError::internal("an import has no caller"))?;
        let mut lines = match kind.open(database.clone(), caller, row.fields.0) {
            Ok(lines) => lines,
            Err(error) => return Ok(Next::End(Ending::because(&error))),
        };

        let keep: Arc<dyn KeepLoaded> = Arc::new(Fresh {
            import: self.import,
        });
        let mut group = Group {
            import: self.import,
            done: row.line,
            bytes: 0,
            size: size.unsigned_abs(),
        };
        let mut split = Split::default();
        let (mut place, mut began) = (0, None);
        loop {
            while !split.is_full() && place < group.size {
                let part = place..place + PIECE;
                let Some(bytes) = work.read_file(&FILE, file, part).await? else {
                    return gone();
                };
                if bytes.is_empty() {
                    return gone();
                }
                place += bytes.len() as u64;
                split.add(&bytes);
                if place >= group.size {
                    split.end_of_line();
                }
            }
            if split.is_empty() {
                return Ok(Next::End(Ending::Done));
            }
            let new = group.without_done(lines.as_mut(), split.take());
            if new.is_empty() {
                // It only remembers keys here. Other work of this thread gets a turn.
                tokio::task::yield_now().await;
                continue;
            }
            // Reading what is done does not count, or a large file would never get further.
            let began = *began.get_or_insert_with(Instant::now);
            if let Some(next) = group.run(work, lines.as_mut(), new, &keep).await? {
                return Ok(next);
            }
            if began.elapsed() >= PART {
                return Ok(Next::Continue);
            }
        }
    }
}

/// How far the import is.
struct Group {
    import: i64,
    /// The last line that is done.
    done: i32,
    /// Up to there, without the ends of the lines.
    bytes: u64,
    size: u64,
}

impl Group {
    /// Only the lines that did not run yet.
    fn without_done(&mut self, runner: &mut dyn RunLines, lines: Vec<Line>) -> Vec<Line> {
        let bytes = lines
            .iter()
            .map(|line| line.text.as_ref().map_or(0, Vec::len) + 1);
        self.bytes += bytes.sum::<usize>() as u64;
        let is_done = |line: &Line| number(line.number) <= self.done;
        let (old, new): (Vec<_>, Vec<_>) = lines.into_iter().partition(is_done);
        runner.remember(old);
        new
    }

    async fn run(
        &mut self,
        work: &Work,
        runner: &mut dyn RunLines,
        lines: Vec<Line>,
        keep: &Arc<dyn KeepLoaded>,
    ) -> Result<Option<Next>, CommandError> {
        let last = lines.last().map_or(self.done, |line| number(line.number));
        let results = match runner.run(lines, keep).await {
            Ok(results) => results,
            Err(error @ (CommandError::NotAllowed(_) | CommandError::UnknownCaller)) => {
                return Ok(Some(Next::End(Ending::because(&error))));
            }
            Err(error) => return Err(error),
        };
        let percent = (self.bytes * 100 / self.size.max(1)).min(99);
        let save = SaveGroup {
            import: self.import,
            before: self.done,
            last,
            percent: i16::try_from(percent).unwrap_or(99),
            results,
        };
        let goes_on = work.database().execute(&work.caller(), &save).await?;
        self.done = last;
        Ok((!goes_on).then_some(Next::Nothing))
    }
}

fn number(line: u32) -> i32 {
    i32::try_from(line).unwrap_or(i32::MAX)
}

/// Saves what a line did.
struct Fresh {
    import: i64,
}

impl KeepLoaded for Fresh {
    fn keep<'a>(&'a self, tx: &'a mut Tx, line: u32, loaded: Loaded) -> Keeping<'a> {
        Box::pin(async move {
            // The first result is the right one.
            let sql = "INSERT INTO import.fresh (import, line, result) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING";
            let save = sqlx::query(sql).bind(self.import).bind(number(line));
            save.bind(word(loaded.result)).execute(tx.db()).await?;
            Ok(())
        })
    }
}

fn word(result: LoadResult) -> &'static str {
    match result {
        LoadResult::Added => "added",
        LoadResult::Changed => "changed",
        LoadResult::Unchanged => "unchanged",
    }
}

/// Saves the results of some lines, and how far the import is. The answer is `false` if it has ended with this.
struct SaveGroup {
    import: i64,
    /// The last line of the group before.
    before: i32,
    last: i32,
    percent: i16,
    results: Vec<LineResult>,
}

impl Command for SaveGroup {
    const NAME: &'static str = "import.save_group";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        let find =
            "SELECT line, cancel FROM import.import WHERE id = $1 AND state = 'running' FOR UPDATE";
        let find = sqlx::query_as(find).bind(self.import);
        let found: Option<(i32, bool)> = find.fetch_optional(tx.db()).await?;
        let Some((line, cancel)) = found else {
            return Ok(false);
        };
        if line != self.before {
            return Err(CommandError::Conflict("another worker has this import now"));
        }
        let sql =
            "DELETE FROM import.fresh WHERE import = $1 AND line <= $2 RETURNING line, result";
        let fresh = sqlx::query_as(sql).bind(self.import).bind(self.last);
        let fresh: Vec<(i32, String)> = fresh.fetch_all(tx.db()).await?;
        let fresh: HashMap<_, _> = fresh.into_iter().collect();

        let (mut added, mut changed, mut unchanged) = (0, 0, 0);
        let mut refused = Vec::new();
        for line in &self.results {
            let earlier = fresh.get(&number(line.number)).map(String::as_str);
            match (earlier, &line.result) {
                (Some("added"), _) => added += 1,
                (Some(_), _) => changed += 1,
                (None, Ok(loaded)) => match loaded.result {
                    LoadResult::Added => added += 1,
                    LoadResult::Changed => changed += 1,
                    LoadResult::Unchanged => unchanged += 1,
                },
                (None, Err(why)) => refused.push((line, why)),
            }
        }
        let lines: Vec<_> = refused
            .iter()
            .map(|(line, _)| number(line.number))
            .collect();
        // PostgreSQL cannot save a zero byte.
        let clean = |text: &str| text.replace('\0', "\u{fffd}");
        let keys: Vec<_> = refused
            .iter()
            .map(|(line, _)| line.key.as_deref().map(clean))
            .collect();
        let codes: Vec<_> = refused.iter().map(|(_, why)| why.code).collect();
        let details: Vec<_> = refused.iter().map(|(_, why)| clean(&why.detail)).collect();
        let problems: Vec<_> = refused
            .iter()
            .map(|(_, why)| {
                let problems = serde_json::to_string(why.problems.as_ref()?).ok()?;
                Some(problems.replace("\\u0000", "\\ufffd"))
            })
            .collect();
        let sql = "INSERT INTO import.refused (import, line, key, code, detail, problems)
             SELECT $1, line, key, code, detail, problems::jsonb
             FROM unnest($2::int[], $3::text[], $4::text[], $5::text[], $6::text[]) AS new (line, key, code, detail, problems)";
        let save = sqlx::query(sql).bind(self.import).bind(lines).bind(keys);
        let save = save.bind(codes).bind(details).bind(problems);
        save.execute(tx.db()).await?;
        let sql = "UPDATE import.import SET line = $2, percent = $3, added = added + $4, changed = changed + $5,
                 unchanged = unchanged + $6, refused = refused + $7, moved_at = clock_timestamp()
             WHERE id = $1 RETURNING refused";
        let count = i32::try_from(refused.len()).unwrap_or(i32::MAX);
        let save = sqlx::query_scalar(sql).bind(self.import).bind(self.last);
        let save = save.bind(self.percent).bind(added).bind(changed);
        let total: i32 = save.bind(unchanged).bind(count).fetch_one(tx.db()).await?;

        let ending = if cancel {
            Ending::Cancelled
        } else if total >= MOST_REFUSED {
            let reason = format!("{total} lines were refused, so the rest was not tried");
            Ending::failed("too_many_refused", reason)
        } else {
            return Ok(true);
        };
        end(tx, self.import, &ending).await?;
        Ok(false)
    }
}

/// The next job goes on where this one stops.
struct Continue {
    import: i64,
}

impl Command for Continue {
    const NAME: &'static str = "import.continue";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let import = self.import;
        let job = tx.add_job(&Load { import }).await?;
        save_job(tx, import, job).await
    }
}
