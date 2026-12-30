//! The log in files: one or more for each day, and for each month in logs of modules and of the scheduled jobs. See [`log_backup`](crate::log_backup) for what happens to old ones.

use std::collections::HashMap;
use std::fs::{DirEntry, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use ecomminux_kernel::log::OwnLog;
use humantime::format_rfc3339_seconds;
use tracing_subscriber::fmt::MakeWriter;

use crate::log::LogFormat;

pub(crate) const MB: u64 = 1 << 20;
/// How long `2026-12-29` and `2026-12` are.
const DATE: usize = 10;
const MONTH: usize = 7;
pub(crate) const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Another copy of the program can fill the file too, or somebody can delete it.
const LOOK_EVERY: Duration = Duration::from_secs(1);
const LOOK_AFTER: u64 = MB;
const COMPLAIN_EVERY: Duration = Duration::from_secs(60);

/// How large one file gets, if all of them may have so many megabytes. The backup has it in memory, compressed.
fn most_of_one(megabytes: u32) -> u64 {
    (u64::from(megabytes) * MB / 10).min(100 * MB)
}

/// The day, such as `2026-12-29`, or the month, such as `2026-12`, and the number of the file in it. A later file of the
/// same log is greater.
pub(crate) type Age = (String, u32);

/// The files of one log, with their sizes.
type Found = Vec<(Age, u64)>;

/// The names of the files. Everything else in the folder belongs to somebody else.
#[derive(Clone, Debug)]
pub(crate) struct Names {
    folder: PathBuf,
    /// `shop` and `.log` for `shop.log`.
    start: String,
    end: String,
    /// Before the name in the backup, where all files are in one folder.
    before: String,
    /// Logs of modules and of the scheduled jobs are often small, so each day would make too many files.
    by_month: bool,
}

impl Names {
    pub(crate) fn new(path: &Path) -> io::Result<Self> {
        let wrong = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "this is not the name of a file",
            )
        };
        let text = |part: &std::ffi::OsStr| part.to_str().map(str::to_owned).ok_or_else(wrong);
        let end = path.extension().map(text).transpose()?;
        // `foo/` would silently become the file `foo`.
        if path
            .as_os_str()
            .to_str()
            .is_none_or(|path| path.ends_with('/'))
        {
            return Err(wrong());
        }
        Ok(Self {
            folder: path.parent().map(Path::to_owned).unwrap_or_default(),
            start: text(path.file_stem().ok_or_else(wrong)?)?,
            end: end.map(|end| format!(".{end}")).unwrap_or_default(),
            before: String::new(),
            by_month: false,
        })
    }

    pub(crate) fn by_month(self) -> Self {
        Self {
            by_month: true,
            ..self
        }
    }

    /// The files of a log of a module. Their folder is only for them, so no module gets into another log.
    pub(crate) fn own(&self, log: &OwnLog) -> Self {
        Self {
            folder: self.folder.join(format!("{}.own", self.start)),
            start: log.name().to_owned(),
            end: self.end.clone(),
            before: format!("{}.own.", self.start),
            by_month: true,
        }
    }

    /// The day or month of the file for this time.
    pub(crate) fn part_of(&self, time: SystemTime) -> String {
        let mut text = day(time);
        if self.by_month {
            text.truncate(MONTH);
        }
        text
    }

    fn folder(&self) -> &Path {
        // The path of a file without a folder has an empty one, which cannot be read.
        match self.folder.as_os_str().is_empty() {
            true => Path::new("."),
            false => &self.folder,
        }
    }

    /// The log of the shop, and all logs of modules that have a file, also if no module uses them any more.
    pub(crate) fn with_own(&self) -> io::Result<Vec<(Self, Found)>> {
        let mut logs = vec![(self.clone(), self.all()?)];
        let files = match std::fs::read_dir(self.folder.join(format!("{}.own", self.start))) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(logs),
            files => files?,
        };
        // The folder is read only once, because there can be many logs.
        let mut own: HashMap<OwnLog, (Self, Found)> = HashMap::new();
        for file in files {
            let file = file?;
            let name = file.file_name();
            let name = name.to_str().and_then(|name| name.split('.').next());
            let Some(Ok(log)) = name.map(OwnLog::new) else {
                continue;
            };
            let (names, found) = own
                .entry(log)
                .or_insert_with_key(|log| (self.own(log), Vec::new()));
            found.extend(names.file(&file));
        }
        for (_, (names, mut found)) in own {
            found.sort_unstable();
            logs.push((names, found));
        }
        Ok(logs)
    }

    pub(crate) fn path(&self, (day, number): &Age) -> PathBuf {
        let (start, end) = (&self.start, &self.end);
        self.folder().join(match number {
            1 => format!("{start}.{day}{end}"),
            _ => format!("{start}.{day}.{number}{end}"),
        })
    }

    /// The fingerprint makes it another one for each server.
    pub(crate) fn in_backup(&self, (day, number): &Age, fingerprint: &str) -> String {
        let (before, start, end) = (&self.before, &self.start, &self.end);
        format!("{before}{start}.{day}.{number}.{fingerprint}{end}.gz")
    }

    fn age(&self, name: &str) -> Option<Age> {
        let middle = name.strip_prefix(&self.start)?.strip_suffix(&self.end)?;
        let middle = middle.strip_prefix('.')?;
        let (day, number) = match middle.split_once('.') {
            None => (middle, 1),
            Some((day, number)) => (day, number.parse().ok().filter(|&number| number > 1)?),
        };
        let length = if self.by_month { MONTH } else { DATE };
        let is_day = day.len() == length
            && day.bytes().enumerate().all(|(at, byte)| match at {
                4 | 7 => byte == b'-',
                _ => byte.is_ascii_digit(),
            });
        let age = (day.to_owned(), number);
        // Not `shop.2026-12-29.02.log`, which the program never writes.
        let is_own = is_day && self.path(&age).file_name()? == name;
        is_own.then_some(age)
    }

    fn file(&self, file: &DirEntry) -> Option<(Age, u64)> {
        let age = self.age(file.file_name().to_str()?)?;
        // Another copy can have deleted it just now. A link is not a file, so it stays.
        let about = file.metadata().ok().filter(|about| about.is_file())?;
        Some((age, about.len()))
    }

    /// The oldest first, with their sizes.
    pub(crate) fn all(&self) -> io::Result<Found> {
        let mut all = Vec::new();
        for file in std::fs::read_dir(self.folder())? {
            all.extend(self.file(&file?));
        }
        all.sort_unstable();
        Ok(all)
    }
}

