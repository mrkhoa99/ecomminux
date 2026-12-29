use std::collections::HashMap;
use std::pin::Pin;

use sqlx::PgConnection;
use sqlx::postgres::PgPool;

use crate::command::{CommandError, Database};

/// A staff member, app or agent who wants something.
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    pub caller: i64,
    /// The ID of the access key of an app or agent. `None` for a staff member, who has none.
    pub key: Option<i64>,
    /// The ID of the sign-in of a staff member. `None` for work inside the platform, such as an import that goes on later.
    pub sign_in: Option<i64>,
    /// `None` if everybody may do it. The caller must still be known then.
    pub permission: Option<&'a str>,
}

/// The default refuses everything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decision {
    /// The caller exists and is switched on, and nothing has expired or was cancelled.
    pub known: bool,
    /// It has the permission of the question.
    pub allowed: bool,
    /// The staff member, or the one that the agent works for.
    pub staff: Option<i64>,
}

/// What a secret text belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    App,
    Agent,
    /// A staff member who has signed in on one device.
    SignIn,
}

/// Who an access key or a sign-in belongs to. It says nothing about whether it still works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyOwner {
    pub caller: i64,
    /// The ID of the key or the sign-in.
    pub key: i64,
    pub kind: KeyKind,
}

pub type Answering<'a, T> = Pin<Box<dyn Future<Output = Result<T, CommandError>> + Send + 'a>>;

/// Knows staff, apps and agents. A project has one at most, see [`Module::gatekeeper`](crate::Module::gatekeeper).
/// Without one, they are all refused.
///
/// The framework never asks about visitors, customers and the system. An error always means "refused".
pub trait Gatekeeper: Send + Sync + 'static {
    /// Runs before each command, in its transaction, and before each read that needs a permission. It must not change
    /// anything or call another service, and it must not remember an answer: access that is taken away counts at once.
    fn ask<'a>(
        &'a self,
        db: &'a mut PgConnection,
        question: Question<'a>,
    ) -> Answering<'a, Decision>;

    /// `key` is the secret text. The framework then asks whether it still works.
    fn owner_of<'a>(&'a self, db: &'a PgPool, key: &'a str) -> Answering<'a, Option<KeyOwner>>;

    /// The staff member, or the one that the agent works for, also if they are switched off. For the record of a command
    /// that has failed.
    fn staff_behind<'a>(&'a self, db: &'a PgPool, caller: i64) -> Answering<'a, Option<i64>>;

    /// The names by ID, also of those that are switched off. An unknown ID is left out.
    fn names<'a>(
        &'a self,
        db: &'a PgPool,
        callers: &'a [i64],
    ) -> Answering<'a, HashMap<i64, String>>;
}

impl Database {
    /// The names of staff, apps and agents by their [IDs](super::Caller::id), also of those that are switched off. An
    /// unknown ID is left out. It checks no permission, so the module that shows the names must do that.
    pub async fn caller_names(&self, ids: &[i64]) -> Result<HashMap<i64, String>, CommandError> {
        match self.gatekeeper() {
            Some(gatekeeper) if !ids.is_empty() => gatekeeper.names(self.read(), ids).await,
            _ => Ok(HashMap::new()),
        }
    }
}
