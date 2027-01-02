//! What a module offers to clients. An [`Endpoint`] knows its address and the command or read behind
//! it, but nothing about HTTP itself. The crate `ecomminux-http` serves the list.

mod describe;
mod input;
mod lines;
mod load;
mod message;
mod output;
mod page;
mod shared;
mod time;

use std::pin::Pin;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::access::{Access, Caller};
use crate::command::{Answer, Command, CommandError, Database, Prepare, RetryKey};

pub use describe::{Described, Describer};
pub use input::Input;
pub use lines::Split;
pub(crate) use load::LoadLimits;
pub use load::{
    KeepLoaded, Keeping, Line, LineResult, Lines, Load, LoadKind, LoadRequest, LoadResult, Loaded,
    Loading, RefusedLine, RunLines,
};
pub use message::{Message, Received};
#[doc(hidden)]
pub use output::write as write_json;
pub use page::{Page, PageRequest};
pub use shared::SharedRead;
pub use time::{LocalTime, Time, TimeZone};

use describe::{NoShape, Shape};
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
/// `/v1/admin/catalog/products/{id}`, and `{id}` fills the input field `id`. Without `/admin`, if it is public.
///
/// After the address comes one sentence that says what it does, such as "Shows a product with its variants". Agents choose the
/// right request by it, so write what somebody gets, and not how it works.
#[derive(Clone)]
pub struct Endpoint {
    method: Method,
    address: &'static str,
    does: &'static str,
    access: Access,
    kind: Kind,
    since: u16,
    until: Option<Until>,
    cost: u32,
    for_staff: bool,
    can_dry_run: bool,
    run: Run,
    /// Only for [`Kind::Load`].
    begin: Option<load::Begin>,
    load: Option<LoadKind>,
    shape: Shape,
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
    /// Gets a message of a company in its own form. There is no caller and no retry key.
    Message,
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
    /// With the version, the module and the names of the fields, such as `/v1/admin/catalog/products/{id}`.
    pub address: Arc<str>,
    pub database: Database,
    pub caller: Caller,
    pub input: Input,
    /// Only for [`Kind::Change`].
    pub retry_key: Option<RetryKey>,
    /// Only for [`Kind::Message`].
    pub message: Option<Message>,
    /// Saves nothing. Only if [`Endpoint::can_dry_run`].
    pub dry_run: bool,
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
    /// repeat gets it again. Clients can ask what it would do, see [`Database::dry_run`].
    pub fn command<C>(method: Method, address: &'static str, does: &'static str) -> Self
    where
        C: Command + Serialize + DeserializeOwned + JsonSchema + 'static,
        C::Output: Serialize + DeserializeOwned + JsonSchema,
    {
        let run = |request: Request| async move {
            let command: C = request.input.read().map_err(CommandError::Invalid)?;
            let database = request.database;
            if request.dry_run {
                return reply(&database.dry_run(&request.caller, &command).await?);
            }
            let key = retry_key(request.retry_key)?;
            let run = database.execute_once(&request.caller, &key, &command);
            let answer = run.await?;
            reply_once(&answer)
        };
        Self {
            can_dry_run: true,
            ..Self::new(method, address, does, C::ACCESS, Kind::Change, run)
                .shaped::<C, C::Output>()
        }
    }

    /// Like [`command`](Self::command), but something is looked up or asked before the transaction. The caller needs the
    /// [`Command::ACCESS`] of the command that comes from it.
    pub fn prepared<P>(method: Method, address: &'static str, does: &'static str) -> Self
    where
        P: Prepare + Serialize + DeserializeOwned + JsonSchema + 'static,
        <P::Command as Command>::Output: Serialize + DeserializeOwned + JsonSchema,
    {
        let run = |request: Request| async move {
            let input: P = request.input.read().map_err(CommandError::Invalid)?;
            let key = retry_key(request.retry_key)?;
            let database = request.database;
            let run = database.prepare_once(&request.caller, &key, &input);
            let answer = run.await?;
            reply_once(&answer)
        };
        Self::new(method, address, does, P::Command::ACCESS, Kind::Change, run)
            .shaped::<P, <P::Command as Command>::Output>()
    }

    /// A change whose answer must not be saved, such as one with a secret. If a client sends it
    /// twice, it is done twice. `reason` is for the next developer.
    pub fn command_without_retry_key<C>(
        method: Method,
        address: &'static str,
        does: &'static str,
        reason: &'static str,
    ) -> Self
    where
        C: Command + DeserializeOwned + JsonSchema + 'static,
        C::Output: Serialize + JsonSchema,
    {
        let run = |request: Request| async move {
            let command: C = request.input.read().map_err(CommandError::Invalid)?;
            let output = request.database.execute(&request.caller, &command).await?;
            reply(&output)
        };
        Self::new(
            method,
            address,
            does,
            C::ACCESS,
            Kind::ChangeOnce(reason),
            run,
        )
        .shaped::<C, C::Output>()
    }

