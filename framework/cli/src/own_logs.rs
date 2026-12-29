//! The files for logs of modules, see [`OwnLog`]. The name of the log is in the line, and chooses the file.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ecomminux_kernel::log::{OWN_LOG, OwnLog};
use tracing::field::{Field, Visit};
use tracing::level_filters::LevelFilter;
use tracing::subscriber::Interest;
use tracing::{Event, Level, Metadata, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter};
use tracing_subscriber::layer::{Context, Filter};
use tracing_subscriber::registry::LookupSpan;

use crate::log_file::{Complaints, Files, Names};

/// More names are a mistake, such as one for each order.
const MOST_NAMES: usize = 1000;
/// Many systems allow a program only 1,024 open files, and requests need them too.
const MOST_OPEN: usize = 100;

struct Log {
    files: Files,
    /// A later use has a greater number.
    used: u64,
}

#[derive(Default)]
struct State {
    logs: HashMap<String, Log>,
    uses: u64,
    open: usize,
}

pub(crate) struct OwnLogs {
    names: Names,
    megabytes: u32,
    complaints: Arc<Complaints>,
    state: Mutex<State>,
    has_too_many: AtomicBool,
}

impl OwnLogs {
    pub(crate) fn new(names: Names, megabytes: u32, complaints: Arc<Complaints>) -> Self {
        Self {
            names,
            megabytes,
            complaints,
            state: Mutex::default(),
            has_too_many: AtomicBool::new(false),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A panic while writing must not end the logs.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether this log has files. If not, its lines are in the usual log.
    fn has(&self, name: &str) -> bool {
        let mut state = self.state();
        if state.logs.contains_key(name) {
            return true;
        }
        // A line can also be written without `OwnLog`, and the name becomes a part of a path.
        let Ok(log) = OwnLog::new(name) else {
            return false;
        };
        if state.logs.len() >= MOST_NAMES {
            // Not said here, because a line of the log must not write another one.
            self.has_too_many.store(true, Ordering::Relaxed);
            return false;
        }
        let names = self.names.own(&log);
        let files = Files::new(names, self.megabytes, Arc::clone(&self.complaints));
        state.logs.insert(name.to_owned(), Log { files, used: 0 });
        true
    }

    /// Whether there were more names than allowed.
    pub(crate) fn has_too_many(&self) -> bool {
        self.has_too_many.load(Ordering::Relaxed)
    }

    fn write(&self, name: &str, line: &[u8]) {
        let state = &mut *self.state();
        let Some(log) = state.logs.get(name) else {
            return;
        };
        if !log.files.is_open() && state.open >= MOST_OPEN {
            let open = state.logs.values_mut().filter(|log| log.files.is_open());
            if let Some(oldest) = open.min_by_key(|log| log.used) {
                oldest.files.close();
                state.open -= 1;
            }
        }
        state.uses += 1;
        if let Some(log) = state.logs.get_mut(name) {
            let was_open = log.files.is_open();
            log.used = state.uses;
            log.files.write(line);
            match (was_open, log.files.is_open()) {
                (false, true) => state.open += 1,
                (true, false) => state.open -= 1,
                _ => {}
            }
        }
    }
}

/// Finds the name of the log in a line.
#[derive(Default)]
struct FindLog(Option<String>);

impl Visit for FindLog {
    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
    fn record_str(&mut self, field: &Field, value: &str) {
        // The first one is of the macro.
        if field.name() == "log" && self.0.is_none() {
            self.0 = Some(value.to_owned());
        }
    }
}

fn is_own(line: &Metadata<'_>) -> bool {
    line.is_event() && line.name() == OWN_LOG
}

fn log_of(event: &Event<'_>) -> Option<String> {
    if !is_own(event.metadata()) {
        return None;
    }
    let mut found = FindLog::default();
    event.record(&mut found);
    found.0
}

/// Lets only lines through that have a file of their own. Spans too, because they have the request.
pub(crate) struct IsOwn(pub(crate) Arc<OwnLogs>);

impl<S> Filter<S> for IsOwn {
    fn enabled(&self, line: &Metadata<'_>, _: &Context<'_, S>) -> bool {
        line.is_span() || is_own(line)
    }

    fn callsite_enabled(&self, line: &'static Metadata<'static>) -> Interest {
        match (line.is_span(), is_own(line)) {
            (true, _) => Interest::always(),
            // `event_enabled` decides, and it only counts after a "sometimes".
            (_, true) => Interest::sometimes(),
            _ => Interest::never(),
        }
    }

    fn event_enabled(&self, event: &Event<'_>, _: &Context<'_, S>) -> bool {
        log_of(event).is_some_and(|name| self.0.has(&name))
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::TRACE)
    }
}

/// Keeps lines with a file of their own out of the usual log, except problems.
pub(crate) struct NotOwn(pub(crate) Option<Arc<OwnLogs>>);

impl<S> Filter<S> for NotOwn {
    fn enabled(&self, _: &Metadata<'_>, _: &Context<'_, S>) -> bool {
        true
    }

