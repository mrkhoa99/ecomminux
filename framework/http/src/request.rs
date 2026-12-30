use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{FromRequest, FromRequestParts, Query, RawPathParams, Request};
use axum::http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH, LINK};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{self, Endpoint, Input, Kind, Message};
use ecomminux_kernel::command::{CommandError, Database, Problems, RetryKey, Temporary};
use ecomminux_kernel::without_panic;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use tracing::Instrument;

use crate::caller::{Who, hex, new_visitor_text};
use crate::error::Failure;
use crate::limit::Counted;
use crate::load;

/// A body that arrives more slowly is refused.
const BODY_WITHIN: Duration = Duration::from_secs(10);

/// Commands have their own limit. This one is for reads.
pub(crate) const READ_WITHIN: Duration = Duration::from_secs(30);

const REQUEST_ID: HeaderName = HeaderName::from_static("request-id");
pub(crate) const RETRY_KEY: HeaderName = HeaderName::from_static("idempotency-key");
const DRY_RUN: HeaderName = HeaderName::from_static("dry-run");
const REPEATED: HeaderName = HeaderName::from_static("idempotency-replayed");
const DEPRECATION: HeaderName = HeaderName::from_static("deprecation");

/// An endpoint in one version of the API.
pub(crate) struct Served {
    pub(crate) module: &'static str,
    pub(crate) endpoint: Endpoint,
    /// Such as `/v1/admin/catalog/products/{id}`.
    pub(crate) address: Arc<str>,
    /// The address without the names of the fields.
    pub(crate) route: String,
    pub(crate) fields: Vec<&'static str>,
    pub(crate) version: u16,
    /// The day of the replacement, in seconds since 1970.
    pub(crate) deprecated: Option<u64>,
    /// The version that has the replacement at the same address.
    pub(crate) replacement: Option<u16>,
}

/// The address for the log. The real one can contain personal data.
#[derive(Clone)]
pub(crate) struct Address(pub(crate) Arc<str>);

/// Gives each request an ID, and each answer the same form.
pub(crate) async fn every_request(request: Request, next: Next) -> Response {
    let mut bytes = [0; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Without random bytes, an ID would be a lie. The log has the time of the request.
        tracing::error!("the operating system gave no random bytes");
    }
    let id = hex(&bytes);
    // Always on, so that every line of the request has the ID.
    let span = tracing::error_span!("request", id);
    async {
        let begin = Instant::now();
        let method = request.method().clone();
        let answer = without_panic(next.run(request)).await;
        let mut response = answer.unwrap_or_else(|| {
            tracing::error!("a panic ended the request");
            Failure::INTERNAL.into_response()
        });
        let failure = response.extensions_mut().remove::<Failure>();
        if let Some(failure) = failure {
            let headers = std::mem::take(response.headers_mut());
            let address = response.extensions_mut().remove::<Address>();
            response = failure.answer(&id);
            keep(&headers, response.headers_mut());
            if let Some(address) = address {
                response.extensions_mut().insert(address);
            }
        }
        let address = response.extensions_mut().remove::<Address>();
        let address = address.map_or_else(|| "unknown".into(), |address| address.0);
        tracing::info!(
            method = method.as_str(),
            address = &*address,
            status = response.status().as_u16(),
            duration_ms = u64::try_from(begin.elapsed().as_millis()).unwrap_or(u64::MAX),
            "request"
        );
        let headers = response.headers_mut();
        if let Ok(id) = HeaderValue::from_str(&id) {
            headers.insert(REQUEST_ID, id);
        }
        // An answer can depend on the caller, so nobody on the way may keep it.
        // Only a public file says something else.
        let no_store = HeaderValue::from_static("no-store");
        headers.entry(CACHE_CONTROL).or_insert(no_store);
        response
    }
    .instrument(span)
    .await
}

/// A new text for a visitor. It changes nothing, so it needs no retry key.
pub(crate) async fn new_visitor() -> Response {
    match new_visitor_text() {
        Ok(text) => json(serde_json::json!({ "visitor": text }).to_string().into()),
        Err(error) => failed(&error, true).into_response(),
    }
}

impl Served {
    pub(crate) async fn answer(self: Arc<Self>, database: Database, request: Request) -> Response {
        let uri = request.uri().clone();
        let result = self.run(database, request).await;
        let mut response = result.unwrap_or_else(IntoResponse::into_response);
        let headers = response.headers_mut();
        if let Some(seconds) = self.deprecated {
            // RFC 9745.
            if let Ok(value) = HeaderValue::from_str(&format!("@{seconds}")) {
                headers.insert(DEPRECATION, value);
            }
        }
        if let Some(version) = self.replacement {
            let start = format!("/v{}/", self.version);
            let new = uri.path().replacen(&start, &format!("/v{version}/"), 1);
            let link = format!("<{new}>; rel=\"successor-version\"");
            if let Ok(value) = HeaderValue::from_str(&link) {
                headers.insert(LINK, value);
            }
        }
        let address = Address(Arc::clone(&self.address));
        response.extensions_mut().insert(address);
        response
    }

