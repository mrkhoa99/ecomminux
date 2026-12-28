use axum::http::header::{CONTENT_TYPE, RETRY_AFTER, WWW_AUTHENTICATE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use ecomminux_files::SendError;
use ecomminux_kernel::command::{CommandError, Problem};
use serde::Serialize;

/// Why a request was refused or failed. The form is RFC 9457, with our own `code`, `problems` and
/// `request_id`.
#[derive(Clone, Debug)]
pub(crate) struct Failure {
    status: StatusCode,
    code: &'static str,
    detail: String,
    problems: Vec<Problem>,
    /// In seconds.
    retry_after: Option<u64>,
}

/// The fixed ones. A `String` cannot be a constant with text in it.
pub(crate) struct Fixed(StatusCode, &'static str, &'static str);

impl From<Fixed> for Failure {
    fn from(Fixed(status, code, detail): Fixed) -> Self {
        Self {
            status,
            code,
            detail: detail.to_owned(),
            problems: Vec::new(),
            retry_after: None,
        }
    }
}

impl IntoResponse for Fixed {
    fn into_response(self) -> Response {
        Failure::from(self).into_response()
    }
}

impl Failure {
    pub(crate) const UNREADABLE_BODY: Fixed = Fixed(
        StatusCode::BAD_REQUEST,
        "unreadable_body",
        "the body must be one JSON object",
    );
    pub(crate) const RETRY_KEY_REQUIRED: Fixed = Fixed(
        StatusCode::BAD_REQUEST,
        "retry_key_required",
        "a change needs one header \"Idempotency-Key\" with 1 to 255 characters. Use a new one for \
         each action, and the same one when you send that action again",
    );
    pub(crate) const RETRY_KEY_NOT_SUPPORTED: Fixed = Fixed(
        StatusCode::BAD_REQUEST,
        "retry_key_not_supported",
        "this endpoint cannot recognise a repeat, so send it without \"Idempotency-Key\"",
    );
    pub(crate) const DRY_RUN_NOT_SUPPORTED: Fixed = Fixed(
        StatusCode::BAD_REQUEST,
        "dry_run_not_supported",
        "this endpoint cannot say what it would do, so nothing was done",
    );
    pub(crate) const WRONG_DRY_RUN: Fixed = Fixed(
        StatusCode::BAD_REQUEST,
        "wrong_dry_run",
        "the header \"Dry-Run\" must be \"true\" or \"false\", so nothing was done",
    );
    pub(crate) const VISITOR_REQUIRED: Fixed = Fixed(
        StatusCode::BAD_REQUEST,
        "visitor_required",
        "a change without an access key needs the header \"Visitor\", with a text from \
         POST /v1/kernel/visitors",
    );
    pub(crate) const UNKNOWN_ADDRESS: Fixed = Fixed(
        StatusCode::NOT_FOUND,
        "unknown_address",
        "there is no endpoint with this address",
    );
    pub(crate) const WRONG_METHOD: Fixed = Fixed(
        StatusCode::METHOD_NOT_ALLOWED,
        "wrong_method",
        "this address has other methods, see the header \"Allow\"",
    );
    pub(crate) const TOO_SLOW: Fixed = Fixed(
        StatusCode::REQUEST_TIMEOUT,
        "too_slow",
        "the body did not arrive in time",
    );
    pub(crate) const BODY_TOO_LARGE: Fixed = Fixed(
        StatusCode::PAYLOAD_TOO_LARGE,
        "body_too_large",
        "the body has more than 1 MB",
    );
    pub(crate) const WRONG_CONTENT_TYPE: Fixed = Fixed(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "wrong_content_type",
        "the header \"Content-Type\" must be \"application/json\"",
    );
    pub(crate) const WRONG_LINES_TYPE: Fixed = Fixed(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "wrong_content_type",
        "the header \"Content-Type\" must be \"application/jsonl\"",
    );
    pub(crate) const UNKNOWN_FILE: Fixed =
        Fixed(StatusCode::NOT_FOUND, "not_found", "file not found");
    pub(crate) const WRONG_RANGE: Fixed = Fixed(
        StatusCode::RANGE_NOT_SATISFIABLE,
        "wrong_range",
        "the file does not have this part",
    );
    pub(crate) const INTERNAL: Fixed = Fixed(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "internal error",
    );

    pub(crate) fn too_many_requests(wait: u64) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "too_many_requests",
            detail:
                "you send too many requests. Send this one again after the seconds in the header \
                     \"Retry-After\""
                    .to_owned(),
            problems: Vec::new(),
            retry_after: Some(wait),
        }
    }

    #[cfg(test)]
    pub(crate) fn retry_after(&self) -> Option<u64> {
        self.retry_after
    }

    /// A visitor could get the permission by signing in, so it gets another status.
    pub(crate) fn from_command(error: &CommandError, is_visitor: bool) -> Self {
        let status = match error {
            CommandError::Invalid(_) | CommandError::KeyReused => StatusCode::UNPROCESSABLE_ENTITY,
            CommandError::UnknownCaller => StatusCode::UNAUTHORIZED,
            CommandError::NotAllowed(_) if is_visitor => StatusCode::UNAUTHORIZED,
            CommandError::NotAllowed(_) => StatusCode::FORBIDDEN,
            CommandError::NotFound(_) => StatusCode::NOT_FOUND,
            CommandError::Conflict(_) | CommandError::AlreadyDone => StatusCode::CONFLICT,
            CommandError::Temporary(_) | CommandError::UnknownResult => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let problems = match error {
            CommandError::Invalid(problems) => problems.iter().cloned().collect(),
            _ => Vec::new(),
        };
        Self {
            status,
            code: error.kind(),
            detail: error.to_string(),
            problems,
            // The same request can succeed soon.
            retry_after: (status == StatusCode::SERVICE_UNAVAILABLE).then_some(1),
        }
    }

    pub(crate) fn from_sending(error: &SendError, is_visitor: bool) -> Self {
        match error {
            SendError::Command(error) => Self::from_command(error, is_visitor),
            SendError::TooLarge { .. } => Self {
                status: StatusCode::PAYLOAD_TOO_LARGE,
                code: "file_too_large",
                detail: error.to_string(),
                problems: Vec::new(),
                retry_after: None,
            },
            SendError::TooSlow => Self::TOO_SLOW.into(),
            SendError::Broken => Self {
                status: StatusCode::BAD_REQUEST,
                code: "unreadable_body",
                detail: error.to_string(),
                problems: Vec::new(),
                retry_after: None,
            },
        }
    }

    /// The answer, when the ID of the request is known.
    pub(crate) fn answer(&self, request_id: &str) -> Response {
        #[derive(Serialize)]
        struct Body<'a> {
            status: u16,
            title: &'a str,
            detail: &'a str,
            code: &'a str,
            request_id: &'a str,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            problems: &'a [Problem],
        }
        let body = Body {
            status: self.status.as_u16(),
            title: self.status.canonical_reason().unwrap_or_default(),
            detail: &self.detail,
            code: self.code,
            request_id,
            problems: &self.problems,
        };
        let body = serde_json::to_vec(&body).unwrap_or_default();
        let mut response = (self.status, body).into_response();
        let headers = response.headers_mut();
        let json = HeaderValue::from_static("application/problem+json");
        headers.insert(CONTENT_TYPE, json);
        if let Some(seconds) = self.retry_after {
            headers.insert(RETRY_AFTER, seconds.into());
        }
        if self.status == StatusCode::UNAUTHORIZED {
            headers.insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

/// Only carries the failure to [`every_request`](crate::request::every_request), which knows the ID
/// of the request.
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let mut response = self.status.into_response();
        response.extensions_mut().insert(self);
        response
    }
}
