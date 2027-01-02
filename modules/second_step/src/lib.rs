//! After the password, staff enter a code from an app on their phone. Other modules use only [`api`].

pub mod api;
mod code;
mod operator;
mod phone;
mod settings;
mod store;

use std::sync::Arc;

use access::api::{SignInStep, add_step};
use ecomminux_kernel::access::{Access, Answering, Caller, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::operator::OperatorCommand;
use ecomminux_kernel::{Migrator, Module};
use setting::api::add_settings;

/// The module, for the list in `main`.
pub struct SecondStep;

impl Module for SecondStep {
    fn name(&self) -> &'static str {
        "second_step"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access", "setting"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::MANAGE]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_settings(settings::all()), add_step(Arc::new(PhoneCode))]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        // Nobody should be able to guess many codes.
        const GUESS: u32 = 50;
        const PHONE: &str = "/phone";
        let once = "a code works only once";
        vec![
            Endpoint::read(PHONE, "Shows whether the staff member of this session needs a phone to sign in, and how many spare codes are left", Access::Public, phone::state).for_staff(),
            Endpoint::prepared_without_retry_key::<phone::BeginSetup>(
                Method::Post,
                "/setups", "Begins to set up a phone for signing in",
                "the answer has a secret",
            )
            .for_staff()
            .counts_as(GUESS),
            Endpoint::command_without_retry_key::<phone::FinishSetup>(Method::Put, PHONE, "Finishes setting up a phone with its first code", once)
                .for_staff()
                .counts_as(GUESS),
            Endpoint::prepared_without_retry_key::<phone::RemoveOwn>(Method::Delete, PHONE, "Removes the phone of the staff member of this session", once)
                .for_staff()
                .counts_as(GUESS),
            Endpoint::command::<phone::RemovePhone>(Method::Delete, "/staff/{staff}/phone", "Removes the phone of a staff member who has lost it"),
        ]
    }
    fn operator_commands(&self) -> Vec<OperatorCommand> {
        vec![operator::remove_phone(), operator::encrypt_phones()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}

struct PhoneCode;

impl SignInStep for PhoneCode {
    fn name(&self) -> &'static str {
        api::STEP
    }
    fn is_needed<'a>(&'a self, database: &'a Database, staff: i64) -> Answering<'a, bool> {
        Box::pin(async move {
            let (has_phone, _) = store::state(database.read(), staff).await?;
            settings::is_needed(database, staff, has_phone).await
        })
    }
    fn check<'a>(
        &'a self,
        database: &'a Database,
        staff: i64,
        answer: &'a str,
    ) -> Answering<'a, bool> {
        Box::pin(async move {
            let answer = answer.to_owned();
            let check = phone::CheckAnswer { staff, answer };
            database.execute(&Caller::staff(staff), &check).await
        })
    }
}
