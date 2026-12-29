//! Commands for the command line. A new shop has nobody who could create the first owner, and maybe no way to send emails.

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::operator::{OperatorCommand, OperatorOption};

use crate::staff::{AddOwnerWithCode, MakeCode};

const ADD_OWNER: Caller = Caller::system("add_owner");
const STAFF_CODE: Caller = Caller::system("staff_code");

pub(crate) fn add_owner() -> OperatorCommand {
    let about = "Set up storage, create a staff member who may do everything, and print the ID and a code for the \
                 password. The code works for an hour";
    OperatorCommand::new("add-owner", about, async |database, given| {
        let name = given.get("name").unwrap_or_default().to_owned();
        let email = given.get("email").unwrap_or_default().to_owned();
        let command = AddOwnerWithCode { name, email };
        let (id, code) = database.execute(&ADD_OWNER, &command).await?;
        Ok(format!("{id}\n{code}\n"))
    })
    .option(OperatorOption::new("name", "The name that other staff see").needed())
    .option(OperatorOption::new("email", "The address for signing in").needed())
}

pub(crate) fn staff_code() -> OperatorCommand {
    let about = "Print a code with which a staff member can choose a new password. It works for an hour. Give the ID or \
                 the address, or both to change the address";
    OperatorCommand::new("staff-code", about, async |database, given| {
        let command = MakeCode {
            staff: given.get("id").and_then(|id| id.parse().ok()),
            email: given.get("email").map(str::to_owned),
        };
        let code = database.execute(&STAFF_CODE, &command).await?;
        Ok(format!("{code}\n"))
    })
    .option(OperatorOption::new("id", "The ID of the staff member").checked(is_id))
    .option(OperatorOption::new("email", "The address for signing in"))
}

fn is_id(text: &str) -> Result<(), &'static str> {
    let id = text.parse::<i64>();
    id.map(drop).map_err(|_| "enter a number")
}
