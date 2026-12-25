use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use sha2::{Digest, Sha256};

pub(crate) enum Who {
    /// An app or agent.
    Known(Caller),
    /// A visitor that can be recognised again.
    Visitor(Caller),
    /// A visitor for this request only.
    Nobody(Caller),
}

impl Who {
    /// An access key that does not work is always refused. The request never continues as a visitor,
    /// because the client believes that it is somebody else.
    pub(crate) async fn find(
        headers: &HeaderMap,
        database: &Database,
    ) -> Result<Self, CommandError> {
        let mut keys = headers.get_all(AUTHORIZATION).iter();
        if let Some(header) = keys.next() {
            let key = header.to_str().ok().and_then(bearer);
            return match (key, keys.next()) {
                (Some(key), None) => database.caller_of(key).await.map(Self::Known),
                _ => Err(CommandError::UnknownCaller),
            };
        }
        let mut texts = headers.get_all("visitor").iter();
        match (texts.next(), texts.next()) {
            (Some(text), None) if is_visitor_text(text.as_bytes()) => {
                Ok(Self::Visitor(visitor(text.as_bytes())))
            }
            _ => Ok(Self::Nobody(visitor(new_visitor_text()?.as_bytes()))),
        }
    }

    pub(crate) fn is_visitor(&self) -> bool {
        !matches!(self, Self::Known(_))
    }

    pub(crate) fn into_caller(self) -> Caller {
        match self {
            Self::Known(caller) | Self::Visitor(caller) | Self::Nobody(caller) => caller,
        }
    }
}

fn bearer(header: &str) -> Option<&str> {
    let (scheme, key) = header.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| key.trim())
}

/// The ID is saved with retry keys and in the audit record, so it is only a fingerprint. Nobody can
/// find the text from it.
fn visitor(text: &[u8]) -> Caller {
    Caller::visitor(hex(&Sha256::digest(text)[..16]))
}

/// 32 random bytes, so nobody can guess the text of another visitor. Nothing is saved.
pub(crate) fn new_visitor_text() -> Result<String, CommandError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    Ok(hex(&bytes))
}

fn is_visitor_text(text: &[u8]) -> bool {
    text.len() == 64
        && text
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