    fn callsite_enabled(&self, line: &'static Metadata<'static>) -> Interest {
        match is_own(line) {
            true => Interest::sometimes(),
            false => Interest::always(),
        }
    }

    fn event_enabled(&self, event: &Event<'_>, _: &Context<'_, S>) -> bool {
        // Their files have nothing below `INFO`.
        *event.metadata().level() != Level::INFO
            || !self
                .0
                .as_ref()
                .is_some_and(|logs| log_of(event).is_some_and(|name| logs.has(&name)))
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::TRACE)
    }
}

thread_local! {
    /// The log of the line that is written next. The writer does not get the line itself.
    static NEXT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The same format, and remembers the log.
pub(crate) struct Named<E>(pub(crate) E);

impl<S, N, E> FormatEvent<S, N> for Named<E>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    E: FormatEvent<S, N>,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        self.0.format_event(context, writer, event)?;
        // Afterwards, because a field can write a line of its own while it is made into text.
        NEXT.set(log_of(event).unwrap_or_default());
        Ok(())
    }
}

pub(crate) struct Line<'a> {
    logs: &'a OwnLogs,
    name: String,
}

impl Write for Line<'_> {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        self.logs.write(&self.name, line);
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Writes each line to the file of its log.
pub(crate) struct ToOwn(pub(crate) Arc<OwnLogs>);

impl<'a> MakeWriter<'a> for ToOwn {
    type Writer = Line<'a>;

    fn make_writer(&'a self) -> Line<'a> {
        Line {
            logs: &self.0,
            name: NEXT.take(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU32;
    use std::time::{Duration, Instant};

    use ecomminux_kernel::own_log;
    use tracing_subscriber::Layer;
    use tracing_subscriber::fmt::layer;
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;
    use crate::log::{LogFormat, own_lines};

    /// It is removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("ecomminux-own-{}-{next}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn logs(&self) -> Arc<OwnLogs> {
            let names = Names::new(&self.0.join("shop.log")).unwrap();
            let complaints = Arc::new(Complaints::new(LogFormat::Text));
            Arc::new(OwnLogs::new(names, 1000, complaints))
        }

        /// The text of each log.
        fn texts(&self) -> BTreeMap<String, String> {
            let files = std::fs::read_dir(self.0.join("shop.own")).unwrap();
            let read = |file: io::Result<std::fs::DirEntry>| {
                let file = file.unwrap();
                let name = file.file_name().into_string().unwrap();
                let name = name.split('.').next().unwrap().to_owned();
                (name, std::fs::read_to_string(file.path()).unwrap())
            };
            files.map(read).collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Clone, Default)]
    struct Usual(Arc<Mutex<Vec<u8>>>);

    impl Usual {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl Write for Usual {
        fn write(&mut self, line: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(line)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// As in the running shop.
    fn subscriber(logs: &Arc<OwnLogs>, usual: &Usual) -> impl Subscriber + Send + Sync + use<> {
        let usual = usual.clone();
        let filter = NotOwn(Some(Arc::clone(logs)));
        tracing_subscriber::registry()
            .with(own_lines(LogFormat::Text, Arc::clone(logs)))
            .with(
                layer()
                    .with_ansi(false)
                    .with_writer(move || usual.clone())
                    .with_filter(filter),
            )
    }

    fn log(name: &str) -> OwnLog {
        OwnLog::new(name).unwrap()
    }

    /// SC-002.
    #[test]
    fn many_names_and_threads_get_whole_lines_in_the_right_files() {
        let (folder, usual) = (Folder::new(), Usual::default());
        let logs = folder.logs();
        let dispatch = tracing::Dispatch::new(subscriber(&logs, &usual));
        let end = "x".repeat(200);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (dispatch, end) = (&dispatch, &end);
                scope.spawn(move || {
                    tracing::dispatcher::with_default(dispatch, || {
                        for number in 0..2500 {
                            let name = (number * 7 + thread) % 500;
                            let log = log(&format!("supplier-{name}"));
                            own_log!(log, INFO, name, thread, number, end, "line");
                        }
                    });
                });
            }
        });
        let texts = folder.texts();
        assert_eq!(texts.len(), 500);
        let mut lines = Vec::new();
        for (name, text) in &texts {
            let number = name.strip_prefix("supplier-").unwrap();
            for line in text.lines() {
                assert!(line.contains(&format!(" name={number} ")), "{name}: {line}");
                assert!(line.ends_with(&format!("end=\"{end}\"")), "{line}");
                lines.push(line.split_once("thread=").unwrap().1);
            }
        }
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), 20_000);
        assert_eq!(usual.text(), "");
        let state = logs.state();
        let open = state.logs.values().filter(|log| log.files.is_open());
        assert_eq!((state.open, open.count()), (MOST_OPEN, MOST_OPEN));
    }

