//! What a module offers to clients. An [`Endpoint`] knows its address and the command or read behind
//! it, but nothing about HTTP itself. The crate `ecomminux-http` serves the list.

mod audit;
mod input;
mod load;
mod output;
mod page;
mod shared;
mod time;

use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::access::{Access, Caller};
use crate::command::{Command, CommandError, Database, RetryKey};

pub(crate) use audit::kernel_endpoints;
pub use input::Input;
pub(crate) use load::LoadLimits;
pub use load::{Line, Lines, Load, LoadRequest, LoadResult, Loaded, Loading};
#[doc(hidden)]
pub use output::write as write_json;
pub use page::{Page, PageRequest};
pub use shared::SharedRead;
pub use time::Time;

use page::List;

/// What a request wants to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// One address that clients can call.
///
/// It is below the version and the name of the module. `/products/{id}` in the module `catalog` is
/// `/v1/catalog/products/{id}`, and `{id}` fills the input field `id`.
#[derive(Clone)]
pub struct Endpoint {
    method: Method,
    address: &'static str,
    access: Access,
    kind: Kind,
    since: u16,
    until: Option<Until>,
    run: Run,
    /// Only for [`Kind::Load`].
    begin: Option<load::Begin>,
}

type Run = Arc<dyn Fn(Request) -> Answering + Send + Sync>;
type Answering = Pin<Box<dyn Future<Output = Result<Reply, CommandError>> + Send>>;

/// What the server must do for an endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Changes nothing.
    Read,
    /// Needs a retry key.
    Change,
    /// Cannot recognise a repeat, for this reason.
    ChangeOnce(&'static str),
    /// Gets a file with one input on each line. It is safe to repeat without a retry key.
    Load,
}

/// The last version that has an endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Until {
    pub version: u16,
    /// The day of the replacement, such as `2027-06-01`.
    pub replaced: &'static str,
}

/// A request that the server has checked.
pub struct Request {
    /// With the version, the module and the names of the fields, such as `/v1/catalog/products/{id}`.
    pub address: Arc<str>,
    pub database: Database,
    pub caller: Caller,
    pub input: Input,
    /// Only for [`Kind::Change`].
    pub retry_key: Option<RetryKey>,
}

/// A good answer.
pub struct Reply {
    /// JSON.
    pub body: Arc<[u8]>,
    /// An earlier copy of the request did the work.
    pub repeated: bool,
    /// Everybody who asks the same gets this answer.
    pub shared: bool,
}

/// What a read gets. The permission has already been checked.
pub struct Read<I> {
    pub database: Database,
    pub caller: Caller,
    pub input: I,
}