    /// The headers and the body are those of a company. So no header has the meaning that it has for a client.
    async fn take(&self, database: Database, request: Request) -> Result<Response, Failure> {
        let (mut parts, body) = request.into_parts();
        let address = self.address_fields(&mut parts).await?;
        let headers = parts.headers.iter().filter_map(|(name, value)| {
            let value = value.to_str().ok()?;
            Some((name.as_str().to_owned(), value.to_owned()))
        });
        let headers: Vec<_> = headers.collect();
        let body = read_bytes(Request::from_parts(parts, body)).await?;
        let work = self.endpoint.answer(api::Request {
            address: Arc::clone(&self.address),
            database,
            // The function behind the endpoint does not get it.
            caller: Caller::system("message"),
            input: Input {
                address,
                body: Map::new(),
            },
            retry_key: None,
            dry_run: false,
            message: Some(Message::new(headers, body.into())),
        });
        let too_late = |_| CommandError::Temporary(Temporary::TimeLimit);
        let result = timeout(READ_WITHIN, work).await.map_err(too_late);
        let reply = result.and_then(|result| result);
        let reply = reply.map_err(|error| failed(&error, true))?;
        Ok(json(Bytes::from_owner(reply.body)))
    }

    async fn address_fields(&self, parts: &mut Parts) -> Result<BTreeMap<String, String>, Failure> {
        let values = RawPathParams::from_request_parts(parts, &()).await;
        let values = values.map_err(|_| Failure::UNKNOWN_ADDRESS)?;
        let values = values.iter().map(|(_, value)| value.to_owned());
        let fields = self.fields.iter().map(|&name| name.to_owned());
        Ok(fields.zip(values).collect())
    }

    async fn run(&self, mut database: Database, request: Request) -> Result<Response, Failure> {
        if let Some(counted) = request.extensions().get::<Counted>() {
            counted.count_as(self.endpoint.cost())?;
            database = database.with_sender(counted.sender());
        }
        if self.endpoint.kind() == Kind::Message {
            return self.take(database, request).await;
        }
        let (mut parts, body) = request.into_parts();
        let who = Who::find(&parts.headers, &database)
            .await
            .map_err(|error| failed(&error, false))?;
        let is_visitor = who.is_visitor();
        let failed = |error: CommandError| failed(&error, is_visitor);

        let kind = self.endpoint.kind();
        // A read changes nothing anyway.
        let dry_run = wants_dry_run(&parts.headers)? && kind != Kind::Read;
        if dry_run && !self.endpoint.can_dry_run() {
            return Err(Failure::DRY_RUN_NOT_SUPPORTED.into());
        }
        let mut retry_key = None;
        if kind != Kind::Read {
            // The command would say the same, but the client should not need other headers first.
            if let Access::Needs(permission) = self.endpoint.access()
                && is_visitor
            {
                return Err(failed(CommandError::NotAllowed(permission.name().into())));
            }
            let has_key = parts.headers.contains_key(RETRY_KEY);
            if dry_run {
                // With or without a key, which it does not use up.
            } else if kind == Kind::Change {
                let key = read_retry_key(&parts.headers).ok_or(Failure::RETRY_KEY_REQUIRED)?;
                retry_key = Some(key);
                // As a new visitor, a repeat would not be recognised.
                if matches!(who, Who::Nobody(_)) {
                    return Err(Failure::VISITOR_REQUIRED.into());
                }
            } else if has_key {
                return Err(Failure::RETRY_KEY_NOT_SUPPORTED.into());
            }
        }

        let mut address = self.address_fields(&mut parts).await?;
        read_query(&parts.uri, kind, &mut address).map_err(|p| failed(CommandError::Invalid(p)))?;
        if kind == Kind::Load {
            if !["application/jsonl", "application/x-ndjson"]
                .iter()
                .any(|name| has_type(&parts.headers, name))
            {
                return Err(Failure::WRONG_LINES_TYPE.into());
            }
            let caller = who.into_caller();
            let answer = load::answer(&self.endpoint, database, caller, address, body);
            return answer.await.map_err(failed);
        }
        let marks = parts.headers.get_all(IF_NONE_MATCH);
        let marks: Vec<_> = marks.iter().cloned().collect();
        let body = if kind == Kind::Read {
            Map::new()
        } else {
            read_body(Request::from_parts(parts, body)).await?
        };

        let work = self.endpoint.answer(api::Request {
            address: Arc::clone(&self.address),
            database,
            caller: who.into_caller(),
            input: Input { address, body },
            retry_key,
            dry_run,
            message: None,
        });
        let reply = if kind == Kind::Read {
            let too_late = |_| CommandError::Temporary(Temporary::TimeLimit);
            let result = timeout(READ_WITHIN, work).await.map_err(too_late);
            result.and_then(|result| result)
        } else {
            work.await
        };
        let reply = reply.map_err(|error| match kind {
            Kind::Read => failed(error),
            // The command has explained it in the log.
            _ => Failure::from_command(&error, is_visitor),
        })?;
        if reply.shared {
            return Ok(shared(reply.body, &marks));
        }
        let mut response = json(Bytes::from_owner(reply.body));
        if dry_run {
            // So that a client knows that the server has understood it.
            let yes = HeaderValue::from_static("true");
            response.headers_mut().insert(DRY_RUN, yes);
        } else if kind == Kind::Change {
            let repeated = HeaderValue::from_static(if reply.repeated { "true" } else { "false" });
            response.headers_mut().insert(REPEATED, repeated);
        }
        Ok(response)
    }
}