    /// Like [`prepared`](Self::prepared), for an answer that must not be saved. If a client sends it twice, it is done twice.
    /// `reason` is for the next developer.
    pub fn prepared_without_retry_key<P>(
        method: Method,
        address: &'static str,
        does: &'static str,
        reason: &'static str,
    ) -> Self
    where
        P: Prepare + DeserializeOwned + JsonSchema + 'static,
        <P::Command as Command>::Output: Serialize + JsonSchema,
    {
        let run = |request: Request| async move {
            let input: P = request.input.read().map_err(CommandError::Invalid)?;
            let database = request.database;
            let output = database.prepare_and_execute(&request.caller, &input);
            reply(&output.await?)
        };
        let kind = Kind::ChangeOnce(reason);
        Self::new(method, address, does, P::Command::ACCESS, kind, run)
            .shaped::<P, <P::Command as Command>::Output>()
    }

    /// One record, or anything else that is not a list. `access` has no default on purpose, so a read
    /// cannot be public by mistake.
    pub fn read<I, O, F, W>(
        address: &'static str,
        does: &'static str,
        access: Access,
        read: F,
    ) -> Self
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + Send,
        F: Fn(Read<I>) -> W + Send + Sync + 'static,
        W: Future<Output = Result<O, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |request: Request| {
            let read = Arc::clone(&read);
            async move { reply(&read(allowed(request, access).await?).await?) }
        };
        Self::new(Method::Get, address, does, access, Kind::Read, run).shaped::<I, O>()
    }

    /// Records in pages. The input cannot have the fields `limit` and `after`.
    pub fn list<I, O, F, W>(
        address: &'static str,
        does: &'static str,
        access: Access,
        read: F,
    ) -> Self
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + Send,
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
        Self::new(Method::Get, address, does, access, Kind::Read, run).list_of::<I, O>()
    }

    fn new<W>(
        method: Method,
        address: &'static str,
        does: &'static str,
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
            does,
            access,
            kind,
            since: 1,
            until: None,
            cost: 1,
            for_staff: false,
            can_dry_run: false,
            run: Arc::new(move |request| Box::pin(run(request))),
            begin: None,
            load: None,
            shape: Shape::of::<NoShape, NoShape>(),
        }
    }

    fn shaped<I: JsonSchema, O: JsonSchema>(mut self) -> Self {
        self.shape = Shape::of::<I, O>();
        self
    }

    fn list_of<I: JsonSchema, O: JsonSchema>(self) -> Self {
        let mut list = self.shaped::<I, Page<O>>();
        list.shape.is_list = true;
        list
    }

    /// A command that runs for each line of a file, see [`Load`].
    pub fn file<C: Load>(method: Method, address: &'static str, does: &'static str) -> Self {
        let run = |_| async { Err(CommandError::internal("a load has no single answer")) };
        Self {
            begin: Some(load::begin::<C>()),
            load: Some(LoadKind::of::<C>(address)),
            ..Self::new(method, address, does, C::ACCESS, Kind::Load, run).shaped::<C, Loaded>()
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

    /// One request counts as this many for the limit of the sender. For an endpoint that needs much work, or where
    /// somebody could guess a secret.
    #[must_use]
    pub fn counts_as(mut self, requests: u32) -> Self {
        self.cost = requests;
        self
    }

    /// Puts a public endpoint below `/v1/admin`, such as the sign-in of staff. Everybody who gets through the proxy can still
    /// call it. What needs a permission is always there.
    #[must_use]
    pub fn for_staff(mut self) -> Self {
        self.for_staff = true;
        self
    }

    /// Is it below `/v1/admin`?
    pub fn is_for_staff(&self) -> bool {
        self.for_staff || matches!(self.access, Access::Needs(_))
    }

    pub fn method(&self) -> Method {
        self.method
    }

    pub fn address(&self) -> &'static str {
        self.address
    }

    /// One sentence for people and agents who look for the right request.
    pub fn does(&self) -> &'static str {
        self.does
    }

    pub fn access(&self) -> Access {
        self.access
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Only for a command that needs nothing before its transaction. What is prepared can ask a company, and nobody
    /// knows here what that does.
    pub fn can_dry_run(&self) -> bool {
        self.can_dry_run
    }

    /// Only for [`Kind::Load`].
    pub(crate) fn load_kind(&self) -> Option<&LoadKind> {
        self.load.as_ref()
    }

    pub fn cost(&self) -> u32 {
        self.cost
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
        if !cfg!(debug_assertions) || self.kind == Kind::Message {
            return (self.run)(request).await;
        }
        // In a development build, every test also proves that the descriptions are right.
        let (body, dry_run) = (request.input.body.clone(), request.dry_run);
        let reply = (self.run)(request).await?;
        self.shape
            .compare_input(&body)
            .map_err(CommandError::internal)?;
        let answer = serde_json::from_slice(&reply.body).unwrap_or_default();
        let answer = match answer {
            serde_json::Value::Object(mut dry) if dry_run => dry.remove("output"),
            answer => Some(answer),
        };
        let answer = answer.unwrap_or_default();
        self.shape
            .compare_output(&answer)
            .map_err(CommandError::internal)?;
        Ok(reply)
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

fn retry_key(key: Option<RetryKey>) -> Result<RetryKey, CommandError> {
    key.ok_or_else(|| CommandError::internal("a change without a retry key"))
}

fn reply_once<T: Serialize>(answer: &Answer<T>) -> Result<Reply, CommandError> {
    Ok(Reply {
        repeated: answer.repeated,
        ..reply(&answer.output)?
    })
}
