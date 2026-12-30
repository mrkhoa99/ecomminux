#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::atomic::{AtomicBool, Ordering};

use ecomminux_kernel::report::Sending;
use tracing_subscriber::layer::SubscriberExt;

use super::*;

/// A service outside that remembers what it gets.
#[derive(Default)]
struct Service {
    got: Mutex<Vec<Report>>,
    calls: Mutex<Vec<Instant>>,
    /// Refuses everything.
    fails: AtomicBool,
    /// Never answers.
    hangs: AtomicBool,
    panics: AtomicBool,
}

impl Reporter for Service {
    fn send<'a>(&'a self, reports: &'a [Report]) -> Sending<'a> {
        Box::pin(async move {
            self.calls.lock().unwrap().push(Instant::now());
            assert!(!self.panics.load(Ordering::Relaxed), "on purpose");
            if self.hangs.load(Ordering::Relaxed) {
                std::future::pending::<()>().await;
            }
            if self.fails.load(Ordering::Relaxed) {
                return Err("no".to_owned());
            }
            self.got.lock().unwrap().extend_from_slice(reports);
            Ok(())
        })
    }
}

const SOON: Duration = Duration::from_millis(200);

/// Runs some work with a log that goes only to the service, and gives what it has got at the end.
fn reported(service: &Arc<Service>, again_after: Duration, work: impl FnOnce()) -> Vec<Report> {
    let reporter = Arc::clone(service) as Arc<dyn Reporter>;
    let sources = ["ecomminux_cli_shop::Shop"].into_iter();
    let (listener, reports) = reports_after(reporter, sources, again_after, SOON).unwrap();
    let log = tracing_subscriber::registry().with(listener);
    tracing::subscriber::with_default(log, work);
    reports.finish();
    service.got.lock().unwrap().clone()
}

fn count(reports: &[Report]) -> u64 {
    reports.iter().map(|report| report.count).sum()
}

#[test]
fn an_error_has_what_helps_to_find_it() {
    let service = Arc::<Service>::default();
    let got = reported(&service, AGAIN_AFTER, || {
        let request =
            tracing::error_span!(target: "ecomminux_http::request", "request", id = "ab12");
        let _in_request = request.enter();
        let _inner = tracing::error_span!("other", id = "wrong").entered();
        let _part =
            tracing::error_span!(target: "ecomminux_http::load", "part", id = "wrong").entered();
        tracing::error!(
            command = "shop.save",
            cause = "broken",
            attempts = 3,
            last = true,
            "failed"
        );
        tracing::info!("not a problem");
    });
    let [report] = &got[..] else {
        panic!("{got:?}")
    };
    assert_eq!(report.level, ReportLevel::Error);
    assert_eq!(report.source, "ecomminux_cli::report::tests");
    assert!(
        report
            .place
            .as_ref()
            .unwrap()
            .starts_with("framework/cli/src/report/tests.rs:")
    );
    assert_eq!(report.message.as_deref(), Some("failed"));
    assert_eq!(report.request.as_deref(), Some("ab12"));
    let fields = [
        ("attempts", "3"),
        ("cause", "broken"),
        ("command", "shop.save"),
        ("last", "true"),
    ];
    let fields = fields.map(|(name, text)| (name, text.to_owned()));
    assert_eq!(report.fields, BTreeMap::from(fields));
}

#[test]
fn private_texts_stay_in_the_log() {
    const SECRET: &str = "anna@example.com";
    let service = Arc::<Service>::default();
    let got = reported(&service, AGAIN_AFTER, || {
        let error = io::Error::other(SECRET);
        let _span = tracing::error_span!("work", cause = SECRET, name = SECRET).entered();
        tracing::error!(error = %error, "one");
        tracing::error!(
            ?error,
            text = SECRET,
            address = SECRET,
            caller = SECRET,
            "two"
        );
        tracing::warn!(error = &error as &dyn std::error::Error, "three");
        // A library can use the same names as we do.
        tracing::error!(target: "sqlx::query", cause = SECRET, number = 7, "{SECRET}");
        tracing::warn!(target: "log", n = 1, "log.target" = "old_library::part", "{SECRET}");
        // Nearly the name of a crate with a module.
        tracing::error!(target: "ecomminux", cause = SECRET, "{SECRET}");
        tracing::error!(target: "shop::Shop", cause = SECRET, "{SECRET}");
    });
    assert_eq!(count(&got), 7);
    assert!(!format!("{got:?}").contains(SECRET), "{got:?}");
    let outside: Vec<_> = got
        .iter()
        .filter(|report| report.message.is_none())
        .collect();
    let mut sources: Vec<_> = outside.iter().map(|report| &*report.source).collect();
    sources.sort_unstable();
    assert_eq!(sources, ["ecomminux", "old_library", "shop", "sqlx"]);
    assert!(
        outside
            .iter()
            .all(|r| r.place.is_none() && r.fields.is_empty())
    );
}

