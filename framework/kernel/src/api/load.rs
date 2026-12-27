//! A load: a file with one input on each line. The server runs a command for each line and gives a result
//! for each. A mistake in one line does not stop the others, and loading a file again is safe.

use std::collections::{BTreeMap, HashMap};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep};
use tracing::Instrument;

use super::{Input, write_json};
use crate::access::{Access, Caller};
use crate::command::{Command, CommandError, Database, Problems, Temporary};
use crate::without_panic;

/// A longer key is not repeated in the answer.
const LONGEST_KEY: usize = 200;

/// How long a line is tried again, if the database is away or busy. After that, the load stops.
const TRY_FOR: Duration = Duration::from_secs(30);

/// A command that a load runs for each line.
///
/// It must be safe to run twice with the same input, because a client sends the whole file again after an
/// interruption.
pub trait Load: Command<Output = Loaded> + DeserializeOwned + 'static {
    /// The field of a line that has its [`key`](Self::key). The answer names it, also if the line cannot be read.
    const KEY_FIELD: &'static str = "key";

    /// Checks the fields of the address before the first line is read.
    fn check_address(_address: &BTreeMap<String, String>, _problems: &mut Problems) {}

    /// The name of this input in the file. A second line with the same key is refused.
    fn key(&self) -> &str;

    /// Two lines with a mark in common never run at the same time. The first one in the file runs first.
    fn marks(&self) -> Vec<String>;

    /// Gets the fingerprint of the line. The command can save it, for [`unchanged`](Self::unchanged).
    fn set_fingerprint(&mut self, _fingerprint: [u8; 32]) {}

    /// For each line, the ID of its record if there is nothing to do. The command does not run then.
    fn unchanged(
        database: &Database,
        lines: &[Self],
    ) -> impl Future<Output = Result<Vec<Option<i64>>, CommandError>> + Send;
}

/// What a line did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loaded {
    pub result: LoadResult,
    pub id: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadResult {
    Added,
    Changed,
    Unchanged,
}

/// One line of the file.
#[derive(Debug)]
pub struct Line {
    /// The first line is 1.
    pub number: u32,
    /// `None` if it is too large.
    pub text: Option<Vec<u8>>,
}

/// What the server has read from the client.
#[derive(Debug)]
pub enum Lines {
    Next(Vec<Line>),
    /// The file is complete. Without it, the connection was lost.
    End,
    /// The client sent nothing for too long.
    TooSlow,
}

/// A load that a client wants to begin.
pub struct LoadRequest {
    pub database: Database,
    pub caller: Caller,
    pub address: BTreeMap<String, String>,
    pub lines: Receiver<Lines>,
    /// Gets JSON with one object on each line.
    pub results: Sender<Vec<u8>>,
}

/// The work of a load that may begin.
pub type Loading = Pin<Box<dyn Future<Output = ()> + Send>>;

pub(super) type Begin = Arc<
    dyn Fn(LoadRequest) -> Pin<Box<dyn Future<Output = Result<Loading, CommandError>> + Send>>
        + Send
        + Sync,
>;

/// The limits of all loads of one copy of the program.
#[derive(Clone, Debug)]
pub(crate) struct LoadLimits {
    places: Arc<Semaphore>,
    turns: Arc<Semaphore>,
}

impl LoadLimits {
    pub(crate) fn new() -> Self {
        Self {
            // Each load can keep some megabytes in memory.
            places: Arc::new(Semaphore::new(8)),
            // The pool has 10 connections, so other callers always get one.
            turns: Arc::new(Semaphore::new(4)),
        }
    }
}

pub(super) fn begin<C: Load>() -> Begin {
    Arc::new(|request| {
        Box::pin(async move {
            allowed::<C>(&request.database, &request.caller).await?;
            let mut problems = Problems::default();
            C::check_address(&request.address, &mut problems);
            problems.into_result()?;
            let places = Arc::clone(&request.database.load_limits().places);
            let place = places.try_acquire_owned();
            let place = place.map_err(|_| CommandError::Temporary(Temporary::TooManyLoads))?;
            Ok::<Loading, _>(Box::pin(work::<C>(request, place)))
        })
    })
}

