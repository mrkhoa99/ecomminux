use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::email::read_email;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::api::ACCOUNT;
use crate::sign_in::{SignedIn, start};
use crate::{password, store};

const LONGEST_NAME: usize = 100;

/// As it is saved.
pub(crate) fn check_name(name: &str, problems: &mut Problems) -> String {
    let name = name.trim();
    // Control characters could add lines to a message.
    let valid =
        (1..=LONGEST_NAME).contains(&name.chars().count()) && !name.contains(char::is_control);
    problems.check(valid, "name", "invalid", "Enter 1 to 100 characters");
    name.to_owned()
}

// Not `Debug`, because it has a password.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct Register {
    name: String,
    email: String,
    password: String,
}

pub(crate) struct SaveAccount {
    name: String,
    email: String,
    password: String,
}

impl Prepare for Register {
    type Command = SaveAccount;

    async fn prepare(&self, _: &Database, _: &Caller) -> Result<SaveAccount, CommandError> {
        let mut problems = Problems::default();
        let name = check_name(&self.name, &mut problems);
        let email = read_email(&self.email, &mut problems);
        password::check_new("password", &self.password, &mut problems);
        problems.into_result()?;
        let password = password::PASSWORDS.protect(self.password.clone()).await?;
        Ok(SaveAccount {
            name,
            email,
            password,
        })
    }
}

impl Command for SaveAccount {
    const NAME: &'static str = "customer.register";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        let new = store::add_account(tx.db(), &self.email, &self.name, &self.password).await?;
        let Some(id) = new else {
            let mut problems = Problems::default();
            problems.add("email", "taken", "There is an account with this address");
            return Err(CommandError::Invalid(problems));
        };
        tx.record(ACCOUNT, id, "created");
        start(tx, id, None).await
    }
}