#[test]
fn the_same_error_is_sent_once_with_its_count() {
    let service = Arc::<Service>::default();
    let got = reported(&service, AGAIN_AFTER, || {
        for n in 0..1000 {
            tracing::error!(command = "shop.save", n, "failed");
        }
        tracing::error!(command = "shop.other", "failed");
        thread::sleep(SOON);
        // One is sent at once, and does not wait for the end.
        assert!(!service.got.lock().unwrap().is_empty());
    });
    assert_eq!(count(&got), 1001);
    assert!(service.calls.lock().unwrap().len() <= 4);
    let newest = got.iter().rfind(|report| report.fields.contains_key("n"));
    assert_eq!(newest.unwrap().fields["n"], "999");
}

#[test]
fn a_later_one_is_sent_after_the_pause() {
    let service = Arc::<Service>::default();
    let pause = Duration::from_millis(300);
    let begin = Instant::now();
    reported(&service, pause, || {
        while begin.elapsed() < pause * 4 {
            tracing::warn!("again and again");
            thread::sleep(Duration::from_millis(5));
        }
    });
    let calls = service.calls.lock().unwrap().clone();
    assert!((3..=6).contains(&calls.len()), "{}", calls.len());
    // The last one is sent when the program stops, without a pause. The pause begins a moment before the service is called, so two
    // calls can be a little closer. But after each pause, at most one more can have come.
    for (pauses, call) in (0..).zip(&calls[..calls.len() - 1]) {
        let after = *call - begin;
        assert!(after >= pause * pauses, "{pauses} pauses, {after:?}");
    }
}

#[test]
fn nothing_is_lost_when_the_service_is_away_for_a_while() {
    let service = Arc::<Service>::default();
    for problem in [&service.fails, &service.panics, &service.hangs] {
        service.got.lock().unwrap().clear();
        problem.store(true, Ordering::Relaxed);
        let got = reported(&service, SOON, || {
            let begin = SystemTime::now();
            for _ in 0..3 {
                tracing::error!("failed");
                thread::sleep(SOON);
            }
            assert!(service.got.lock().unwrap().is_empty());
            problem.store(false, Ordering::Relaxed);
            thread::sleep(SOON * 5);
            let first = service.got.lock().unwrap()[0].clone();
            assert!(first.first_at >= begin && first.first_at < begin + SOON);
            assert!(first.last_at >= begin + SOON * 2);
        });
        assert_eq!(count(&got), 3);
    }
}

/// Writes 100,000 different errors while the service is silent, and gives the longest time that one has needed.
fn longest_with_a_silent_service() -> Duration {
    let service = Arc::<Service>::default();
    service.hangs.store(true, Ordering::Relaxed);
    let reporter = Arc::clone(&service) as Arc<dyn Reporter>;
    let (listener, reports) =
        reports_after(reporter, [].into_iter(), AGAIN_AFTER, SEND_WITHIN).unwrap();
    let shared = Arc::clone(&reports.shared);
    let log = tracing_subscriber::registry().with(listener);
    let mut longest = Duration::ZERO;
    tracing::subscriber::with_default(log, || {
        for n in 0..100_000 {
            let command = format!("shop.command_{n}");
            let begin = Instant::now();
            tracing::error!(command, "failed");
            longest = longest.max(begin.elapsed());
        }
    });
    {
        let state = shared.state();
        assert_eq!(state.slots.len(), MOST);
        assert!(state.lost > 90_000);
    }
    let begin = Instant::now();
    reports.finish();
    assert!(begin.elapsed() < STOP_WITHIN * 2);
    longest
}

/// A busy computer can stop a program for a moment, so one of three rounds must be fast. Whoever waits for the service waits in each.
#[test]
fn nobody_waits_for_a_silent_service_and_the_memory_has_a_limit() {
    let mut rounds = (0..3).map(|_| longest_with_a_silent_service());
    let limit = Duration::from_millis(100);
    assert!(rounds.any(|longest| longest < limit), "three slow rounds");
}

#[test]
fn old_errors_make_room_for_new_ones() {
    let mut state = State::default();
    let now = SystemTime::now();
    let mut add = |n: usize| {
        let source = format!("source {n}");
        let report = Report {
            level: ReportLevel::Error,
            source: source.clone(),
            place: None,
            message: None,
            fields: BTreeMap::new(),
            request: None,
            count: 1,
            first_at: now,
            last_at: now,
        };
        let (place, message, texts) = (None, None, Vec::new());
        let key = Key {
            source,
            place,
            message,
            texts,
        };
        state.add(key, report, Duration::ZERO);
        (
            state.take(Duration::ZERO).len(),
            state.lost,
            state.slots.len(),
        )
    };
    for n in 0..MOST * 3 {
        let (sent, lost, slots) = add(n);
        assert_eq!((sent, lost), (1, 0));
        assert!(slots <= MOST);
    }
}