async fn allowed<C: Load>(database: &Database, caller: &Caller) -> Result<(), CommandError> {
    match C::ACCESS {
        Access::Needs(permission) => database.check(caller, permission).await,
        Access::Public => Ok(()),
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
struct Totals {
    added: u32,
    changed: u32,
    unchanged: u32,
    refused: u32,
}

/// A struct, because `json!` would make the numbers larger, and [`write_json`] writes those as text.
#[derive(Serialize)]
struct End {
    end: Totals,
}

#[derive(Serialize)]
struct Answer<'a> {
    line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<&'a str>,
    #[serde(flatten)]
    ending: Ending<'a>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Ending<'a> {
    Done(Loaded),
    Refused {
        result: &'static str,
        code: &'static str,
        detail: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        problems: Option<&'a Problems>,
    },
}

/// Why a line did not get to its command.
#[derive(Clone, Debug)]
enum Refusal {
    TooLarge,
    Unreadable,
    RepeatedKey(u32),
    Command(CommandError),
}

impl Refusal {
    fn ending(&self) -> Ending<'_> {
        let (code, detail, problems) = match self {
            Self::TooLarge => (
                "line_too_large",
                "the line has more than 1 MB".to_owned(),
                None,
            ),
            Self::Unreadable => (
                "unreadable_line",
                "the line must be one JSON object".to_owned(),
                None,
            ),
            Self::RepeatedKey(line) => (
                "repeated_key",
                format!("line {line} has the same key"),
                None,
            ),
            Self::Command(error) => {
                let problems = match error {
                    CommandError::Invalid(problems) => Some(problems),
                    _ => None,
                };
                (error.kind(), error.to_string(), problems)
            }
        };
        Ending::Refused {
            result: "refused",
            code,
            detail,
            problems,
        }
    }
}

type Outcome = Result<Loaded, Refusal>;

/// One line in the log at the end, also if the client leaves.
struct Record {
    command: &'static str,
    caller: String,
    started: Instant,
    totals: Totals,
    result: &'static str,
}

impl Drop for Record {
    fn drop(&mut self) {
        let Totals {
            added,
            changed,
            unchanged,
            refused,
        } = self.totals;
        tracing::info!(
            command = self.command,
            caller = self.caller,
            duration_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            added,
            changed,
            unchanged,
            refused,
            result = self.result,
            "load"
        );
    }
}

async fn work<C: Load>(request: LoadRequest, _place: OwnedSemaphorePermit) {
    let LoadRequest {
        database,
        caller,
        address,
        mut lines,
        results,
    } = request;
    let mut record = Record {
        command: C::NAME,
        caller: caller.to_string(),
        started: Instant::now(),
        totals: Totals::default(),
        result: "interrupted",
    };
    let mut reader = Reader {
        address,
        seen: HashMap::new(),
    };
    loop {
        let next = match lines.recv().await {
            Some(Lines::Next(next)) => next,
            Some(Lines::End) => {
                record.result = "ended";
                let end = to_line(&End { end: record.totals });
                let _ = results.send(end).await;
                return;
            }
            Some(Lines::TooSlow) => {
                record.result = "too_slow";
                let _ = results
                    .send(stopped("too_slow", "the file did not arrive in time"))
                    .await;
                return;
            }
            None => return,
        };
        let (text, stop) =
            run::<C>(&database, &caller, &mut reader, next, &mut record.totals).await;
        if !text.is_empty() && results.send(text).await.is_err() {
            return;
        }
        if let Some(error) = stop {
            record.result = error.kind();
            let _ = results
                .send(stopped(error.kind(), &error.to_string()))
                .await;
            return;
        }
    }
}

fn stopped(code: &str, detail: &str) -> Vec<u8> {
    to_line(&serde_json::json!({ "stopped": { "code": code, "detail": detail } }))
}

fn to_line(value: &impl Serialize) -> Vec<u8> {
    // It logs a failure, which only a mistake in this file can cause.
    let mut text = write_json(value).unwrap_or_default();
    text.push(b'\n');
    text
}

struct Reader {
    address: BTreeMap<String, String>,
    /// The line of each key. A fingerprint, so that long keys do not need more memory.
    seen: HashMap<[u8; 16], u32>,
}

impl Reader {
    fn read<C: Load>(&mut self, line: Line, key: &mut Option<String>) -> Result<C, Refusal> {
        let text = line.text.ok_or(Refusal::TooLarge)?;
        let body: Map<String, Value> =
            serde_json::from_slice(&text).map_err(|_| Refusal::Unreadable)?;
        let own = body.get(C::KEY_FIELD).and_then(Value::as_str);
        *key = own
            .filter(|own| own.chars().count() <= LONGEST_KEY)
            .map(str::to_owned);
        let input = Input {
            address: self.address.clone(),
            body,
        };
        let command: Result<C, _> = input.read();
        let mut command =
            command.map_err(|problems| Refusal::Command(CommandError::Invalid(problems)))?;
        let mut short = [0; 16];
        short.copy_from_slice(&Sha256::digest(command.key())[..16]);
        if let Some(first) = self.seen.get(&short) {
            return Err(Refusal::RepeatedKey(*first));
        }
        self.seen.insert(short, line.number);
        command.set_fingerprint(Sha256::digest(&text).into());
        Ok(command)
    }
}

/// Runs some lines, and gives their results in the order of the file. An error means that the load must
/// stop, because the reason is not in the lines.
async fn run<C: Load>(
    database: &Database,
    caller: &Caller,
    reader: &mut Reader,
    lines: Vec<Line>,
    totals: &mut Totals,
) -> (Vec<u8>, Option<CommandError>) {
    let may = patiently(|| allowed::<C>(database, caller)).await;
    let mut stop = may
        .as_ref()
        .err()
        .filter(|error| is_temporary(error))
        .cloned();
    if stop.is_some() {
        return (Vec::new(), stop);
    }

    let mut heads = Vec::new();
    let mut outcomes: Vec<Option<Outcome>> = Vec::new();
    let mut commands = Vec::new();
    let mut places = Vec::new();
    for line in lines {
        let number = line.number;
        let mut key = None;
        let command = reader.read::<C>(line, &mut key);
        heads.push((number, key));
        outcomes.push(match (&may, command) {
            (Err(error), _) => Some(Err(Refusal::Command(error.clone()))),
            (Ok(()), Err(refusal)) => Some(Err(refusal)),
            (Ok(()), Ok(command)) => {
                commands.push(command);
                places.push(outcomes.len());
                None
            }
        });
    }

    let known = patiently(|| C::unchanged(database, &commands)).await;
    let known = match known {
        Ok(known) => known,
        Err(error) => {
            stop = Some(error);
            Vec::new()
        }
    };
    if stop.is_none() {
        let mut left = Vec::new();
        let all = places.into_iter().zip(commands).enumerate();
        for (at, (place, command)) in all {
            match known.get(at).copied().flatten() {
                Some(id) => {
                    let result = LoadResult::Unchanged;
                    outcomes[place] = Some(Ok(Loaded { result, id }));
                }
                None => left.push((place, command)),
            }
        }
        stop = run_groups(database, caller, groups(left), &mut outcomes).await;
    }

    let mut text = Vec::new();
    for ((line, key), outcome) in heads.iter().zip(&outcomes) {
        // Only without an outcome if the load stops.
        let Some(outcome) = outcome else { continue };
        let ending = match outcome {
            Ok(loaded) => {
                match loaded.result {
                    LoadResult::Added => totals.added += 1,
                    LoadResult::Changed => totals.changed += 1,
                    LoadResult::Unchanged => totals.unchanged += 1,
                }
                Ending::Done(*loaded)
            }
            Err(refusal) => {
                totals.refused += 1;
                refusal.ending()
            }
        };
        text.append(&mut to_line(&Answer {
            line: *line,
            key: key.as_deref(),
            ending,
        }));
    }
    (text, stop)
}

/// Lines that have marks in common, directly or through others, are in one group.
fn groups<C: Load>(lines: Vec<(usize, C)>) -> Vec<Vec<(usize, C)>> {
    let mut groups: Vec<Vec<(usize, C)>> = Vec::new();
    let mut owner: HashMap<String, usize> = HashMap::new();
    for line in lines {
        let marks = line.1.marks();
        let mut hit: Vec<_> = marks
            .iter()
            .filter_map(|mark| owner.get(mark))
            .copied()
            .collect();
        hit.sort_unstable();
        hit.dedup();
        let own = hit.first().copied().unwrap_or(groups.len());
        if own == groups.len() {
            groups.push(Vec::new());
        }
        for other in hit.iter().skip(1) {
            let moved = std::mem::take(&mut groups[*other]);
            groups[own].extend(moved);
            for group in owner.values_mut().filter(|group| *group == other) {
                *group = own;
            }
        }
        owner.extend(marks.into_iter().map(|mark| (mark, own)));
        groups[own].push(line);
        // Those that came from another group can be earlier in the file.
        if hit.len() > 1 {
            groups[own].sort_by_key(|(place, _)| *place);
        }
    }
    groups.retain(|group| !group.is_empty());
    groups
}

async fn run_groups<C: Load>(
    database: &Database,
    caller: &Caller,
    groups: Vec<Vec<(usize, C)>>,
    outcomes: &mut [Option<Outcome>],
) -> Option<CommandError> {
    // Dropping it stops all tasks, if the client leaves.
    let mut tasks = JoinSet::new();
    for group in groups {
        let (database, caller) = (database.clone(), caller.clone());
        let task = async move {
            let mut done = Vec::new();
            for (place, command) in group {
                // It is never closed.
                let turn = database.load_limits().turns.acquire().await;
                let result = patiently(|| async {
                    let work = without_panic(database.execute(&caller, &command));
                    let panic = || CommandError::internal("a panic ended a line of a load");
                    work.await.unwrap_or_else(|| Err(panic()))
                });
                let result = result.await;
                drop(turn);
                match result {
                    Err(error) if is_temporary(&error) => return (done, Some(error)),
                    result => done.push((place, result.map_err(Refusal::Command))),
                }
            }
            (done, None)
        };
        // The log lines of the commands belong to the request.
        tasks.spawn(task.in_current_span());
    }
    let mut stop = None;
    while let Some(ended) = tasks.join_next().await {
        let Ok((done, error)) = ended else {
            stop = Some(CommandError::internal("a task of a load ended"));
            continue;
        };
        for (place, outcome) in done {
            outcomes[place] = Some(outcome);
        }
        stop = stop.or(error);
    }
    stop
}

/// The reason is not in the line. The line is safe to run again, so this is also right if the result is
/// unknown.
fn is_temporary(error: &CommandError) -> bool {
    matches!(
        error,
        CommandError::Temporary(_) | CommandError::UnknownResult
    )
}

/// Tries again while the database is away or busy.
async fn patiently<T, W>(work: impl Fn() -> W) -> Result<T, CommandError>
where
    W: Future<Output = Result<T, CommandError>>,
{
    let deadline = Instant::now() + TRY_FOR;
    let mut pause = Duration::from_millis(100);
    loop {
        match work().await {
            Err(error) if is_temporary(&error) && Instant::now() + pause < deadline => {
                sleep(pause).await;
                pause = (pause * 2).min(Duration::from_secs(2));
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Tx;

    #[derive(Deserialize)]
    struct Marked(Vec<String>);

    impl Command for Marked {
        const NAME: &'static str = "test.marked";
        const ACCESS: Access = Access::Public;
        type Output = Loaded;
        async fn run(&self, _: &mut Tx) -> Result<Loaded, CommandError> {
            Err(CommandError::NotFound("nothing"))
        }
    }

    impl Load for Marked {
        fn key(&self) -> &str {
            ""
        }
        fn marks(&self) -> Vec<String> {
            self.0.clone()
        }
        async fn unchanged(_: &Database, _: &[Self]) -> Result<Vec<Option<i64>>, CommandError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn lines_with_the_same_mark_are_in_one_group() {
        let check = |lines: &[&str], expected: &[&[usize]]| {
            let marks = lines.iter().map(|line| line.chars().map(String::from));
            let lines = marks.map(|marks| Marked(marks.collect())).enumerate();
            let groups = groups(lines.collect());
            let places = groups.iter().map(|group| group.iter().map(|line| line.0));
            let places: Vec<Vec<_>> = places.map(Iterator::collect).collect();
            assert_eq!(places, expected);
        };
        check(&[], &[]);
        check(&["a", "b", "c"], &[&[0], &[1], &[2]]);
        check(&["", ""], &[&[0], &[1]]);
        check(&["a", "b", "a"], &[&[0, 2], &[1]]);
        // The third line connects the first two, and the last one belongs to all.
        check(&["a", "b", "ba", "c", "b"], &[&[0, 1, 2, 4], &[3]]);
        check(&["a", "b", "c", "cb", "da", "bd"], &[&[0, 1, 2, 3, 4, 5]]);
    }
}
