//! Fetches files from addresses that anybody may have written. Such an address must never lead to a
//! machine inside the network of the shop.

use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::file::{FetchFailure, Fetched, FileKind, MB};
use ecomminux_kernel::job::Work;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{ACCEPT, LOCATION};
use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode, Url};
use tokio::net::lookup_host;
use tokio::time::Instant;

use crate::s3::use_ring;
use crate::{Files, SendError};

/// For everything together, also redirects.
const FETCH_WITHIN: Duration = Duration::from_secs(2 * 60);
/// And this for each megabyte that a file of the kind can have.
const FETCH_MEGABYTE_WITHIN: Duration = Duration::from_secs(2);
const CONNECT_WITHIN: Duration = Duration::from_secs(10);
const MOST_REDIRECTS: usize = 5;

/// The longest name of a file, for people.
const LONGEST_NAME: usize = 200;

/// Asks other servers.
#[derive(Debug)]
pub(crate) struct Web {
    allowed: Allowed,
    /// Made when it is needed, because most programs never need it.
    client: OnceLock<Client>,
}

/// The machines that may be asked although they are not public, in lower case.
#[derive(Clone, Debug)]
struct Allowed(Arc<[String]>);

impl Allowed {
    fn has(&self, machine: &str) -> bool {
        self.0.iter().any(|allowed| allowed == machine)
    }
}

#[derive(Debug)]
struct NotPublic;

impl fmt::Display for NotPublic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the machine is not public")
    }
}

impl Error for NotPublic {}

/// The client connects only to what this returns. So a name cannot lead to a public machine when it is
/// checked, and to another one a moment later.
impl Resolve for Allowed {
    fn resolve(&self, name: Name) -> Resolving {
        let is_allowed = self.has(name.as_str());
        Box::pin(async move {
            let all = lookup_host((name.as_str(), 0)).await?;
            let mut all: Vec<SocketAddr> = all.collect();
            if !is_allowed {
                all.retain(|address| is_public(address.ip()));
                if all.is_empty() {
                    return Err(NotPublic.into());
                }
            }
            Ok(Box::new(all.into_iter()) as Addrs)
        })
    }
}

/// Can everybody on the internet reach this address? By the registries of IANA.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let is_other = match address.octets() {
        // This network, carriers, protocols, the old tunnels to IPv6, and tests of speed.
        [0, ..] | [100, 64..=127, ..] | [192, 0, 0, _] | [192, 88, 99, _] | [198, 18 | 19, ..] => {
            true
        }
        // Groups, and everything that is reserved.
        [first, ..] => first >= 224,
    };
    !(is_other
        || address.is_private()
        || address.is_loopback()
        // The passwords of a cloud are often at such an address.
        || address.is_link_local()
        || address.is_documentation())
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    match address.segments() {
        // A network without IPv4 reaches these through a translator.
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] => {
            let [a, b] = high.to_be_bytes();
            let [c, d] = low.to_be_bytes();
            is_public_v4(Ipv4Addr::new(a, b, c, d))
        }
        // Protocols and tunnels, documentation, and more tunnels.
        [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..] => false,
        [first, ..] => (0x2000..=0x3fff).contains(&first),
    }
}

fn failed(code: &'static str, message: impl Into<String>, can_pass: bool) -> FetchFailure {
    FetchFailure {
        code,
        message: message.into(),
        can_pass,
    }
}

fn not_public() -> FetchFailure {
    let message = "The address does not lead to a machine on the public internet";
    failed("not_public", message, false)
}

impl Web {
    pub(crate) fn new(machines: &[String]) -> Self {
        let machines = machines.iter().map(|machine| {
            let machine = machine.trim().to_lowercase();
            // As in an address.
            match machine.parse::<Ipv6Addr>() {
                Ok(address) => format!("[{address}]"),
                Err(_) => machine,
            }
        });
        let allowed = Allowed(machines.filter(|machine| !machine.is_empty()).collect());
        let client = OnceLock::new();
        Self { allowed, client }
    }