    #[test]
    fn problems_and_too_many_names_are_in_the_usual_log() {
        let (folder, usual) = (Folder::new(), Usual::default());
        let logs = folder.logs();
        tracing::subscriber::with_default(subscriber(&logs, &usual), || {
            own_log!(log("a"), INFO, "only there");
            own_log!(log("a"), WARN, "a warning");
            own_log!(log("a"), ERROR, "an error");
            tracing::info!(log = "a", "not of the macro");
            // Without the check of `OwnLog`, this would be a path.
            tracing::info!(name: OWN_LOG, log = "../../x", "a path");
            assert!(!logs.has_too_many());
            for number in 0..MOST_NAMES {
                own_log!(log(&format!("n{number}")), INFO, number);
            }
            own_log!(log("a"), INFO, "still there");
        });
        assert!(logs.has_too_many());
        let texts = folder.texts();
        assert_eq!(texts.len(), MOST_NAMES);
        for text in ["only there", "a warning", "an error", "still there"] {
            assert!(texts["a"].contains(text), "{text}");
        }
        assert_eq!(texts["a"].lines().count(), 4);
        let usual = usual.text();
        for text in ["a warning", "an error", "not of the macro", "a path"] {
            assert!(usual.contains(text), "{text}");
        }
        assert!(usual.contains(&format!("log=\"n{}\"", MOST_NAMES - 1)));
        assert_eq!(usual.lines().count(), 5, "{usual}");
        let around = std::fs::read_dir(&folder.0).unwrap();
        assert_eq!(around.count(), 1);
    }

    #[test]
    fn a_line_made_inside_of_another_changes_nothing() {
        struct Talks;
        impl fmt::Display for Talks {
            fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                own_log!(log("inner"), INFO, "from inside");
                to.write_str("talked")
            }
        }
        let (folder, usual) = (Folder::new(), Usual::default());
        let logs = folder.logs();
        // Only the log of the whole program hears of a line inside of another.
        tracing::subscriber::set_global_default(subscriber(&logs, &usual)).unwrap();
        own_log!(log("outer"), INFO, field = %Talks, "from outside");
        let texts = folder.texts();
        assert!(texts["outer"].contains("from outside"), "{texts:?}");
        assert!(!texts["outer"].contains("from inside"), "{texts:?}");
        assert!(
            texts
                .get("inner")
                .is_none_or(|text| !text.contains("from outside"))
        );
    }

    #[test]
    fn a_line_has_the_request_that_it_belongs_to() {
        let (folder, usual) = (Folder::new(), Usual::default());
        tracing::subscriber::with_default(subscriber(&folder.logs(), &usual), || {
            let _request = tracing::info_span!("request", id = "abc").entered();
            own_log!(log("a"), INFO, "inside");
        });
        let texts = folder.texts();
        assert!(texts["a"].contains("request{id=\"abc\"}"), "{texts:?}");
    }

    /// SC-003. Run it with `--release -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn a_line_takes_less_than_20_microseconds() {
        let (folder, usual) = (Folder::new(), Usual::default());
        for names in [50, 500] {
            let own: Vec<_> = (0..names).map(|name| log(&format!("p{name}"))).collect();
            let start = Instant::now();
            tracing::subscriber::with_default(subscriber(&folder.logs(), &usual), || {
                for number in 0..100_000 {
                    own_log!(
                        own[number % names],
                        INFO,
                        number,
                        "the price list was loaded"
                    );
                }
            });
            let each = start.elapsed() / 100_000;
            println!("a line with {names} names in turns: {each:?}");
            assert!(names > MOST_OPEN || each < Duration::from_micros(20));
        }
    }
}
