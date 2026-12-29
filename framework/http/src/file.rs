//! Sending and reading files. The body is the file itself, so the rules for JSON do not count here.

use std::ops::Range;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::rejection::PathRejection;
use axum::extract::{DefaultBodyLimit, Path, Request};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG, IF_NONE_MATCH, IF_RANGE, RANGE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ecomminux_files::{Files, SendError};
use ecomminux_kernel::api::write_json;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::file::{FileKind, StoredFile};
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use tokio::time::timeout;

use crate::caller::{Who, hex};
use crate::error::Failure;
use crate::request::{Address, READ_WITHIN, RETRY_KEY, failed, json, wants_dry_run};

const FILE_NAME: HeaderName = HeaderName::from_static("file-name");

/// Browsers show these in a page. They cannot run code. Everything else is downloaded.
const SHOWN: [&str; 7] = [
    "image/jpeg",
    "image/png",
    "image/gif",
    "image/webp",
    "image/avif",
    "audio/mpeg",
    "video/mp4",
];

/// Everything that RFC 8187 does not allow in a name.
const NOT_IN_NAME: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'%')
    .add(b'\'')
    .add(b'(')
    .add(b')')
    .add(b'*')
    .add(b',')
    .add(b'/')
    .add(b':')
    .add(b';')
    .add(b'<')
    .add(b'=')
    .add(b'>')
    .add(b'?')
    .add(b'@')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'{')
    .add(b'}');

/// Where everybody reads a file.
pub(crate) const ADDRESS: &str = "/files/{key}";

pub(crate) fn router(files: Files, kinds: Vec<(FileKind, String)>, database: Database) -> Router {
    let mut router = Router::new();
    let shared = Arc::new((files, database));
    for (kind, address) in kinds {
        let for_log: Arc<str> = address.as_str().into();
        let shared = Arc::clone(&shared);
        let handler = move |request: Request| async move {
            let (files, database) = &*shared;
            let answer = send(files, database, &kind, request).await;
            with_address(answer, for_log)
        };
        // The kind has its own limit.
        let route = post(handler).layer(DefaultBodyLimit::disable());
        router = router.route(&address, route);
    }
    let handler = move |key: Result<Path<String>, PathRejection>,
                        method: Method,
                        headers: HeaderMap| async move {
        let (files, database) = &*shared;
        // An address that is not text cannot be the key of a file.
        let key = key.map(|Path(key)| key).unwrap_or_default();
        let answer = read(files, database, &key, &method, &headers).await;
        with_address(answer, ADDRESS.into())
    };
    router.route(ADDRESS, get(handler))
}

/// The log must not have the key of a file, because whoever has it can read a public file.
fn with_address(answer: Result<Response, Failure>, address: Arc<str>) -> Response {
    let mut response = answer.unwrap_or_else(IntoResponse::into_response);
    response.extensions_mut().insert(Address(address));
    response
}

async fn send(
    files: &Files,
    database: &Database,
    kind: &FileKind,
    request: Request,
) -> Result<Response, Failure> {
    let headers = request.headers();
    let who = Who::find(headers, database)
        .await
        .map_err(|error| failed(&error, false))?;
    let is_visitor = who.is_visitor();
    if headers.contains_key(RETRY_KEY) {
        return Err(Failure::RETRY_KEY_NOT_SUPPORTED.into());
    }
    if wants_dry_run(headers)? {
        return Err(Failure::DRY_RUN_NOT_SUPPORTED.into());
    }
    // Without a name or with a wrong one, the name is empty, and refused after the permission.
    let name = headers.get(FILE_NAME).and_then(|name| name.to_str().ok());
    let name = name.and_then(|name| percent_decode_str(name).decode_utf8().ok());
    let name = name.unwrap_or_default().into_owned();
    let length = headers.get(CONTENT_LENGTH);
    let length = length.and_then(|length| length.to_str().ok()?.parse().ok());
    let body = request.into_body().into_data_stream();
    let file = files
        .send(database, &who.into_caller(), kind, &name, length, body)
        .await
        .map_err(|error| {
            if let SendError::Command(CommandError::Internal(cause)) = &error {
                tracing::error!(?cause, "internal error");
            }
            Failure::from_sending(&error, is_visitor)
        })?;
    #[derive(serde::Serialize)]
    struct Sent<'a> {
        id: i64,
        name: &'a str,
        r#type: &'a str,
        size: i64,
        /// Only of an image, if it could be read.
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        height: Option<i32>,
    }
    let sent = Sent {
        id: file.id,
        name: &file.name,
        r#type: &file.media_type,
        size: file.size,
        width: file.width,
        height: file.height,
    };
    let body = write_json(&sent).map_err(|error| failed(&error, is_visitor))?;
    Ok(json(body.into()))
}