    fn client(&self) -> Result<&Client, CommandError> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        use_ring();
        let client = Client::builder()
            .user_agent("ecomminux")
            .connect_timeout(CONNECT_WITHIN)
            // Each redirect is checked first.
            .redirect(Policy::none())
            .referer(false)
            // It would look up the names itself.
            .no_proxy()
            .dns_resolver(Arc::new(self.allowed.clone()))
            .build()
            .map_err(|error| {
                CommandError::internal(format!("cannot fetch from the web: {error:?}"))
            })?;
        Ok(self.client.get_or_init(|| client))
    }

    /// Checks everything that can be known without a question to a server.
    fn check(&self, address: &Url) -> Result<(), FetchFailure> {
        let invalid = |message| Err(failed("invalid", message, false));
        if !matches!(address.scheme(), "http" | "https") {
            return invalid("The address must start with http:// or https://");
        }
        if !address.username().is_empty() || address.password().is_some() {
            return invalid("The address must not have a user name or a password");
        }
        let Some(machine) = address.host_str() else {
            return invalid("The address has no machine");
        };
        // The client does not look up a number.
        let number = machine.trim_start_matches('[').trim_end_matches(']');
        match number.parse::<IpAddr>() {
            Ok(number) if !is_public(number) && !self.allowed.has(machine) => Err(not_public()),
            _ => Ok(()),
        }
    }

    /// The answer with the file. Its body must arrive before the end too.
    async fn ask(
        &self,
        client: &Client,
        mut address: Url,
        accept: &str,
        end: Instant,
    ) -> Result<Response, FetchFailure> {
        for _ in 0..=MOST_REDIRECTS {
            self.check(&address)?;
            let left = end.saturating_duration_since(Instant::now());
            let request = client.get(address.clone()).header(ACCEPT, accept);
            let answer = request.timeout(left).send().await;
            let answer = answer.map_err(|error| why(&error))?;
            let status = answer.status();
            if status == StatusCode::OK {
                return Ok(answer);
            }
            if !matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                let can_pass =
                    status.is_server_error() || matches!(status.as_u16(), 408 | 425 | 429);
                let message = format!("The server answered with the status {}", status.as_u16());
                return Err(failed("status", message, can_pass));
            }
            let next = answer.headers().get(LOCATION);
            let next = next.and_then(|next| address.join(next.to_str().ok()?).ok());
            let wrong = || failed("redirects", "The server sent a wrong redirect", false);
            address = next.ok_or_else(wrong)?;
        }
        Err(failed(
            "redirects",
            "The server sent too many redirects",
            false,
        ))
    }
}

/// It does not show the details, because they can say something about the network of the shop.
fn why(error: &reqwest::Error) -> FetchFailure {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(inner) = cause {
        if inner.is::<NotPublic>() {
            return not_public();
        }
        cause = inner.source();
    }
    let message = match error.is_timeout() {
        true => "The server did not answer in time",
        false => "The server cannot be reached",
    };
    failed("unreachable", message, true)
}

/// The last part of the address.
fn name_of(address: &Url) -> String {
    let last = address.path_segments().and_then(Iterator::last);
    let name: String = last
        .unwrap_or_default()
        .chars()
        .take(LONGEST_NAME)
        .collect();
    if name.is_empty() {
        "file".to_owned()
    } else {
        name
    }
}