pub(crate) fn failed(error: &CommandError, is_visitor: bool) -> Failure {
    if let CommandError::Internal(cause) = error {
        tracing::error!(?cause, "internal error");
    }
    Failure::from_command(error, is_visitor)
}

pub(crate) fn json(body: Bytes) -> Response {
    let mut response = body.into_response();
    let json = HeaderValue::from_static("application/json");
    response.headers_mut().insert(CONTENT_TYPE, json);
    response
}

/// An answer that is the same for everybody. It has a mark, so that a client that has it already does not load
/// it again.
fn shared(body: Arc<[u8]>, marks: &[HeaderValue]) -> Response {
    let mark = format!("\"{}\"", hex(&Sha256::digest(&body)[..16]));
    let known = marks.iter().filter_map(|value| value.to_str().ok());
    let mut known = known.flat_map(|value| value.split(',')).map(str::trim);
    // A proxy that packs the answer puts `W/` before the mark.
    let is_known = known.any(|own| own == "*" || own.trim_start_matches("W/") == mark);
    let mut response = match is_known {
        true => StatusCode::NOT_MODIFIED.into_response(),
        false => json(Bytes::from_owner(body)),
    };
    let headers = response.headers_mut();
    if let Ok(mark) = HeaderValue::from_str(&mark) {
        headers.insert(ETAG, mark);
    }
    // To be kept, but with a question before each use. Nobody could clear the copies of browsers.
    let ask = HeaderValue::from_static("public, no-cache");
    headers.insert(CACHE_CONTROL, ask);
    response
}

/// Headers that belong to the answer also when it is an error.
fn keep(from: &HeaderMap, to: &mut HeaderMap) {
    for name in [ALLOW, LINK, DEPRECATION] {
        if let Some(value) = from.get(&name) {
            to.insert(name, value.clone());
        }
    }
}

/// Whoever writes it wrongly must not get a real change.
pub(crate) fn wants_dry_run(headers: &HeaderMap) -> Result<bool, Failure> {
    let mut all = headers.get_all(DRY_RUN).iter();
    match (all.next().map(HeaderValue::as_bytes), all.next()) {
        (None, _) | (Some(b"false"), None) => Ok(false),
        (Some(b"true"), None) => Ok(true),
        _ => Err(Failure::WRONG_DRY_RUN.into()),
    }
}

fn read_retry_key(headers: &HeaderMap) -> Option<RetryKey> {
    let mut keys = headers.get_all(RETRY_KEY).iter();
    let key = keys.next()?.to_str().ok()?;
    let is_only_one = keys.next().is_none();
    RetryKey::new(key).ok().filter(|_| is_only_one)
}

/// Adds the part after `?`. A change takes its input only from the body, because addresses are written
/// to many logs.
fn read_query(
    uri: &Uri,
    kind: Kind,
    address: &mut BTreeMap<String, String>,
) -> Result<(), Problems> {
    let mut problems = Problems::default();
    match Query::<Vec<(String, String)>>::try_from_uri(uri) {
        Ok(Query(parts)) => {
            for (name, value) in parts {
                if kind != Kind::Read {
                    let message = "Send the input of a change in the body";
                    problems.add(name, "unknown_field", message);
                    continue;
                }
                match address.entry(name) {
                    Entry::Vacant(place) => drop(place.insert(value)),
                    Entry::Occupied(place) => {
                        problems.add(place.key(), "invalid", "Send this field once");
                    }
                }
            }
        }
        Err(_) => problems.add("", "invalid", "The part after ? is not valid"),
    }
    if problems.iter().next().is_none() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Is this the content type? The part after `;` does not count.
fn has_type(headers: &HeaderMap, name: &str) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok()?.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(name))
}

async fn read_bytes(request: Request) -> Result<Bytes, Failure> {
    let body = timeout(BODY_WITHIN, Bytes::from_request(request, &()))
        .await
        .map_err(|_| Failure::TOO_SLOW)?;
    let body = body.map_err(|rejection| match rejection.status() {
        StatusCode::PAYLOAD_TOO_LARGE => Failure::BODY_TOO_LARGE,
        _ => Failure::UNREADABLE_BODY,
    });
    Ok(body?)
}

async fn read_body(request: Request) -> Result<Map<String, Value>, Failure> {
    let has_no_type = !request.headers().contains_key(CONTENT_TYPE);
    let is_json = has_type(request.headers(), "application/json");
    let body = read_bytes(request).await?;
    // A command without any input needs no body.
    if body.is_empty() && has_no_type {
        return Ok(Map::new());
    }
    if !is_json {
        return Err(Failure::WRONG_CONTENT_TYPE.into());
    }
    serde_json::from_slice(&body).map_err(|_| Failure::UNREADABLE_BODY.into())
}
