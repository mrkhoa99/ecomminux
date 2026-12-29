use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use serde::Deserialize;

use crate::api::ACCOUNT;
use crate::sign_in::{SignedIn, start};
use crate::{password, store};

const LONGEST_NAME: usize = 100;
const LONGEST_EMAIL: usize = 254;

/// Not `Debug`, because it has a password.
#[derive(Deserialize)]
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

/// The form in which an address is saved and searched. Hardly any server knows a difference between capital and small letters.
pub(crate) fn read_email(email: &str, problems: &mut Problems) -> String {
    let email = email.trim().to_lowercase();
    let valid = email.split_once('@').is_some_and(|(person, server)| {
        !person.is_empty()
            && !server.contains('@')
            && server.contains('.')
            && server.split('.').all(|part| !part.is_empty())
    });
    let is_text = !email.contains(|letter: char| {
        letter.is_whitespace() || letter.is_control() || matches!(letter, '<' | '>' | ',' | ';')
    });
    let valid = valid && is_text && email.len() <= LONGEST_EMAIL;
    problems.check(valid, "email", "invalid", "Enter an email address");
    email
}

impl Prepare for Register {
    type Command = SaveAccount;

    async fn prepare(&self, _: &Database, _: &Caller) -> Result<SaveAccount, CommandError> {
        let mut problems = Problems::default();
        let name = self.name.trim().to_owned();
        // Control characters could add lines to a message.
        let valid =
            (1..=LONGEST_NAME).contains(&name.chars().count()) && !name.contains(char::is_control);
        problems.check(valid, "name", "invalid", "Enter 1 to 100 characters");
        let email = read_email(&self.email, &mut problems);
        password::check_new(&self.password, &mut problems);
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
        start(tx, id).await
    }
}
