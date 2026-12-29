//! Copies errors and warnings of the log for the reporter of the project. A thread of its own counts and sends them, so
//! that nobody waits.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Debug;
use std::io;
use std::mem::take;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use ecomminux_kernel::report::{Report, ReportLevel, Reporter, SENT_TEXTS};
use ecomminux_kernel::without_panic;
use tokio::time::timeout;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

/// How long the same error waits before it is sent again.
const AGAIN_AFTER: Duration = Duration::from_secs(60);
/// How long the reporter may take.
const SEND_WITHIN: Duration = Duration::from_secs(10);
/// The program waits this long for the last reports when it stops.
const STOP_WITHIN: Duration = Duration::from_secs(3);
/// More different errors are only counted.
const MOST: usize = 200;
const LONGEST_TEXT: usize = 500;

thread_local! {
    /// What the reporter logs is not reported, because that could go on for ever.
    static IS_REPORTER: Cell<bool> = const { Cell::new(false) };
}

/// Reports with the same key are one, with a count.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    source: String,
    place: Option<String>,
    message: Option<String>,
    texts: Vec<(&'static str, String)>,
}

#[derive(Default)]
struct Slot {
    waiting: Option<Report>,
    tried_at: Option<Instant>,
}

#[derive(Default)]
struct State {
    slots: HashMap<Key, Slot>,
    /// Since the last line in the log about it.
    lost: u64,
    stops: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    again_after: Duration,
    send_within: Duration,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn add(&mut self, key: Key, report: Report, again_after: Duration) {
        if !self.slots.contains_key(&key) && self.slots.len() >= MOST {
            self.slots.retain(|_, slot| {
                slot.waiting.is_some() || slot.tried_at.is_some_and(|at| at.elapsed() < again_after)
            });
            if self.slots.len() >= MOST {
                self.lost += report.count;
                return;
            }
        }
        let slot = self.slots.entry(key).or_default();
        slot.waiting = Some(match slot.waiting.take() {
            Some(waiting) => join(waiting, report),
            None => report,
        });
    }

    /// The reports that can be sent now.
    fn take(&mut self, again_after: Duration) -> Vec<(Key, Report)> {
        let now = Instant::now();
        let stops = self.stops;
        let mut found = Vec::new();
        for (key, slot) in &mut self.slots {
            let is_due = slot.tried_at.is_none_or(|at| now - at >= again_after);
            if (is_due || stops)
                && let Some(report) = slot.waiting.take()
            {
                slot.tried_at = Some(now);
                found.push((key.clone(), report));
            }
        }
        found
    }

    /// Reports that were not sent wait again, together with those that came meanwhile.
    fn give_back(&mut self, reports: Vec<(Key, Report)>) {
        for (key, report) in reports {
            let slot = self.slots.entry(key).or_default();
            slot.waiting = Some(match slot.waiting.take() {
                Some(newer) => join(report, newer),
                None => report,
            });
        }
    }
}

fn join(older: Report, newer: Report) -> Report {
    Report {
        count: older.count + newer.count,
        first_at: older.first_at,
        ..newer
    }
}

/// Hears of every line of the log.
pub(crate) struct Listener {
    shared: Arc<Shared>,
    /// The crates of the modules.
    crates: HashSet<String>,
}

/// The thread that sends.
pub(crate) struct Reports {
    shared: Arc<Shared>,
    ended: Receiver<()>,
}

/// `sources` has the types of the modules, such as `catalog::Catalog`.
pub(crate) fn reports(
    reporter: Arc<dyn Reporter>,
    sources: impl Iterator<Item = &'static str>,
) -> io::Result<(Listener, Reports)> {
    reports_after(reporter, sources, AGAIN_AFTER, SEND_WITHIN)
}

