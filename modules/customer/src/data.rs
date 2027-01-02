//! Everything that the shop has about a customer: giving it to them, and deleting it.

use std::borrow::Cow;
use std::pin::Pin;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Read, Time, write_json};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Tx};
use ecomminux_kernel::hook::{AdjustPlace, Hook};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::RawValue;

use crate::address::Address;
use crate::api::{ACCOUNT, ADDRESS, DELETE};
use crate::queries::NoInput;
use crate::sign_in::{CheckedPassword, check_own_password};
use crate::store;

/// The customer whose data is exported or deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DataOf {
    pub customer: i64,
    /// The caller as text, as modules save it for an owner.
    pub owner: String,
}

impl DataOf {
    fn new(customer: i64) -> Self {
        let owner = format!("customer {customer}");
        Self { customer, owner }
    }
}

/// What a customer gets: one part for each kind of data.
#[derive(Default)]
pub struct Export(Vec<(&'static str, Box<RawValue>)>);

impl Export {
    /// Adds a part, such as `orders`. The customer reads it, so it must have nothing that is only for staff.
    pub fn add<T: Serialize>(&mut self, name: &'static str, part: &T) -> Result<(), CommandError> {
        let wrong = || CommandError::internal("cannot export a part");
        let text = String::from_utf8(write_json(part)?).map_err(|_| wrong())?;
        let part = RawValue::from_string(text).map_err(|_| wrong())?;
        self.0.push((name, part));
        Ok(())
    }
}

impl JsonSchema for Export {
    fn schema_name() -> Cow<'static, str> {
        "Export".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "x-personal": true,
            "description": "One part for each kind of data, such as `account` and `orders`. Each module adds its own",
            "additionalProperties": true,
        })
    }
}

impl Serialize for Export {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, part) in &self.0 {
            map.serialize_entry(name, part)?;
        }
        map.end()
    }
}

pub type Working<'a> = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>>;

/// Adds what a module has about the customer. After an error, the customer gets nothing, so that no part is missing without a word.
pub type AddData = for<'a> fn(&'a Database, &'a DataOf, &'a mut Export) -> Working<'a>;

/// Deletes what a module has about the customer, in the transaction that deletes the account. After an error, nothing is deleted.
pub type DeleteData = for<'a> fn(&'a mut Tx, &'a DataOf) -> Working<'a>;

/// Both are private, so that the functions below are the only way in.
pub(crate) const EXPORTS: AdjustPlace<(), Adders> = AdjustPlace::new(
    "customer.export_data",
    "Adds what a module has about a customer to their export",
    |(), _| true,
);
pub(crate) const DELETIONS: AdjustPlace<(), Deleters> = AdjustPlace::new(
    "customer.delete_data",
    "Deletes what a module has about a customer whose account is deleted",
    |(), _| true,
);

#[derive(Default)]
pub(crate) struct Adders(Vec<AddData>);

#[derive(Default)]
pub(crate) struct Deleters(Vec<DeleteData>);

/// Runs a function when the data of a customer is exported. Put the result in the list of
/// [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn when_customer_exports(function: AddData) -> Hook {
    Hook::adjust(&EXPORTS, move |(), mut all: Adders| {
        all.0.push(function);
        Ok(all)
    })
}

/// Runs a function when the account of a customer is deleted. Put the result in the list of
/// [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn when_customer_is_deleted(function: DeleteData) -> Hook {
    Hook::adjust(&DELETIONS, move |(), mut all: Deleters| {
        all.0.push(function);
        Ok(all)
    })
}

#[derive(Serialize)]
struct Account {
    customer: i64,
    name: String,
    email: String,
    created_at: Time,
}

#[derive(Serialize)]
struct ExportedAddress {
    usual: bool,
    #[serde(flatten)]
    address: Address,
}

/// The secrets are not in it, only that there are some.
#[derive(Serialize)]
struct SignIns {
    /// When each device that is signed in is signed out.
    sessions_until: Vec<Time>,
    /// When each known device was used last.
    devices_used_at: Vec<Time>,
}