impl Files {
    pub(crate) async fn fetch_from(
        &self,
        work: &Work,
        kind: &FileKind,
        address: &str,
    ) -> Result<Fetched, CommandError> {
        let client = self.web.client()?;
        let Ok(address) = Url::parse(address) else {
            let message = "This is not a web address";
            return Ok(Fetched::Failed(failed("invalid", message, false)));
        };
        let name = name_of(&address);
        let accept: Vec<_> = kind.types().iter().map(|one| one.media_type()).collect();
        let megabytes = u32::try_from(kind.largest() / MB).unwrap_or(u32::MAX);
        let end = Instant::now() + FETCH_WITHIN + FETCH_MEGABYTE_WITHIN * megabytes;
        let answer = self.web.ask(client, address, &accept.join(", "), end).await;
        let answer = match answer {
            Ok(answer) => answer,
            Err(failure) => return Ok(Fetched::Failed(failure)),
        };
        let (length, caller) = (answer.content_length(), work.caller());
        let body = Box::pin(answer.bytes_stream());
        let sent = self.send(work.database(), &caller, kind, &name, length, body);
        let failure = match sent.await {
            Ok(file) => return Ok(Fetched::File(file.id)),
            Err(SendError::Command(CommandError::Invalid(problems))) => {
                let Some(problem) = problems.iter().next() else {
                    return Err(CommandError::Invalid(problems));
                };
                failed(problem.code, problem.message.clone(), false)
            }
            Err(SendError::Command(error)) => return Err(error),
            Err(SendError::TooLarge { largest }) => {
                let message = format!("The file has more than {} MB", largest / 1024 / 1024);
                failed("too_large", message, false)
            }
            Err(SendError::TooSlow | SendError::Broken) => failed(
                "unreachable",
                "The server did not send the whole file",
                true,
            ),
        };
        Ok(Fetched::Failed(failure))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::extract::Request;
    use axum::http::HeaderMap;
    use axum::response::{IntoResponse, Redirect};
    use axum::routing::get;
    use tokio::net::TcpListener;
    use tokio::time::sleep;

    use super::*;

    #[test]
    fn only_the_public_internet_is_public() {
        for address in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "10.255.255.255",
            "100.64.0.1",
            "100.100.100.200",
            "100.127.255.255",
            "127.0.0.1",
            "127.255.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.0.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "239.1.1.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "::ffff:8.8.8.8",
            "64:ff9b::7f00:1",
            "64:ff9b::a9fe:a9fe",
            "64:ff9b:1::1",
            "100::1",
            "2001::1",
            "2001:1ff::1",
            "2001:db8::1",
            "2002:7f00:1::1",
            "3fff::1",
            "3fff:fff::1",
            "5f00::1",
            "fc00::1",
            "fd00:ec2::254",
            "fe80::1",
            "fec0::1",
            "ff02::1",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
        for address in [
            "1.1.1.1",
            "8.8.8.8",
            "9.255.255.255",
            "11.0.0.0",
            "100.63.255.255",
            "100.128.0.0",
            "126.0.0.1",
            "128.0.0.1",
            "169.253.0.1",
            "172.15.0.1",
            "172.32.0.1",
            "192.0.1.1",
            "192.167.0.1",
            "198.17.0.1",
            "198.20.0.1",
            "223.255.255.255",
            "2001:200::1",
            "2001:4860:4860::8888",
            "2606:4700:4700::1111",
            "2a00::1",
            "3fff:1000::1",
            "64:ff9b::808:808",
        ] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
    }

    /// A server on this computer, and how many connections it got.
    async fn server(router: Router) -> (u16, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        let router = router.layer(axum::middleware::from_fn(
            move |request: Request, next: axum::middleware::Next| {
                counted.fetch_add(1, Ordering::Relaxed);
                next.run(request)
            },
        ));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (port, count)
    }

    async fn ask(web: &Web, address: &str) -> Result<String, FetchFailure> {
        ask_within(web, address, Duration::from_secs(10)).await
    }

    async fn ask_within(web: &Web, address: &str, time: Duration) -> Result<String, FetchFailure> {
        let end = Instant::now() + time;
        let address = Url::parse(address).unwrap();
        let answer = web
            .ask(web.client().unwrap(), address, "image/png", end)
            .await?;
        answer.text().await.map_err(|error| why(&error))
    }

    fn allow(machines: &[&str]) -> Web {
        let machines: Vec<_> = machines.iter().map(ToString::to_string).collect();
        Web::new(&machines)
    }

    /// SC-003 of loading images.
    #[tokio::test]
    async fn no_way_to_hide_a_private_machine_works() {
        let (port, count) = server(Router::new().fallback(|| async { "secret" })).await;
        let hidden = [
            "127.0.0.1",
            "127.1",
            "2130706433",
            "0x7f000001",
            "0x7f.1",
            "0177.0.0.1",
            "0.0.0.0",
            "0",
            "localhost",
            "LOCALHOST",
            "localhost.",
            "[::1]",
            "[::]",
            "[::ffff:127.0.0.1]",
            "[::ffff:7f00:1]",
            "[::127.0.0.1]",
            "[64:ff9b::7f00:1]",
            "%6c%6fcalhost",
            "①②⑦.⓪.⓪.①",
        ];
        let nobody = allow(&[]);
        for machine in hidden {
            let failure = ask(&nobody, &format!("http://{machine}:{port}/"))
                .await
                .unwrap_err();
            assert_eq!(failure.code, "not_public", "{machine}");
            assert!(!failure.can_pass);
        }
        // The same behind a redirect of a machine that may be asked.
        let to = |machine: &str| format!("http://{machine}:{port}/");
        let mut router = Router::new();
        for (n, machine) in hidden.iter().enumerate().skip(1) {
            let to = Redirect::temporary(&to(machine).replace(['①', '②', '⑦', '⓪'], "0"));
            router = router.route(&format!("/{n}"), get(move || async { to }));
        }
        let (open, _) = server(router).await;
        // Allowed by its name only.
        let web = allow(&["localhost"]);
        for (n, machine) in hidden.iter().enumerate().skip(1) {
            if machine.to_lowercase().starts_with("localhost") || machine.starts_with('%') {
                continue;
            }
            let failure = ask(&web, &format!("http://localhost:{open}/{n}"))
                .await
                .unwrap_err();
            assert_eq!(failure.code, "not_public", "{machine}");
        }
        assert_eq!(count.load(Ordering::Relaxed), 0);
        assert_eq!(ask(&web, &to("localhost")).await.unwrap(), "secret");
        let numbers = allow(&[" 127.0.0.1 ", "", "::1"]);
        assert_eq!(ask(&numbers, &to("127.1")).await.unwrap(), "secret");
        assert_eq!(
            ask(&numbers, &to("localhost")).await.unwrap_err().code,
            "not_public"
        );
        let six = Url::parse("http://[0:0::1]/").unwrap();
        assert_eq!(numbers.check(&six), Ok(()));
        assert_eq!(count.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn redirects_and_failures_are_understood() {
        static HEADERS: Mutex<Option<HeaderMap>> = Mutex::new(None);
        let mut router = Router::new()
            .route(
                "/a/file",
                get(async |headers: HeaderMap| {
                    *HEADERS.lock().unwrap() = Some(headers);
                    "file"
                }),
            )
            .route("/a/there", get(async || Redirect::to("file")))
            .route("/loop", get(async || Redirect::to("/loop")))
            .route("/nowhere", get(async || StatusCode::FOUND))
            .route("/ftp", get(async || Redirect::to("ftp://example.com/")))
            .route("/slow", get(async || sleep(Duration::from_secs(5)).await));
        for n in 1..=6 {
            let to = if n == 1 {
                "/a/file".to_owned()
            } else {
                format!("/{}", n - 1)
            };
            router = router.route(
                &format!("/{n}"),
                get(move || async move { Redirect::to(&to) }),
            );
        }
        for code in [204, 206, 304, 400, 403, 404, 408, 410, 425, 429, 500, 503] {
            let answer = move || async move { StatusCode::from_u16(code).unwrap().into_response() };
            router = router.route(&format!("/status/{code}"), get(answer));
        }
        let (port, _) = server(router).await;
        let web = allow(&["127.0.0.1"]);
        let ask = async |path: &str| {
            let address = format!("http://127.0.0.1:{port}{path}");
            ask_within(&web, &address, Duration::from_secs(1)).await
        };
        for path in ["/a/file", "/a/there", "/1", "/5"] {
            assert_eq!(ask(path).await.as_deref(), Ok("file"), "{path}");
        }
        let headers = HEADERS.lock().unwrap().take().unwrap();
        let mut names: Vec<_> = headers.keys().map(|name| name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["accept", "host", "user-agent"]);
        assert_eq!(headers["accept"], "image/png");
        for (path, code, can_pass) in [
            ("/6", "redirects", false),
            ("/loop", "redirects", false),
            ("/nowhere", "redirects", false),
            ("/ftp", "invalid", false),
            ("/slow", "unreachable", true),
        ] {
            let failure = ask(path).await.unwrap_err();
            assert_eq!((failure.code, failure.can_pass), (code, can_pass), "{path}");
        }
        for (code, can_pass) in [
            (204, false),
            (206, false),
            (304, false),
            (400, false),
            (403, false),
            (404, false),
            (408, true),
            (410, false),
            (425, true),
            (429, true),
            (500, true),
            (503, true),
        ] {
            let failure = ask(&format!("/status/{code}")).await.unwrap_err();
            assert_eq!(
                (failure.code, failure.can_pass),
                ("status", can_pass),
                "{code}"
            );
            assert!(failure.message.ends_with(&code.to_string()), "{failure:?}");
        }
        // Nobody listens there.
        let failure = super::tests::ask(&web, "http://127.0.0.1:1/")
            .await
            .unwrap_err();
        assert_eq!((failure.code, failure.can_pass), ("unreachable", true));
        for wrong in [
            "file:///etc/passwd",
            "http://me@127.0.0.1/",
            "http://me:pw@127.0.0.1/",
        ] {
            assert_eq!(
                super::tests::ask(&web, wrong).await.unwrap_err().code,
                "invalid",
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_file_gets_its_name_from_the_address() {
        let long = format!("https://a.b/{}", "x".repeat(300));
        for (address, name) in [
            ("https://a.b/c/photo.jpg?size=2#top", "photo.jpg"),
            ("https://a.b/c/", "file"),
            ("https://a.b", "file"),
            (long.as_str(), &"x".repeat(200)),
        ] {
            assert_eq!(name_of(&Url::parse(address).unwrap()), name);
        }
    }
}