pub(crate) fn day(time: SystemTime) -> String {
    let mut text = format_rfc3339_seconds(time).to_string();
    text.truncate(DATE);
    text
}

struct Open {
    age: Age,
    file: File,
    looked: Instant,
    /// Bytes of this copy since then.
    written: u64,
}

/// Says that a file cannot be written, but not too often. All files share it, because they have the same problem.
pub(crate) struct Complaints {
    format: LogFormat,
    last: Mutex<Option<Instant>>,
}

impl Complaints {
    pub(crate) fn new(format: LogFormat) -> Self {
        Self {
            format,
            last: Mutex::default(),
        }
    }

    fn add(&self, error: &io::Error) {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.is_none_or(|last| last.elapsed() >= COMPLAIN_EVERY) {
            *last = Some(Instant::now());
            complain(self.format, error);
        }
    }
}

/// Chooses the file for each line.
pub(crate) struct Files {
    names: Names,
    most: u64,
    open: Option<Open>,
    /// The file that was closed.
    last: Option<Age>,
    /// When opening has failed.
    failed: Option<Instant>,
    complaints: Arc<Complaints>,
}

impl Files {
    pub(crate) fn new(names: Names, megabytes: u32, complaints: Arc<Complaints>) -> Self {
        Self {
            names,
            most: most_of_one(megabytes),
            open: None,
            last: None,
            failed: None,
            complaints,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The next line opens it again.
    pub(crate) fn close(&mut self) {
        self.last = self.open.take().map(|open| open.age);
    }

    /// The file for now, opened if needed.
    fn current(&mut self, now: SystemTime) -> io::Result<&mut Open> {
        let is_right = self
            .open
            .as_ref()
            .is_some_and(|open| open.looked.elapsed() < LOOK_EVERY && open.written < LOOK_AFTER);
        if !is_right {
            self.look(&self.names.part_of(now))?;
        }
        self.open
            .as_mut()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn look(&mut self, today: &str) -> io::Result<()> {
        let limit = self.most;
        if let Some(open) = &mut self.open
            && open.age.0 == today
            && is_same(&open.file, &self.names.path(&open.age))
            && open.file.metadata()?.len() < limit
        {
            (open.looked, open.written) = (Instant::now(), 0);
            return Ok(());
        }
        self.open = None;
        // Looking at all files takes long if there are many logs.
        if let Some(age) = self.last.take()
            && age.0 == today
            && std::fs::metadata(self.names.path(&age)).is_ok_and(|about| about.len() < limit)
        {
            return self.open(age);
        }
        std::fs::create_dir_all(self.names.folder())?;
        let newest = self.names.all()?.pop().filter(|(age, _)| age.0 == today);
        let number = match newest {
            None => 1,
            Some(((_, number), size)) if size < limit => number,
            Some(((_, number), _)) => number + 1,
        };
        self.open((today.to_owned(), number))
    }

    fn open(&mut self, age: Age) -> io::Result<()> {
        let file = open(&self.names.path(&age))?;
        self.open = Some(Open {
            age,
            file,
            looked: Instant::now(),
            written: 0,
        });
        Ok(())
    }

    /// Never fails: the shop goes on without the file.
    pub(crate) fn write(&mut self, line: &[u8]) {
        if self
            .failed
            .is_some_and(|failed| failed.elapsed() < LOOK_EVERY)
        {
            return;
        }
        let written = self.current(SystemTime::now()).and_then(|open| {
            open.written += u64::try_from(line.len()).unwrap_or(u64::MAX);
            // At once, so that lines of several copies do not mix.
            open.file.write_all(line)
        });
        self.failed = None;
        if let Err(error) = written {
            // The next try opens it again.
            self.open = None;
            self.failed = Some(Instant::now());
            self.complaints.add(&error);
        }
    }
}

/// Not with `tracing`, because the line would come back to this file.
fn complain(format: LogFormat, error: &io::Error) {
    const TEXT: &str = "the log file cannot be written";
    let time = humantime::format_rfc3339_micros(SystemTime::now());
    // The kind has only plain words, so it needs no quoting.
    let error = error.kind();
    let line = match format {
        LogFormat::Text => format!("{time} ERROR {}: {TEXT} error={error}\n", module_path!()),
        LogFormat::Json => format!(
            "{{\"timestamp\":\"{time}\",\"level\":\"ERROR\",\"fields\":{{\"message\":\"{TEXT}\",\"error\":\"{error}\"}},\"target\":\"{}\"}}\n",
            module_path!()
        ),
    };
    let _ = io::stderr().write_all(line.as_bytes());
}

/// New files are only for the user of the program and the group, because a log can have private data.
pub(crate) fn open(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o640);
    options.open(path)
}

/// Is the open file still the one with this name?
#[cfg(unix)]
fn is_same(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |about: std::fs::Metadata| (about.dev(), about.ino());
    match (file.metadata(), std::fs::metadata(path)) {
        (Ok(open), Ok(named)) => id(open) == id(named),
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_same(_: &File, path: &Path) -> bool {
    path.exists()
}

/// Gets every line of the log.
pub(crate) struct LogFile(Mutex<Files>);

impl LogFile {
    /// Opens the file at once, so that a mistake is found at the start.
    pub(crate) fn new(
        names: Names,
        megabytes: u32,
        complaints: Arc<Complaints>,
    ) -> io::Result<Self> {
        let mut files = Files::new(names, megabytes, complaints);
        files.current(SystemTime::now())?;
        Ok(Self(Mutex::new(files)))
    }

    fn write(&self, line: &[u8]) {
        // A panic while writing must not end the log.
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files.write(line);
    }
}

pub(crate) struct Line<'a>(&'a LogFile);

impl Write for Line<'_> {
    /// Never fails: the shop goes on without the file.
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        self.0.write(line);
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogFile {
    type Writer = Line<'a>;

    fn make_writer(&'a self) -> Line<'a> {
        Line(self)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// It is removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("ecomminux-log-{}-{next}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn add(&self, name: &str, megabytes: u64) {
            let file = File::create(self.0.join(name)).unwrap();
            file.set_len(megabytes * MB).unwrap();
        }

        fn log(&self, megabytes: u32) -> LogFile {
            let names = Names::new(&self.0.join("shop.log")).unwrap();
            LogFile::new(names, megabytes, Arc::new(Complaints::new(LogFormat::Text))).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let files = std::fs::read_dir(&self.0).unwrap();
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort_unstable();
            names
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn days_ago(days: u32) -> String {
        day(SystemTime::now() - DAY * days)
    }

    /// As if a second had passed.
    fn wait(log: &LogFile) {
        let mut files = log.0.lock().unwrap();
        files.failed = None;
        if let Some(open) = &mut files.open {
            open.written = LOOK_AFTER;
        }
    }

    #[test]
    fn each_day_has_its_own_file() {
        let folder = Folder::new();
        let log = folder.log(1000);
        log.write(b"one\n");
        let today = days_ago(0);
        assert_eq!(folder.names(), [format!("shop.{today}.log")]);
        // As at midnight: the open file is the one of yesterday.
        let yesterday = days_ago(1);
        let path = |day: &str| folder.0.join(format!("shop.{day}.log"));
        std::fs::rename(path(&today), path(&yesterday)).unwrap();
        log.0.lock().unwrap().open.as_mut().unwrap().age.0 = yesterday.clone();
        wait(&log);
        log.write(b"two\n");
        assert_eq!(folder.read(&format!("shop.{yesterday}.log")), "one\n");
        assert_eq!(folder.read(&format!("shop.{today}.log")), "two\n");
        assert_eq!(day(SystemTime::UNIX_EPOCH + DAY * 20_000), "2024-10-04");
    }

    #[test]
    fn only_own_names_are_known() {
        let names = Names::new(Path::new("logs/shop.log")).unwrap();
        for own in [
            "shop.2026-12-29.log",
            "shop.2026-12-29.2.log",
            "shop.2026-12-29.10.log",
        ] {
            assert_eq!(
                names.path(&names.age(own).unwrap()),
                Path::new("logs").join(own)
            );
        }
        for other in [
            "shop.log",
            "shop-b.2026-12-29.log",
            "shop.2026-12-29.log.gz",
            "shop.2026-12-29.02.log",
            "shop.2026-12-29.1.log",
            "shop.2026-12-29.+2.log",
            "shop.2026-12-29.txt",
            "shop.b.2026-12-29.log",
            "shop.2026_12_29.log",
            "shop.2026-12-29.2.0123456789ab.log.gz",
            "shop.2026-12.log",
        ] {
            assert_eq!(names.age(other), None, "{other}");
        }
        let names = names.own(&OwnLog::new("prices").unwrap());
        for own in ["prices.2026-12.log", "prices.2026-12.2.log"] {
            assert_eq!(
                names.path(&names.age(own).unwrap()),
                Path::new("logs/shop.own").join(own)
            );
        }
        for other in [
            "prices.2026-12-29.log",
            "prices.2026-1.log",
            "prices.2026-12.1.log",
            "prices-2.2026-12.log",
        ] {
            assert_eq!(names.age(other), None, "{other}");
        }
    }

    #[test]
    fn a_full_file_ends_and_10_comes_after_9() {
        let folder = Folder::new();
        let today = days_ago(0);
        folder.add(&format!("shop.{today}.9.log"), 0);
        folder.add(&format!("shop.{today}.10.log"), 1);
        let log = folder.log(10);
        log.write(b"new\n");
        assert_eq!(folder.read(&format!("shop.{today}.11.log")), "new\n");
        let line = "x".repeat(1023) + "\n";
        for _ in 0..3 * 1024 {
            log.write(line.as_bytes());
        }
        let files = log.0.lock().unwrap().names.all().unwrap();
        assert!(files.len() >= 5, "{}", files.len());
        assert!(files.iter().all(|(_, size)| *size <= 2 * MB));
    }

    #[test]
    fn copies_share_the_files_and_no_line_is_cut_or_lost() {
        let folder = Folder::new();
        // Each one is its own copy of the program.
        let copies: Vec<_> = (0..4).map(|_| folder.log(1000)).collect();
        std::thread::scope(|scope| {
            for (copy, log) in copies.iter().enumerate() {
                scope.spawn(move || {
                    for number in 0..5000 {
                        log.write(format!("{copy} {number} {}\n", "x".repeat(100)).as_bytes());
                    }
                });
            }
        });
        let text = folder.read(&format!("shop.{}.log", days_ago(0)));
        let mut lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 20_000);
        assert!(lines.iter().all(|line| line.ends_with(&"x".repeat(100))));
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), 20_000);
    }

    #[test]
    fn a_deleted_or_moved_file_begins_again() {
        let folder = Folder::new();
        let log = folder.log(1000);
        log.write(b"one\n");
        let name = format!("shop.{}.log", days_ago(0));
        std::fs::rename(folder.0.join(&name), folder.0.join("moved")).unwrap();
        wait(&log);
        log.write(b"two\n");
        assert_eq!(
            (folder.read("moved"), folder.read(&name)),
            ("one\n".into(), "two\n".into())
        );
        // The whole folder, too.
        std::fs::remove_dir_all(&folder.0).unwrap();
        wait(&log);
        log.write(b"three\n");
        assert_eq!(folder.read(&name), "three\n");
    }

    /// SC-003. Run it with `--release -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn a_line_takes_less_than_20_microseconds() {
        let folder = Folder::new();
        let log = folder.log(1000);
        let line = "x".repeat(199) + "\n";
        let start = Instant::now();
        for _ in 0..200_000 {
            log.write(line.as_bytes());
        }
        let each = start.elapsed() / 200_000;
        println!("a line: {each:?}");
        assert!(each < Duration::from_micros(20));
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_folder_does_not_stop_the_shop() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new();
        let log = folder.log(1000);
        let name = format!("shop.{}.log", days_ago(0));
        let mode = std::fs::metadata(folder.0.join(&name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o007, 0);
        // A file where the folder was. Permissions would not stop the user root.
        std::fs::remove_dir_all(&folder.0).unwrap();
        std::fs::write(&folder.0, "").unwrap();
        wait(&log);
        log.write(b"lost\n");
        assert!(
            log.0
                .lock()
                .unwrap()
                .complaints
                .last
                .lock()
                .unwrap()
                .is_some()
        );
        std::fs::remove_file(&folder.0).unwrap();
        log.write(b"too early\n");
        wait(&log);
        log.write(b"here again\n");
        assert_eq!(folder.read(&name), "here again\n");
    }

    #[test]
    fn a_name_is_needed() {
        for wrong in ["", "/", "..", "logs/"] {
            assert!(Names::new(Path::new(wrong)).is_err(), "{wrong}");
        }
        let names = Names::new(Path::new("shop")).unwrap();
        let age = names.age("shop.2026-12-29.3").unwrap();
        assert_eq!(names.path(&age), Path::new("./shop.2026-12-29.3"));
    }
}
