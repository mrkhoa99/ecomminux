//! Commands for the command line, if nobody else can help.

use access::api::staff_with_email;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::operator::{OperatorCommand, OperatorOption};

use crate::phone::{EncryptPhones, RemovePhone};

const REMOVE: Caller = Caller::system("remove_phone");
const ENCRYPT: Caller = Caller::system("encrypt_phones");

pub(crate) fn remove_phone() -> OperatorCommand {
    let about = "Remove the phone of a staff member who has lost it. The next sign-in needs only the password, or a new phone";
    OperatorCommand::new("remove-phone", about, async |database, given| {
        let email = given.get("email").unwrap_or_default();
        let staff = staff_with_email(database.read(), email).await?;
        let staff = staff.ok_or(CommandError::NotFound("staff member"))?;
        database.execute(&REMOVE, &RemovePhone { staff }).await?;
        Ok("The phone was removed\n".to_owned())
    })
    .option(OperatorOption::new("email", "The address for signing in").needed())
}

pub(crate) fn encrypt_phones() -> OperatorCommand {
    let about =
        "Encrypt the secrets of all phones with the first key, before an old key is removed";
    OperatorCommand::new("encrypt-phones", about, async |database, _| {
        let count = database.execute(&ENCRYPT, &EncryptPhones).await?;
        Ok(format!("{count} phones had another key\n"))
    })
}
