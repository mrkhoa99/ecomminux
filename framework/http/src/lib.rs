//! Serves the endpoints of the modules. Every rule that a client sees is here, so all endpoints
//! follow the same ones: the caller, retry keys, errors, versions and request IDs.

mod caller;
mod describe;
mod error;
mod file;
mod limit;
mod load;
mod request;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Request};
use axum::middleware::from_fn;
use axum::routing::{MethodFilter, get, on, post};
use ecomminux_files::Files;
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::command::Database;
use ecomminux_kernel::file::FileKind;

pub use describe::Audience;
use error::Failure;
pub use limit::{InvalidNetwork, LimitStatus, Limits, Network};
use request::Served;

/// The newest version of the API.
const VERSION: u16 = 1;

/// The largest body of a request, in bytes.
const LARGEST_BODY: usize = 1024 * 1024;

/// A mistake in the list of endpoints. It is always found before any storage changes.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error(
        "module \"{module}\", endpoint \"{address}\": the address must have parts such as \
         \"/products\" or \"/{{id}}\", in lowercase letters, digits, \"-\" and \"_\", and each \
         field only once"
    )]
    InvalidAddress {
        module: &'static str,
        address: &'static str,
    },
    #[error(
        "module \"{module}\", endpoint \"{address}\": its first version must be at least 1 and not \
         after its last one, an old version must be before the newest one, which is {newest}, and the \
         day of the replacement must look like 2027-06-01"
    )]
    InvalidVersion {
        module: &'static str,
        address: &'static str,
        newest: u16,
    },
    #[error("two endpoints have the address \"{address}\" for the method {method:?}")]
    Duplicate { method: Method, address: String },
}

/// Everything that needs a permission is below `/v1/admin`, so that a proxy can close it with one rule. A module cannot take it out,
/// because one that forgets it would leave its management open to the internet.
fn join(version: u16, for_staff: bool, module: &str, address: &str) -> String {
    let admin = if for_staff { "/admin" } else { "" };
    format!("/v{version}{admin}/{module}{address}")
}

/// The checked endpoints of a project.
pub struct Api {
    served: Vec<Served>,
    /// Each with the address to send it to, in every version.
    kinds: Vec<(FileKind, String)>,
    files: Option<Files>,
    limits: Option<Limits>,
    newest: u16,
}

impl Api {
    pub fn new(registry: &Registry) -> Result<Self, ApiError> {
        let kinds = registry.file_kinds().iter().map(|accept| *accept.kind());
        Self::with_version(registry.endpoints(), kinds.collect(), VERSION)
    }

    /// Where the files are. Without it, nobody can send or read files.
    #[must_use]
    pub fn with_files(mut self, files: Files) -> Self {
        self.files = Some(files);
        self
    }

