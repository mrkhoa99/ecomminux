//! Starts the test project as a real program. Shared by several test files.

#![allow(dead_code, reason = "not every test file needs everything")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sqlx::ConnectOptions;
use sqlx::postgres::PgPool;

const PATIENCE: Duration = Duration::from_secs(20);

/// A running copy of the program. It is killed when the test ends.
pub(crate) struct Copy {
    pub(crate) process: Child,
    log: Arc<Mutex<String>>,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Copy {
    pub(crate) fn start(url: &str, project: &str, flags: &[&str]) -> Self {
        Self::start_with(url, project, flags, &[])
    }

    pub(crate) fn start_with(
        url: &str,
        project: &str,
        flags: &[&str],
        variables: &[(&str, &str)],
    ) -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .args(["run", "--listen=127.0.0.1:0", "--ops-listen=127.0.0.1:0"])
            .args(flags)
            .env("DATABASE_URL", url)
            .env("TEST_PROJECT", project)
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            // A test is many clients with one address. A flag is stronger than this.
            .env("ECOMMINUX_REQUESTS_PER_MINUTE", "0")
            .env("ECOMMINUX_REQUESTS_AT_ONCE", "0")
            .envs(variables.iter().copied())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let log = Arc::new(Mutex::new(String::new()));
        let lines = BufReader::new(process.stderr.take().unwrap()).lines();
        let copy = Arc::clone(&log);
        thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                *copy.lock().unwrap() += &(line + "\n");
            }
        });
        Self { process, log }
    }

    pub(crate) fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }

    /// Waits for the log to say which port was opened.
    pub(crate) fn port(&self, name: &str) -> u16 {
        let text = format!("{name} address open");
        let line = wait_for(&text, || {
            let log = self.log();
            let line = log.lines().find(|line| line.contains(&text))?;
            Some(line.to_owned())
        });
        line.rsplit(':').next().unwrap().trim().parse().unwrap()
    }

    /// The same for a log in JSON.
    pub(crate) fn port_in_json(&self, name: &str) -> u16 {
        let text = format!("\"message\":\"{name} address open\"");
        let line = wait_for(&text, || {
            let log = self.log();
            let line = log.lines().find(|line| line.contains(&text))?;
            Some(line.to_owned())
        });
        let rest = line.split_once("\"address\":\"127.0.0.1:").unwrap().1;
        rest.split('"').next().unwrap().parse().unwrap()
    }

    pub(crate) fn wait_until_ready(&self) {
        let port = self.port("operator");
        wait_for("ready", || (get(port, "/ready").0 == 200).then_some(()));
        // The program opens its public address just after the modules are ready.
        wait_for("role", || self.log().contains(" ready role=").then_some(()));
    }

    pub(crate) fn exit_code(&mut self) -> i32 {
        let status = wait_for("exit", || self.process.try_wait().unwrap());
        thread::sleep(Duration::from_millis(100)); // The log thread reads the last lines.
        status.code().unwrap()
    }

    #[cfg(unix)]
    pub(crate) fn signal(&self, name: &str) {
        let id = self.process.id().to_string();
        let sent = Command::new("kill").args([name, &id]).status().unwrap();
        assert!(sent.success());
    }
}

pub(crate) fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(start.elapsed() < PATIENCE, "waited too long for: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

pub(crate) fn get(port: u16, path: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    (head[9..12].parse().unwrap(), body.to_owned())
}

pub(crate) fn url(db: &PgPool) -> String {
    db.connect_options().to_url_lossy().to_string()
}
