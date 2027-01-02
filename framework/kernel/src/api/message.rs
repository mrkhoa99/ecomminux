//! Messages that a company sends by itself, in its own form.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;

use super::describe::NoShape;
use super::{Endpoint, Kind, Method, Reply, Request, reply};
use crate::access::Access;
use crate::command::{CommandError, Database};

/// What a company has sent, without any change. It can come from anybody, so check its signature first.
#[derive(Clone)]
pub struct Message {
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

/// It can have personal data, so a log shows only how large it is.
impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Message({} bytes)", self.body.len())
    }
}

impl Message {
    /// If a name comes more than once, its values are in one text with `, ` between them.
    pub fn new(headers: impl IntoIterator<Item = (String, String)>, body: Vec<u8>) -> Self {
        let mut all = BTreeMap::<String, String>::new();
        for (name, value) in headers {
            let known = all.entry(name.to_ascii_lowercase()).or_default();
            if !known.is_empty() {
                known.push_str(", ");
            }
            known.push_str(&value);
        }
        Self { headers: all, body }
    }

    /// The name can have small and capital letters. A header that is not plain text is missing.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers.get(&name).map(String::as_str)
    }

    /// The exact bytes, because a signature is made for them.
    pub fn body(&self) -> &[u8] {
        &self.body
    }
}

/// What the function behind [`Endpoint::message`] gets. There is no caller, because the company
/// does not know the shop's keys.
pub struct Received<I> {
    pub database: Database,
    /// Only the fields of the address.
    pub input: I,
    pub message: Message,
}

impl Endpoint {
    /// An address for messages of a company, for the method POST. Everybody can call it, in any
    /// form, without a retry key. So `take` must check who has sent the message, and must be safe
    /// to repeat. The answer is always an empty object.
    pub fn message<I, F, W>(address: &'static str, does: &'static str, take: F) -> Self
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        F: Fn(Received<I>) -> W + Send + Sync + 'static,
        W: Future<Output = Result<(), CommandError>> + Send + 'static,
    {
        let take = std::sync::Arc::new(take);
        let run = move |request: Request| {
            let take = std::sync::Arc::clone(&take);
            async move {
                let message = request.message;
                let message = message
                    .ok_or_else(|| CommandError::internal("a request without its message"))?;
                let input = request.input.read().map_err(CommandError::Invalid)?;
                let database = request.database;
                take(Received {
                    database,
                    input,
                    message,
                })
                .await?;
                let nothing = serde_json::Map::new();
                reply(&nothing) as Result<Reply, CommandError>
            }
        };
        Self::new(
            Method::Post,
            address,
            does,
            Access::Public,
            Kind::Message,
            run,
        )
        .shaped::<I, NoShape>()
    }
}
