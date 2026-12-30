//! The file with the log of the scheduled jobs, of a real program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{Copy, url};

/// It is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("ecomminux-{}-{name}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    /// Its folder is not there at first.
    fn file(&self) -> PathBuf {
        self.0.join("logs/schedule.log")
    }

    /// The files of all months, because a month can begin during the test.
    fn files(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(self.0.join("logs")).unwrap();
        let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
        files.sort_unstable();
        for file in &files {
            let name = file.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("schedule.20"), "{name}");
            assert_eq!(name.len(), "schedule.2026-12.log".len(), "{name}");
        }
        files
    }

    fn text(&self) -> String {
        let texts = self.files().into_iter().map(std::fs::read_to_string);
        texts.map(Result::unwrap).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs the clean-up of the night, of which one job fails, and gives the usual log.
async fn a_night(db: &PgPool, folder: &Folder, flags: &[&str], more: &[(&str, &str)]) -> String {
    let path = folder.file();
    let mut all = vec![("ECOMMINUX_SCHEDULE_LOG", path.to_str().unwrap())];
    all.extend(more);
    let copy = Copy::start_with(&url(db), "schedule", flags, &all);
    let wait = async |sql: &'static str| {
        for _ in 0..300 {
            let done = sqlx::query_scalar(sql).fetch_one(db).await;
            if done.unwrap_or(false) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("waited too long for {sql}: {}", copy.log());
    };
    wait("SELECT count(*) = 5 FROM schedule.schedule").await;
    let sql = "INSERT INTO kernel.change (kind, record_id, action, saved_at)
             VALUES ('x.old', 1, 'a', now() - interval '8 days');
         ALTER TABLE kernel.request RENAME TO away;
         UPDATE schedule.schedule SET next_at = now()";
    sqlx::raw_sql(sql).execute(db).await.unwrap();
    wait("SELECT count(*) = 4 FROM schedule.run WHERE state = 'done'").await;
    wait("SELECT count(*) = 1 FROM schedule.run WHERE state = 'waiting' AND attempts > 0").await;
    // The line comes just after the change in the database.
    tokio::time::sleep(Duration::from_millis(300)).await;
    copy.log()
}

#[sqlx::test(migrations = false)]
async fn scheduled_jobs_have_a_file_of_their_own(db: PgPool) {
    let folder = Folder::new("schedule-text");
    // With colours in the usual log.
    let log = a_night(&db, &folder, &[], &[("NO_COLOR", "")]).await;
    let text = folder.text();
    assert_eq!(text.matches("job begins").count(), 5, "{text}");
    // The reason of a failure can have private data.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for file in folder.files() {
            let about = std::fs::metadata(file).unwrap();
            assert_eq!(about.permissions().mode() & 0o007, 0);
        }
    }
    assert_eq!(text.matches("result=\"done\"").count(), 4, "{text}");
    assert_eq!(text.matches("result=\"failed\"").count(), 1, "{text}");
    // What the job writes itself, with its name.
    let own = text
        .lines()
        .find(|line| line.contains("removed old changes"));
    assert!(
        own.unwrap().contains("schedule.remove_old_changes"),
        "{text}"
    );
    assert!(!text.contains('\u{1b}'), "{text}");
    // Nothing else of the program, but the usual log has everything.
    assert!(!text.contains("address open"), "{text}");
    assert!(
        log.contains("address open") && log.contains("job begins"),
        "{log}"
    );
    // The next start keeps the old lines.
    let path = folder.file();
    let file = [("ECOMMINUX_SCHEDULE_LOG", path.to_str().unwrap())];
    Copy::start_with(&url(&db), "schedule", &[], &file).wait_until_ready();
    assert!(folder.text().starts_with(&text));
}

#[sqlx::test(migrations = false)]
async fn the_file_can_have_json_and_does_not_need_the_log(db: PgPool) {
    let folder = Folder::new("schedule-json");
    let log = a_night(&db, &folder, &["--log-format=json"], &[("RUST_LOG", "off")]).await;
    assert_eq!(log, "");
    let text = folder.text();
    let lines = text.lines().map(|line| serde_json::from_str(line).unwrap());
    let lines: Vec<Value> = lines.collect();
    let own = lines
        .iter()
        .find(|line| line["fields"]["message"] == "removed old changes");
    assert_eq!(
        own.unwrap()["spans"][0]["job"],
        "schedule.remove_old_changes"
    );
    assert!(
        lines
            .iter()
            .any(|line| line["fields"]["result"] == "failed")
    );
}

#[sqlx::test(migrations = false)]
async fn a_file_that_cannot_be_used_stops_the_start(db: PgPool) {
    let folder = std::env::temp_dir();
    let file = [("ECOMMINUX_SCHEDULE_LOG", folder.to_str().unwrap())];
    let mut copy = Copy::start_with(&url(&db), "schedule", &[], &file);
    assert_eq!(copy.exit_code(), 2);
    let log = copy.log();
    assert!(
        log.starts_with(
            "error: cannot write the log of the scheduled jobs (ECOMMINUX_SCHEDULE_LOG): "
        ),
        "{log}"
    );
    assert_eq!(log.lines().count(), 1, "{log}");
}

/// The log of the shop is not needed for it.
#[sqlx::test(migrations = false)]
async fn an_old_file_goes_to_the_backup(db: PgPool) {
    let folder = Folder::new("schedule-backup");
    let (logs, backup) = (folder.0.join("logs"), folder.0.join("backup"));
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::create_dir(&backup).unwrap();
    let old = logs.join("schedule.2020-01.log");
    std::fs::write(&old, "an old line\n").unwrap();
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let file = std::fs::File::options().append(true).open(&old).unwrap();
    file.set_modified(long_ago).unwrap();
    // From an older version, which had one file for ever.
    std::fs::write(folder.file(), "every line from before\n").unwrap();
    let path = folder.file();
    let places = [
        ("ECOMMINUX_SCHEDULE_LOG", path.to_str().unwrap()),
        ("ECOMMINUX_LOG_BACKUP", backup.to_str().unwrap()),
    ];
    let copy = Copy::start_with(&url(&db), "schedule", &[], &places);
    for _ in 0..200 {
        if !old.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!old.exists(), "{}", copy.log());
    let saved: Vec<_> = std::fs::read_dir(&backup).unwrap().collect();
    assert_eq!(saved.len(), 1);
    let name = saved[0].as_ref().unwrap().file_name();
    let name = name.to_str().unwrap();
    assert!(
        name.starts_with("schedule.2020-01.1.") && name.ends_with(".log.gz"),
        "{name}"
    );
    let left = std::fs::read_to_string(folder.file()).unwrap();
    assert_eq!(left, "every line from before\n");
}
