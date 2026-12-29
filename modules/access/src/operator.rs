//! The command `add-owner` at the command line. A new shop has nobody who could create the first owner.

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::operator::{OperatorCommand, OperatorOption};

use crate::api::AddOwner;

const OPERATOR: Caller = Caller::system("add_owner");

pub(crate) fn add_owner() -> OperatorCommand {
    let about = "Set up storage, create a staff member who may do everything, and print the ID";
    OperatorCommand::new("add-owner", about, async |database, given| {
        let name = given.get("name").unwrap_or_default().to_owned();
        let id = database.execute(&OPERATOR, &AddOwner { name }).await?;
        Ok(format!("{id}\n"))
    })
    .option(OperatorOption::new("name", "The name that other staff see").needed())
}
