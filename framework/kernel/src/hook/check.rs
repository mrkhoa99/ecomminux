use std::any::TypeId;
use std::marker::PhantomData;
use std::pin::Pin;

use sqlx::postgres::PgConnection;

use super::{Hook, Kind, Place, failed};
use crate::access::Caller;
use crate::command::{CommandError, Problems, Tx};
use crate::panic::without_panic;

/// A place in a command where other modules can refuse. `I` is what they get.
pub struct CheckPlace<I> {
    name: &'static str,
    description: &'static str,
    replaced_by: Option<&'static str>,
    input: PhantomData<fn(&I)>,
}

impl<I: Sync + 'static> CheckPlace<I> {
    /// `name` is `<module>.<place>`, in lowercase letters, digits and underscores. `description` is a
    /// short text for the operator.
    pub const fn new(name: &'static str, description: &'static str) -> Self {
        Self {
            name,
            description,
            replaced_by: None,
            input: PhantomData,
        }
    }

    /// Says that this place will end, and which one to use instead. The owner must run both until then.
    #[must_use]
    pub const fn replaced_by(mut self, name: &'static str) -> Self {
        self.replaced_by = Some(name);
        self
    }

    /// Runs all checks. If one refuses, the command cannot be saved, even if it ignores the error.
    pub async fn run(&self, tx: &mut Tx, input: &I) -> Result<(), CommandError> {
        let hooks = tx.shared_hooks();
        let mut functions = hooks.at::<Function<I>>(self.name)?.peekable();
        if functions.peek().is_none() {
            return Ok(());
        }
        // Set first, so it is also true when this future is dropped halfway.
        let failed_before = tx.set_failed(true);
        let mut problems = Problems::default();
        let mut readers = Vec::new();
        for (module, function) in functions {
            let (caller, db) = tx.parts();
            let refused_before = problems.iter().count();
            let checking = Checking {
                input,
                caller,
                db,
                problems: &mut problems,
                readers: &mut readers,
                module,
            };
            let work = async { function.0.call(checking).await };
            match without_panic(work).await {
                Some(Ok(())) => {}
                // Without a reason, it is a mistake. It must not count as allowed.
                Some(Err(CommandError::Invalid(more))) if more.iter().next().is_some() => {
                    problems.append(more);
                }
                // The command tries again.
                Some(Err(error @ CommandError::Temporary(_))) => return Err(error),
                Some(Err(error)) => {
                    if error.is_after_ignored() {
                        // It can be any of those that have read, or the command itself.
                        tracing::error!(place = self.name, modules = ?readers, "an earlier database error was hidden");
                    }
                    return Err(failed(self.name, module, &format!("{error:?}")));
                }
                None => return Err(failed(self.name, module, "a panic")),
            }
            if problems.iter().count() > refused_before {
                tracing::info!(place = self.name, module, "a hook refused");
            }
        }
        if !readers.is_empty() {
            // The first statement fails if a check has hidden a database error.
            sqlx::raw_sql("SELECT 1; ROLLBACK TO SAVEPOINT hook; RELEASE SAVEPOINT hook")
                .execute(tx.db())
                .await
                .map_err(|error| match CommandError::from(error) {
                    error @ CommandError::Temporary(_) => error,
                    error => failed(self.name, &readers.join(" or "), &format!("{error:?}")),
                })?;
        }
        problems.into_result()?;
        tx.set_failed(failed_before);
        Ok(())
    }
}

impl<I: Sync + 'static> From<CheckPlace<I>> for Place {
    fn from(place: CheckPlace<I>) -> Self {
        Self {
            name: place.name,
            description: place.description,
            kind: Kind::Check,
            replaced_by: place.replaced_by,
            function: TypeId::of::<Function<I>>(),
        }
    }
}

/// What a check gets.
pub struct Checking<'a, I> {
    pub input: &'a I,
    caller: &'a Caller,
    db: &'a mut PgConnection,
    problems: &'a mut Problems,
    /// The modules whose checks have asked for the connection.
    readers: &'a mut Vec<&'static str>,
    module: &'static str,
}

impl<I> Checking<'_, I> {
    /// Who the request comes from.
    pub fn caller(&self) -> &Caller {
        self.caller
    }

    /// Refuses. The arguments are the same as in [`Problems::add`].
    pub fn refuse(&mut self, field: &str, code: &'static str, message: &str) {
        self.problems.add(field, code, message);
    }

    /// A connection to read data. It sees what the command has written so far. PostgreSQL refuses a
    /// change through it.
    pub async fn db(&mut self) -> Result<&mut PgConnection, CommandError> {
        let is_first = self.readers.is_empty();
        if !self.readers.contains(&self.module) {
            self.readers.push(self.module);
        }
        if is_first {
            // Read-only mode cannot be switched off again, except by going back to the savepoint.
            sqlx::raw_sql("SAVEPOINT hook; SET LOCAL transaction_read_only = on")
                .execute(&mut *self.db)
                .await?;
        }
        Ok(self.db)
    }
}

type Answering<'a> = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>>;

/// An `async fn` that takes a [`Checking`]. Nobody needs to implement this.
pub trait CheckFunction<'a, I: 'a>: Send + Sync {
    #[doc(hidden)]
    fn call(&self, checking: Checking<'a, I>) -> Answering<'a>;
}

impl<'a, I: 'a, F, W> CheckFunction<'a, I> for F
where
    F: Fn(Checking<'a, I>) -> W + Send + Sync,
    W: Future<Output = Result<(), CommandError>> + Send + 'a,
{
    fn call(&self, checking: Checking<'a, I>) -> Answering<'a> {
        Box::pin(self(checking))
    }
}

struct Function<I>(Box<dyn for<'a> CheckFunction<'a, I>>);

impl Hook {
    /// Adds a check in a command of another module.
    pub fn check<I: Sync + 'static>(
        place: &CheckPlace<I>,
        function: impl for<'a> CheckFunction<'a, I> + 'static,
    ) -> Self {
        Self::new(place.name, Function::<I>(Box::new(function)))
    }
}