    /// How much one sender may do. The router must then be served with
    /// [`into_make_service_with_connect_info`](Router::into_make_service_with_connect_info), so that it knows who sends.
    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = Some(limits);
        self
    }

    fn with_version(
        endpoints: Vec<(&'static str, Endpoint)>,
        file_kinds: Vec<FileKind>,
        newest: u16,
    ) -> Result<Self, ApiError> {
        let mut served = Vec::new();
        let mut seen = HashSet::new();
        let mut kinds = Vec::new();
        for kind in file_kinds {
            for version in 1..=newest {
                let (module, name) = kind.name().split_once('.').unwrap_or_default();
                // Sending a file always needs a permission.
                let address = join(version, true, module, &format!("/files/{name}"));
                seen.insert((Method::Post, address.clone()));
                kinds.push((kind, address));
            }
        }
        for (module, endpoint) in endpoints {
            let address = endpoint.address();
            let Some(fields) = fields(address) else {
                return Err(ApiError::InvalidAddress { module, address });
            };
            let invalid = ApiError::InvalidVersion {
                module,
                address,
                newest,
            };
            let since = endpoint.first_version();
            let (last, deprecated) = match endpoint.last_version() {
                None => (newest, None),
                Some(until) => match seconds(until.replaced) {
                    Some(seconds) if until.version < newest => (until.version, Some(seconds)),
                    _ => return Err(invalid),
                },
            };
            if since < 1 || since > last {
                return Err(invalid);
            }
            for version in since..=last {
                let address = join(version, endpoint.is_for_staff(), module, address);
                let route = route(&address);
                let method = endpoint.method();
                if !seen.insert((method, route.clone())) {
                    return Err(ApiError::Duplicate { method, address });
                }
                served.push(Served {
                    module,
                    endpoint: endpoint.clone(),
                    address: address.into(),
                    route,
                    fields: fields.clone(),
                    version,
                    deprecated,
                    replacement: None,
                });
            }
        }
        for old in &mut served {
            if let Some(until) = old.endpoint.last_version() {
                let version = until.version + 1;
                let start = format!("/v{}/", old.version);
                let new = old.route.replacen(&start, &format!("/v{version}/"), 1);
                if seen.contains(&(old.endpoint.method(), new)) {
                    old.replacement = Some(version);
                }
            }
        }
        Ok(Self {
            served,
            kinds,
            files: None,
            limits: None,
            newest,
        })
    }

    /// Every request that the server answers, with its method. Reading a file is there only with
    /// [`with_files`](Self::with_files).
    pub fn requests(&self) -> Vec<(Method, String, Access)> {
        let own = (1..=self.newest).map(|version| {
            let address = format!("/v{version}/kernel/visitors");
            (Method::Post, address, Access::Public)
        });
        let description = (Method::Get, self.description_address(), Access::Public);
        let served = self.served.iter().map(|one| {
            let endpoint = &one.endpoint;
            (
                endpoint.method(),
                one.address.to_string(),
                endpoint.access(),
            )
        });
        let kinds = self.kinds.iter().map(|(kind, address)| {
            let access = Access::Needs(kind.permission());
            (Method::Post, address.clone(), access)
        });
        let file = (Method::Get, file::ADDRESS.to_owned(), Access::Public);
        let file = self.files.is_some().then_some(file);
        let own = own.chain([description]);
        own.chain(served).chain(kinds).chain(file).collect()
    }

    /// Only the newest version has a description.
    fn description_address(&self) -> String {
        format!("/v{}/kernel/description", self.newest)
    }

    /// The server, for the public address.
    pub fn router(self, database: Database) -> Router {
        let mut router = Router::new();
        for version in 1..=self.newest {
            let address = format!("/v{version}/kernel/visitors");
            router = router.route(&address, post(request::new_visitor));
        }
        // It never changes while the program runs. What only staff can use is not in it, because everybody can read it.
        let description = Bytes::from(self.describe(Audience::Public).to_string());
        let describe = async move || request::json(description.clone());
        router = router.route(&self.description_address(), get(describe));
        for served in self.served {
            let filter = match served.endpoint.method() {
                Method::Get => MethodFilter::GET,
                Method::Post => MethodFilter::POST,
                Method::Put => MethodFilter::PUT,
                Method::Patch => MethodFilter::PATCH,
                Method::Delete => MethodFilter::DELETE,
            };
            let route = served.route.clone();
            let served = Arc::new(served);
            let database = database.clone();
            let handler = move |request: Request| served.clone().answer(database.clone(), request);
            router = router.route(&route, on(filter, handler));
        }
        if let Some(files) = self.files {
            router = router.merge(file::router(files, self.kinds, database));
        }
        router = router
            .fallback(async || Failure::UNKNOWN_ADDRESS)
            .method_not_allowed_fallback(async || Failure::WRONG_METHOD)
            .layer(DefaultBodyLimit::max(LARGEST_BODY));
        if let Some(limits) = self.limits {
            let check = move |request, next| limits.clone().check(request, next);
            router = router.layer(from_fn(check));
        }
        router.layer(from_fn(request::every_request))
    }
}

/// The names of the fields in an address, or `None` if the address is not allowed.
fn fields(address: &str) -> Option<Vec<&str>> {
    let is_word = |text: &str| {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
        !text.is_empty() && text.chars().all(allowed)
    };
    let mut fields = Vec::new();
    for part in address.strip_prefix('/')?.split('/') {
        let field = part
            .strip_prefix('{')
            .and_then(|part| part.strip_suffix('}'));
        if !is_word(field.unwrap_or(part)) {
            return None;
        }
        if let Some(field) = field {
            if fields.contains(&field) {
                return None;
            }
            fields.push(field);
        }
    }
    Some(fields)
}

/// The address without the names of its fields. For a client, `/a/{id}` and `/a/{name}` are the same.
fn route(address: &str) -> String {
    let parts = address.split('/').enumerate().map(|(place, part)| {
        if part.starts_with('{') {
            format!("{{f{place}}}")
        } else {
            part.to_owned()
        }
    });
    parts.collect::<Vec<_>>().join("/")
}

/// The start of a day such as `2027-06-01`, in seconds since 1970.
fn seconds(day: &str) -> Option<u64> {
    let start = humantime::parse_rfc3339(&format!("{day}T00:00:00Z")).ok()?;
    Some(start.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

#[cfg(test)]
mod tests;
