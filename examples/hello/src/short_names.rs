use ecomminux_kernel::Module;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{Checking, Hook};

use crate::people::{AddPerson, BEFORE_ADD};

/// Refuses long names, without a change to the module `people`.
pub struct ShortNames;

impl Module for ShortNames {
    fn name(&self) -> &'static str {
        "short_names"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["people"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_ADD, is_short)]
    }
}

async fn is_short(mut check: Checking<'_, AddPerson>) -> Result<(), CommandError> {
    if check.input.name.chars().count() > 40 {
        check.refuse("name", "too_long", "Enter at most 40 letters");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ecomminux_kernel::access::Caller;
    use ecomminux_kernel::command::Database;
    use ecomminux_kernel::{Registry, Status, set_up};
    use sqlx::postgres::PgPool;

    use super::*;
    use crate::people::People;

    #[sqlx::test]
    async fn a_long_name_is_refused(db: PgPool) {
        let registry = Registry::new(vec![Box::new(People), Box::new(ShortNames)]).unwrap();
        let options = db.connect_options();
        set_up(&registry, &options, &Status::new(&registry))
            .await
            .unwrap();
        let database = Database::new((*options).clone(), &registry);
        let caller = Caller::system("test");
        for (length, result) in [(40, "added"), (41, "invalid_input")] {
            let name = "a".repeat(length);
            let added = database.execute(&caller, &AddPerson { name }).await;
            assert_eq!(added.map_or_else(|error| error.kind(), |_| "added"), result);
        }
    }
}
