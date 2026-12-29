//! Commands that a module adds to the program, for operators at the command line.

use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use crate::command::{CommandError, Database, Problems};

type Running = Pin<Box<dyn Future<Output = Result<String, CommandError>> + Send>>;
type Run = Arc<dyn Fn(Database, Given) -> Running + Send + Sync>;
type Check = fn(&str) -> Result<(), &'static str>;

/// A command such as `audit --staff 3`. Whoever can start the program may run it, so it needs no permission.
#[derive(Clone)]
pub struct OperatorCommand {
    name: &'static str,
    description: &'static str,
    options: Vec<OperatorOption>,
    run: Run,
}

/// An option such as `--staff 3`. It always has a value. Nobody must give it, unless it is [`needed`](Self::needed).
#[derive(Clone, Copy, Debug)]
pub struct OperatorOption {
    name: &'static str,
    description: &'static str,
    default: Option<&'static str>,
    needed: bool,
    check: Check,
}

/// The options that the operator has given, and the defaults of the others.
#[derive(Clone, Debug, Default)]
pub struct Given(BTreeMap<&'static str, String>);

impl OperatorCommand {
    /// `name` has lowercase letters, digits and hyphens. `run` gives the text to print. The storage of all modules is set
    /// up before.
    pub fn new<F, W>(name: &'static str, description: &'static str, run: F) -> Self
    where
        F: Fn(Database, Given) -> W + Send + Sync + 'static,
        W: Future<Output = Result<String, CommandError>> + Send + 'static,
    {
        Self {
            name,
            description,
            options: Vec::new(),
            run: Arc::new(move |database, given| Box::pin(run(database, given))),
        }
    }

    #[must_use]
    pub fn option(mut self, option: OperatorOption) -> Self {
        self.options.push(option);
        self
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn description(&self) -> &'static str {
        self.description
    }

    pub fn options(&self) -> &[OperatorOption] {
        &self.options
    }

    pub async fn run(&self, database: Database, given: Given) -> Result<String, CommandError> {
        (self.run)(database, given).await
    }
}

impl fmt::Debug for OperatorCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OperatorCommand")
            .field("name", &self.name)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl OperatorOption {
    /// `name` is without the two hyphens, such as `staff`.
    pub const fn new(name: &'static str, description: &'static str) -> Self {
        Self {
            name,
            description,
            default: None,
            needed: false,
            check: |_| Ok(()),
        }
    }

    #[must_use]
    pub const fn default(mut self, value: &'static str) -> Self {
        self.default = Some(value);
        self
    }

    /// The operator must give it.
    #[must_use]
    pub const fn needed(mut self) -> Self {
        self.needed = true;
        self
    }

    /// Refuses a wrong value before the program connects to the database, with this message.
    #[must_use]
    pub const fn checked(mut self, check: Check) -> Self {
        self.check = check;
        self
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn description(&self) -> &'static str {
        self.description
    }

    pub const fn default_value(&self) -> Option<&'static str> {
        self.default
    }

    pub const fn is_needed(&self) -> bool {
        self.needed
    }

    pub fn check(&self, value: &str) -> Result<(), &'static str> {
        (self.check)(value)
    }
}

impl Given {
    pub fn get(&self, option: &str) -> Option<&str> {
        self.0.get(option).map(String::as_str)
    }

    /// The value, read with the same function as in [`OperatorOption::checked`].
    pub fn read<T>(
        &self,
        option: &str,
        read: fn(&str) -> Result<T, &'static str>,
    ) -> Result<Option<T>, CommandError> {
        self.get(option).map(read).transpose().map_err(|message| {
            let mut problems = Problems::default();
            problems.add(option, "invalid", message);
            CommandError::Invalid(problems)
        })
    }
}

impl FromIterator<(&'static str, String)> for Given {
    fn from_iter<I: IntoIterator<Item = (&'static str, String)>>(values: I) -> Self {
        Self(values.into_iter().collect())
    }
}