impl Endpoint {
    /// A change. The caller needs [`Command::ACCESS`]. The answer is saved for a day, so that a
    /// repeat gets it again.
    pub fn command<C>(method: Method, address: &'static str) -> Self
    where
        C: Command + Serialize + DeserializeOwned + 'static,
        C::Output: Serialize + DeserializeOwned,
    {
        let run = |request: Request| async move {
            let command: C = request.input.read().map_err(CommandError::Invalid)?;
            let key = request
                .retry_key
                .ok_or_else(|| CommandError::internal("a change without a retry key"))?;
            let database = request.database;
            let answer = database
                .execute_once(&request.caller, &key, &command)
                .await?;
            Ok(Reply {
                body: output::write(&answer.output)?.into(),
                repeated: answer.repeated,
                shared: false,
            })
        };
        Self::new(method, address, C::ACCESS, Kind::Change, run)
    }

    /// A change whose answer must not be saved, such as one with a secret. If a client sends it
    /// twice, it is done twice. `reason` is for the next developer.
    pub fn command_without_retry_key<C>(
        method: Method,
        address: &'static str,
        reason: &'static str,
    ) -> Self
    where
        C: Command + DeserializeOwned + 'static,
        C::Output: Serialize,
    {
        let run = |request: Request| async move {
            let command: C = request.input.read().map_err(CommandError::Invalid)?;
            let output = request.database.execute(&request.caller, &command).await?;
            reply(&output)
        };
        Self::new(method, address, C::ACCESS, Kind::ChangeOnce(reason), run)
    }

    /// One record, or anything else that is not a list. `access` has no default on purpose, so a read
    /// cannot be public by mistake.
    pub fn read<I, O, F, W>(address: &'static str, access: Access, read: F) -> Self
    where
        I: DeserializeOwned + Send + 'static,
        O: Serialize + Send,
        F: Fn(Read<I>) -> W + Send + Sync + 'static,
        W: Future<Output = Result<O, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |request: Request| {
            let read = Arc::clone(&read);
            async move { reply(&read(allowed(request, access).await?).await?) }
        };
        Self::new(Method::Get, address, access, Kind::Read, run)
    }

    /// Records in pages. The input cannot have the fields `limit` and `after`.
    pub fn list<I, O, F, W>(address: &'static str, access: Access, read: F) -> Self
    where
        I: DeserializeOwned + Send + 'static,
        O: Serialize + Send,
        F: Fn(Read<I>, PageRequest) -> W + Send + Sync + 'static,
        W: Future<Output = Result<Page<O>, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |mut request: Request| {
            let read = Arc::clone(&read);
            async move {
                let opened = List::open(address, &mut request.input);
                let ready = allowed(request, access).await?;
                let (list, page) = opened.map_err(CommandError::Invalid)?;
                let mut page = read(ready, page).await?;
                page.next = page.next.map(|place| list.write(&place));
                reply(&page)
            }
        };
        Self::new(Method::Get, address, access, Kind::Read, run)
    }

    fn new<W>(
        method: Method,
        address: &'static str,
        access: Access,
        kind: Kind,
        run: impl Fn(Request) -> W + Send + Sync + 'static,
    ) -> Self
    where
        W: Future<Output = Result<Reply, CommandError>> + Send + 'static,
    {
        Self {
            method,
            address,
            access,
            kind,
            since: 1,
            until: None,
            run: Arc::new(move |request| Box::pin(run(request))),
            begin: None,
        }
    }

    /// A command that runs for each line of a file, see [`Load`].
    pub fn file<C: Load>(method: Method, address: &'static str) -> Self {
        let run = |_| async { Err(CommandError::internal("a load has no single answer")) };
        Self {
            begin: Some(load::begin::<C>()),
            ..Self::new(method, address, C::ACCESS, Kind::Load, run)
        }
    }

    /// The first version that has this endpoint. Without it, version 1.
    #[must_use]
    pub fn since(mut self, version: u16) -> Self {
        self.since = version;
        self
    }

    /// The last version that has this endpoint, and the day of its replacement, such as `2027-06-01`.
    /// Clients of this version get a notice.
    #[must_use]
    pub fn until(mut self, version: u16, replaced: &'static str) -> Self {
        self.until = Some(Until { version, replaced });
        self
    }

    pub fn method(&self) -> Method {
        self.method
    }

    pub fn address(&self) -> &'static str {
        self.address
    }

    pub fn access(&self) -> Access {
        self.access
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn first_version(&self) -> u16 {
        self.since
    }

    pub fn last_version(&self) -> Option<Until> {
        self.until
    }

    /// Checks the permission and the address of a load, and gives its work. Dropping the work stops it,
    /// and the line in work is saved fully or not at all.
    pub async fn load(&self, request: LoadRequest) -> Result<Loading, CommandError> {
        let begin = self.begin.as_ref();
        let begin = begin.ok_or_else(|| CommandError::internal("this endpoint is not a load"))?;
        begin(request).await
    }

    /// Runs the command or read. It checks the permission.
    pub async fn answer(&self, request: Request) -> Result<Reply, CommandError> {
        (self.run)(request).await
    }
}

/// The permission comes before the input, so that nobody learns about an endpoint that they may not
/// use.
async fn allowed<I: DeserializeOwned>(
    request: Request,
    access: Access,
) -> Result<Read<I>, CommandError> {
    let Request {
        database,
        caller,
        input,
        ..
    } = request;
    if let Access::Needs(permission) = access {
        database.check(&caller, permission).await?;
    }
    let input = input.read().map_err(CommandError::Invalid)?;
    Ok(Read {
        database,
        caller,
        input,
    })
}

fn reply<T: Serialize>(output: &T) -> Result<Reply, CommandError> {
    Ok(Reply {
        body: output::write(output)?.into(),
        repeated: false,
        shared: false,
    })
}
