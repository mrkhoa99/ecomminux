//! The log of the program, as text or as JSON.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::io;
use std::panic::PanicHookInfo;
use std::sync::Arc;

use clap::ValueEnum;
use ecomminux_kernel::Registry;
use tracing_subscriber::filter::{EnvFilter, LevelFilter};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, fmt};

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
    start_with(format, None);
}

/// The log of the running shop.
pub(crate) fn start_and_report(format: LogFormat, registry: &Registry) -> Option<Reports> {
    let Some(reporter) = registry.reporter() else {
        start_with(format, None);
        return None;
    };
    let crates = registry.modules().map(|module| module.source());
    match reports(Arc::clone(reporter), crates) {
        Ok((listener, reports)) => {
            let listener = listener.with_filter(LevelFilter::WARN);
            start_with(format, Some(listener));
            Some(reports)
        }
        Err(error) => {
            start_with(format, None);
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

fn start_with(format: LogFormat, listener: Option<Listener>) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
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