fn reports_after(
    reporter: Arc<dyn Reporter>,
    sources: impl Iterator<Item = &'static str>,
    again_after: Duration,
    send_within: Duration,
) -> io::Result<(Listener, Reports)> {
    let shared = Arc::new(Shared {
        state: Mutex::default(),
        wake: Condvar::new(),
        again_after,
        send_within,
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (end, ended) = channel();
    let of_thread = Arc::clone(&shared);
    thread::Builder::new()
        .name("reports".to_owned())
        .spawn(move || {
            IS_REPORTER.set(true);
            send_all(&of_thread, &*reporter, &runtime);
            let _ = end.send(());
        })?;
    let crates = sources.map(|source| crate_of(source).to_owned()).collect();
    let listener = Listener {
        shared: Arc::clone(&shared),
        crates,
    };
    Ok((listener, Reports { shared, ended }))
}

impl Reports {
    /// Sends what is waiting, but not for long.
    pub(crate) fn finish(self) {
        self.shared.state().stops = true;
        self.shared.wake.notify_one();
        let _ = self.ended.recv_timeout(STOP_WITHIN);
    }
}

fn send_all(shared: &Shared, reporter: &dyn Reporter, runtime: &tokio::runtime::Runtime) {
    loop {
        let (reports, lost, stops) = wait(shared);
        if lost > 0 {
            tracing::warn!(
                lost,
                "there were too many different errors to report them all"
            );
        }
        if !reports.is_empty() {
            let (keys, list): (Vec<_>, Vec<_>) = reports.into_iter().unzip();
            let work = without_panic(async { reporter.send(&list).await });
            let limit = if stops {
                STOP_WITHIN
            } else {
                shared.send_within
            };
            // The limit needs the runtime, so it is made inside.
            let result = match runtime.block_on(async { timeout(limit, work).await }) {
                Ok(Some(result)) => result,
                Ok(None) => Err("a panic".to_owned()),
                Err(_) => Err("it took too long".to_owned()),
            };
            if let Err(error) = result {
                let count: u64 = list.iter().map(|report| report.count).sum();
                tracing::warn!(count, error, "cannot send reports of errors");
                shared
                    .state()
                    .give_back(keys.into_iter().zip(list).collect());
            }
        }
        if stops {
            return;
        }
    }
}

/// Waits until there is something to do.
fn wait(shared: &Shared) -> (Vec<(Key, Report)>, u64, bool) {
    let mut state = shared.state();
    loop {
        let reports = state.take(shared.again_after);
        if state.stops || !reports.is_empty() || state.lost > 0 {
            return (reports, take(&mut state.lost), state.stops);
        }
        let pause = shared.again_after.min(Duration::from_secs(1));
        let woken = shared.wake.wait_timeout(state, pause);
        state = woken.unwrap_or_else(PoisonError::into_inner).0;
    }
}

fn crate_of(path: &str) -> &str {
    path.split("::").next().unwrap_or(path)
}

struct RequestId(String);

/// Collects the fields of a line.
#[derive(Default)]
struct Fields {
    message: Option<String>,
    texts: Vec<(&'static str, String)>,
    /// Numbers and yes/no.
    others: Vec<(&'static str, String)>,
    /// The library, if it uses the older `log`.
    library: Option<String>,
}

impl Fields {
    fn text(&mut self, field: &Field, text: impl FnOnce() -> String) {
        let short = |text: String| text.chars().take(LONGEST_TEXT).collect();
        match field.name() {
            "message" => self.message = Some(short(text())),
            "log.target" => self.library = Some(crate_of(&text()).to_owned()),
            name if SENT_TEXTS.contains(&name) => self.texts.push((name, short(text()))),
            _ => {}
        }
    }

    fn other(&mut self, field: &Field, value: String) {
        self.others.push((field.name(), value));
    }
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.text(field, || format!("{value:?}"));
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.text(field, || value.to_owned());
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.other(field, value.to_string());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.other(field, value.to_string());
    }
    fn record_i128(&mut self, field: &Field, value: i128) {
        self.other(field, value.to_string());
    }
    fn record_u128(&mut self, field: &Field, value: u128) {
        self.other(field, value.to_string());
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.other(field, value.to_string());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.other(field, value.to_string());
    }
}

struct FindId(Option<String>);

impl Visit for FindId {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "id" {
            self.0 = Some(format!("{value:?}"));
        }
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "id" {
            self.0 = Some(value.to_owned());
        }
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Listener {
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let metadata = attributes.metadata();
        if metadata.name() != "request" || crate_of(metadata.target()) != "ecomminux_http" {
            return;
        }
        let mut found = FindId(None);
        attributes.record(&mut found);
        if let (Some(text), Some(span)) = (found.0, context.span(id)) {
            span.extensions_mut().insert(RequestId(text));
        }
    }

    fn on_event(&self, event: &Event<'_>, context: Context<'_, S>) {
        if IS_REPORTER.get() {
            return;
        }
        let metadata = event.metadata();
        let level = match *metadata.level() {
            Level::ERROR => ReportLevel::Error,
            Level::WARN => ReportLevel::Warning,
            _ => return,
        };
        let mut fields = Fields::default();
        event.record(&mut fields);
        let source = metadata.target();
        let name = crate_of(source);
        // Texts of others can have anything in them, and their files have the name of a user in the path.
        let is_ours = name.starts_with("ecomminux_") || self.crates.contains(name);
        let key = if is_ours {
            Key {
                source: source.to_owned(),
                place: metadata
                    .file()
                    .zip(metadata.line())
                    .map(|(file, line)| format!("{file}:{line}")),
                message: fields.message,
                texts: fields.texts,
            }
        } else {
            fields.others.clear();
            Key {
                source: fields.library.unwrap_or_else(|| name.to_owned()),
                place: None,
                message: None,
                texts: Vec::new(),
            }
        };
        let request = context.event_scope(event).and_then(|mut spans| {
            spans.find_map(|span| Some(span.extensions().get::<RequestId>()?.0.clone()))
        });
        let now = SystemTime::now();
        let all = key.texts.iter().cloned().chain(fields.others);
        let report = Report {
            level,
            source: key.source.clone(),
            place: key.place.clone(),
            message: key.message.clone(),
            fields: all.collect::<BTreeMap<_, _>>(),
            request,
            count: 1,
            first_at: now,
            last_at: now,
        };
        self.shared
            .state()
            .add(key, report, self.shared.again_after);
        self.shared.wake.notify_one();
    }
}

#[cfg(test)]
mod tests;