/// Another address that the customer has asked for in the last days.
#[derive(Serialize)]
struct EmailChange {
    email: String,
    asked_at: Time,
}

fn time(micros: i64) -> Time {
    Time(SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs()))
}

async fn export(database: &Database, customer: i64) -> Result<Export, CommandError> {
    let mut export = Export::default();
    let account = store::account(database.read(), customer).await?;
    let (name, email, created) = account.ok_or(CommandError::NotFound("customer"))?;
    let account = Account {
        customer,
        name,
        email,
        created_at: time(created),
    };
    export.add("account", &account)?;
    let addresses = store::addresses(database.read(), customer).await?;
    let addresses = addresses.into_iter().map(|one| ExportedAddress {
        usual: one.usual,
        address: one.address,
    });
    export.add("addresses", &addresses.collect::<Vec<_>>())?;
    let (sessions, devices) = store::sign_ins(database.read(), customer).await?;
    let sign_ins = SignIns {
        sessions_until: sessions.into_iter().map(time).collect(),
        devices_used_at: devices.into_iter().map(time).collect(),
    };
    export.add("sign_ins", &sign_ins)?;
    let changes = store::email_changes(database.read(), customer).await?;
    let changes = changes.into_iter().map(|(email, asked)| EmailChange {
        email,
        asked_at: time(asked),
    });
    export.add("email_changes", &changes.collect::<Vec<_>>())?;

    let of = DataOf::new(customer);
    for function in EXPORTS.run(database.hooks(), &(), Adders::default())?.0 {
        function(database, &of, &mut export).await?;
    }
    Ok(export)
}

/// Of whoever is signed in.
pub(crate) async fn own_data(read: Read<NoInput>) -> Result<Export, CommandError> {
    let customer = read.caller.customer_id();
    export(&read.database, customer.ok_or(CommandError::UnknownCaller)?).await
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneCustomer {
    id: i64,
}

/// For staff, when a customer asks in another way.
pub(crate) async fn data_of(read: Read<OneCustomer>) -> Result<Export, CommandError> {
    export(&read.database, read.input.id).await
}

/// Whoever calls it has checked who may do it.
async fn delete(tx: &mut Tx, customer: i64) -> Result<(), CommandError> {
    // First, because a command that has begun can still save something for the customer, such as an order.
    store::wait_for_commands(tx.db(), customer).await?;
    // Nobody can sign in from now on.
    store::lock(tx.db(), customer, None).await?;
    let of = DataOf::new(customer);
    let functions = DELETIONS.run(tx.hooks(), &(), Deleters::default())?;
    for function in functions.0 {
        function(tx, &of).await?;
    }
    for address in store::delete_account(tx.db(), customer).await? {
        tx.record(ADDRESS, address, "deleted");
    }
    tx.record(ACCOUNT, customer, "deleted");
    Ok(())
}

/// Deletes the account of whoever is signed in. This cannot be undone, so it needs the password again.

// Not `Debug`, because it has one.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct DeleteOwnAccount {
    password: String,
    /// From an earlier sign-in on this device, so that strangers who guess cannot stop it.
    device: Option<String>,
}

/// The customer has entered the password.
pub(crate) struct DeleteOwnNow(CheckedPassword);

impl Prepare for DeleteOwnAccount {
    type Command = DeleteOwnNow;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<DeleteOwnNow, CommandError> {
        let device = self.device.as_deref();
        let checked = check_own_password(database, caller, &self.password, device).await?;
        Ok(DeleteOwnNow(checked))
    }
}

impl Command for DeleteOwnNow {
    const NAME: &'static str = "customer.delete_own_account";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        // Before the lock of the account, see there.
        store::wait_for_commands(tx.db(), self.0.customer()).await?;
        let customer = self.0.lock(tx).await?;
        delete(tx, customer).await
    }
}

/// Deletes the account of a customer, for example after a letter. This cannot be undone.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeleteCustomer {
    pub id: i64,
}

impl Command for DeleteCustomer {
    const NAME: &'static str = "customer.delete_customer";
    const ACCESS: Access = Access::Needs(&DELETE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        delete(tx, self.id).await
    }
}