async fn read(
    files: &Files,
    database: &Database,
    key: &str,
    method: &Method,
    asked: &HeaderMap,
) -> Result<Response, Failure> {
    let find = find(files, database, key, asked);
    let too_late = |_| failed(&CommandError::Temporary(Temporary::TimeLimit), false);
    let (file, is_public) = timeout(READ_WITHIN, find).await.map_err(too_late)??;

    let size = u64::try_from(file.size).unwrap_or_default();
    let tag = format!("\"{}\"", hex(&file.fingerprint));
    let mut response = Response::new(Body::empty());
    let headers = response.headers_mut();
    set_headers(headers, &file, is_public, &tag);

    let text = |name| asked.get(name).and_then(|value| value.to_str().ok());
    let known = text(IF_NONE_MATCH).is_some_and(|tags| {
        let tags = tags.split(',').map(|tag| tag.trim());
        let mut tags = tags.map(|tag| tag.strip_prefix("W/").unwrap_or(tag));
        tags.any(|known| known == tag || known == "*")
    });
    if known {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        return Ok(response);
    }
    // A part of an older file would not fit.
    let same = text(IF_RANGE).is_none_or(|known| known == tag);
    let range = match text(RANGE).filter(|_| same).map(|text| range(text, size)) {
        Some(Asked::Part(range)) => {
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
            let part = format!("bytes {}-{}/{size}", range.start, range.end - 1);
            set(response.headers_mut(), CONTENT_RANGE, &part);
            range
        }
        Some(Asked::Impossible) => return Err(Failure::WRONG_RANGE.into()),
        Some(Asked::Everything) | None => 0..size,
    };
    let length = range.end - range.start;
    set(response.headers_mut(), CONTENT_LENGTH, &length.to_string());
    if method != Method::HEAD {
        let bytes = files.read(&file, range).await;
        let bytes = bytes.map_err(|error| failed(&error, false))?;
        *response.body_mut() = Body::from_stream(bytes);
    }
    Ok(response)
}

/// Finds a file that the caller may read, and tells whether it is public. Every other answer is the
/// same for a file that does not exist and for one that the caller may not read.
async fn find(
    files: &Files,
    database: &Database,
    key: &str,
    headers: &HeaderMap,
) -> Result<(StoredFile, bool), Failure> {
    let failed = |error| failed(&error, false);
    // First, so that a page can show images also to somebody whose access key has expired.
    if let Some(file) = files.find_public(database, key).await.map_err(failed)? {
        return Ok((file, true));
    }
    let who = Who::find(headers, database).await.map_err(failed)?;
    let file = files.find_private(database, &who.into_caller(), key).await;
    match file.map_err(failed)? {
        Some(file) => Ok((file, false)),
        None => Err(Failure::UNKNOWN_FILE.into()),
    }
}

/// A file can be a correct image and a web page at the same time. So it is not enough to say the type:
/// the browser must not guess another one, and must not run anything.
fn set_headers(headers: &mut HeaderMap, file: &StoredFile, is_public: bool, tag: &str) {
    let cache = if is_public {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    let show = if SHOWN.contains(&file.media_type.as_str()) {
        "inline"
    } else {
        "attachment"
    };
    let name = utf8_percent_encode(&file.name, NOT_IN_NAME);
    let show = format!("{show}; filename*=UTF-8''{name}");
    set(headers, CONTENT_TYPE, &file.media_type);
    set(headers, X_CONTENT_TYPE_OPTIONS, "nosniff");
    let nothing = "default-src 'none'; sandbox";
    set(headers, CONTENT_SECURITY_POLICY, nothing);
    set(headers, CONTENT_DISPOSITION, &show);
    set(headers, CACHE_CONTROL, cache);
    set(headers, ACCEPT_RANGES, "bytes");
    set(headers, ETAG, tag);
}

fn set(headers: &mut HeaderMap, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        headers.insert(name, value);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Part(Range<u64>),
    /// The file is too short.
    Impossible,
    /// The header has several parts, or it is not valid. RFC 9110 allows to ignore it.
    Everything,
}

fn range(text: &str, size: u64) -> Asked {
    let parse = || {
        let (first, last) = text.strip_prefix("bytes=")?.trim().split_once('-')?;
        let number = |text: &str| {
            let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| text.parse().unwrap_or(u64::MAX))
        };
        Some(match (first, last) {
            // The last bytes.
            ("", last) => size.saturating_sub(number(last)?)..size,
            (first, "") => number(first)?..size,
            (first, last) => {
                let (first, last) = (number(first)?, number(last)?);
                if first > last {
                    return None;
                }
                first..last.saturating_add(1).min(size)
            }
        })
    };
    match parse() {
        None => Asked::Everything,
        Some(range) if range.start >= range.end => Asked::Impossible,
        Some(range) => Asked::Part(range),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_a_file() {
        for (text, expected) in [
            ("bytes=0-0", Asked::Part(0..1)),
            ("bytes=2-4", Asked::Part(2..5)),
            ("bytes=2-", Asked::Part(2..10)),
            ("bytes=-3", Asked::Part(7..10)),
            ("bytes=-30", Asked::Part(0..10)),
            ("bytes=9-99999999999999999999999", Asked::Part(9..10)),
            ("bytes=10-", Asked::Impossible),
            ("bytes=10-12", Asked::Impossible),
            ("bytes=-0", Asked::Impossible),
            ("bytes=4-2", Asked::Everything),
            ("bytes=0-1,3-4", Asked::Everything),
            ("bytes=+1-2", Asked::Everything),
            ("bytes=-", Asked::Everything),
            ("lines=1-2", Asked::Everything),
        ] {
            assert_eq!(range(text, 10), expected, "{text}");
        }
    }
}
