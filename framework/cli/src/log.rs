//! The log of the program, as text or as JSON.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fs::File;
use std::io;
use std::panic::PanicHookInfo;
use std::path::Path;
use std::sync::Arc;

use clap::ValueEnum;
use ecomminux_kernel::Registry;
use ecomminux_kernel::job::FOLLOWED;
use tracing::Subscriber;
use tracing_subscriber::filter::{EnvFilter, FilterExt, LevelFilter, dynamic_filter_fn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, fmt};

use crate::log_file::LogFile;
use crate::own_logs::{IsOwn, Named, NotOwn, OwnLogs, ToOwn};
use crate::report::{Reports, reports};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum LogFormat {
    /// For people
    #[default]
    Text,
    /// One JSON object in each line, for programs that collect logs
    Json,
}

/// For lines that the text already shows in another way, so that only reports and JSON need them.
const SHOWN: &str = "ecomminux_cli::shown";

/// The log of a command for operators. They see errors themselves, so nothing is reported.
pub(crate) fn start(format: LogFormat) {
    start_with(format, None, Places::default());
}

/// Where the lines go besides the error output.
#[derive(Default)]
pub(crate) struct Places {
    /// Everything.
    pub(crate) all: Option<LogFile>,
    /// The lines that modules write to logs of their own.
    pub(crate) own: Option<Arc<OwnLogs>>,
    /// Only the lines of the scheduled jobs.
    pub(crate) jobs: Option<File>,
}

/// Opens the file for the log of the scheduled jobs. New lines come after the old ones, and nothing is ever removed.
pub(crate) fn open_file(path: &Path) -> io::Result<File> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Each line is written at once, so several copies of the program can share the file.
    File::options().create(true).append(true).open(path)
}

/// The log of the running shop.
pub(crate) fn start_and_report(
    format: LogFormat,
    registry: &Registry,
    places: Places,
) -> Option<Reports> {
    let Some(reporter) = registry.reporter() else {
        start_with(format, None, places);
        return None;
    };
    let crates = registry.modules().map(|module| module.source());
    match reports(Arc::clone(reporter), crates) {
        Ok((listener, reports)) => {
            let listener = listener.with_filter(LevelFilter::WARN);
            start_with(format, Some(listener), places);
            Some(reports)
        }
        Err(error) => {
            start_with(format, None, places);
            tracing::error!(%error, "errors are not reported, because there is no thread for it");
            None
        }
    }
}

type Listener = tracing_subscriber::filter::Filtered<
    crate::report::Listener,
    LevelFilter,
    tracing_subscriber::Registry,
>;

/// Only the lines of followed jobs. `RUST_LOG` does not change it, so that a quiet log does not make this one empty.
fn lines_of_jobs<S>(format: LogFormat, file: File) -> impl Layer<S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    let is_followed = dynamic_filter_fn(|line, context| {
        // This filter lets no other span through, so the current one is of a job.
        line.target() == FOLLOWED || (line.is_event() && context.lookup_current().is_some())
    });
    let lines = fmt::layer().with_ansi(false).with_writer(file);
    let lines = match format {
        LogFormat::Json => lines.json().with_current_span(false).boxed(),
        LogFormat::Text => lines.boxed(),
    };
    lines
        .with_filter(LevelFilter::INFO)
        .with_filter(is_followed)
}

fn filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

/// Only the lines of logs of modules, each in the file of its log. `RUST_LOG` does not change them.
pub(crate) fn own_lines<S>(format: LogFormat, logs: Arc<OwnLogs>) -> impl Layer<S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    let filter = LevelFilter::INFO.and(IsOwn(Arc::clone(&logs)));
    let lines = fmt::layer().with_ansi(false).with_writer(ToOwn(logs));
    let lines = match format {
        LogFormat::Json => lines
            .json()
            .with_current_span(false)
            .map_event_format(Named)
            .boxed(),
        LogFormat::Text => lines.map_event_format(Named).boxed(),
    };
    lines.with_filter(filter)
}

/// Everything, also what the error output shows in another way.
fn all_lines<S>(format: LogFormat, file: LogFile, own: Option<Arc<OwnLogs>>) -> impl Layer<S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    let lines = fmt::layer().with_ansi(false).with_writer(file);
    let lines = match format {
        LogFormat::Json => lines.json().with_current_span(false).boxed(),
        LogFormat::Text => lines.boxed(),
    };
    lines.with_filter(filter().and(NotOwn(own)))
}

fn start_with(format: LogFormat, listener: Option<Listener>, places: Places) {
    let filter = filter().and(NotOwn(places.own.clone()));
    let lines = fmt::layer().with_writer(io::stderr);
    let lines = match format {
        LogFormat::Json => lines
            .json()
            .with_current_span(false)
            .with_filter(filter)
            .boxed(),
        LogFormat::Text => {
            let shown = tracing_subscriber::filter::filter_fn(|line| line.target() != SHOWN);
            lines.with_filter(filter).with_filter(shown).boxed()
        }
    };
    tracing_subscriber::registry()
        .with(listener)
        // Before the error output: they share the text of the spans, and a file must not have codes for colours.
        .with(places.own.clone().map(|logs| own_lines(format, logs)))
        .with(places.all.map(|file| all_lines(format, file, places.own)))
        .with(places.jobs.map(|file| lines_of_jobs(format, file)))
        .with(lines)
        .init();
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if format == LogFormat::Text {
            before(panic);
        }
        log_panic(panic);
    }));
}

fn log_panic(panic: &PanicHookInfo<'_>) {
    let place = panic.location().map(ToString::to_string);
    let place = place.unwrap_or_default();
    // It can have private data, so its name is not one that is reported.
    let text = panic.payload_as_str().unwrap_or("no text");
    let backtrace = Backtrace::capture();
    let backtrace =
        (backtrace.status() == BacktraceStatus::Captured).then(|| backtrace.to_string());
    tracing::error!(target: SHOWN, place, text, backtrace, "a panic");
}

/// Shows why the shop stopped.
pub(crate) fn stopped(format: LogFormat, error: &dyn std::error::Error) {
    if format == LogFormat::Text {
        eprintln!("error: {error}");
    }
    let error = error.to_string();
    tracing::error!(target: SHOWN, error, "the program stopped");
}
