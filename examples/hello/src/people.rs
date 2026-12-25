use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::{Migrator, Module};
use serde::Serialize;

pub const EDIT: Permission = Permission::new("people.edit", "Add and edit people");

pub struct People;

impl Module for People {
    fn name(&self) -> &'static str {
        "people"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!("migrations/people"))
    }
}

/// Adds a person, and returns the ID.
#[derive(Serialize)]
pub struct AddPerson {
    pub name: String,
}

impl Command for AddPerson {
    const NAME: &'static str = "people.add_person";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        let valid = !self.name.trim().is_empty();
        problems.check(valid, "name", "required", "Enter a name");
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let id = sqlx::query_scalar("INSERT INTO people.person (name) VALUES ($1) RETURNING id")
            .bind(&self.name)
            .fetch_one(tx.db())
            .await?;
        tx.record("people.person", id, "created");
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use ecomminux_kernel::access::{AddRole, AddStaff, Caller, GiveRole};
    use ecomminux_kernel::command::{Database, RetryKey};
    use ecomminux_kernel::{Registry, Status, set_up};
    use sqlx::postgres::PgPool;

    use super::*;

    const TEST: Caller = Caller::system("test");

    /// Sets up the module in the empty database of a test.
    async fn database(db: &PgPool) -> Database {
        let registry = Registry::new(vec![Box::new(People)]).unwrap();
        let options = db.connect_options();
        set_up(&registry, &options, &Status::new(&registry))
            .await
            .unwrap();
        Database::new((*options).clone())
    }

    #[sqlx::test]
    async fn a_person_is_added(db: PgPool) {
        let database = database(&db).await;
        let name = "Anna".to_owned();
        let id = database.execute(&TEST, &AddPerson { name }).await.unwrap();
        let saved: String = sqlx::query_scalar("SELECT name FROM people.person WHERE id = $1")
            .bind(id)
            .fetch_one(database.read())
            .await
            .unwrap();
        assert_eq!(saved, "Anna");
        let entry: (String, i64, String) =
            sqlx::query_as("SELECT kind, record_id, action FROM kernel.change")
                .fetch_one(database.read())
                .await
                .unwrap();
        assert_eq!(entry, ("people.person".into(), id, "created".into()));
    }

    #[sqlx::test]
    async fn only_a_caller_with_the_permission_can_add_a_person(db: PgPool) {
        let database = database(&db).await;
        let add = AddPerson {
            name: "Anna".to_owned(),
        };
        let name = "Bo".to_owned();
        let id = database.execute(&TEST, &AddStaff { name }).await.unwrap();
        let bo = Caller::staff(id);
        let refused = database.execute(&bo, &add).await;
        let missing = CommandError::NotAllowed("people.edit".to_owned());
        assert_eq!(refused, Err(missing));

        let editor = AddRole {
            name: "Editor".to_owned(),
            permissions: vec![EDIT.name().to_owned()],
        };
        let role = database.execute(&TEST, &editor).await.unwrap();
        let give = GiveRole { caller: id, role };
        database.execute(&TEST, &give).await.unwrap();
        assert!(database.execute(&bo, &add).await.is_ok());
    }

    #[sqlx::test]
    async fn a_request_sent_twice_adds_one_person(db: PgPool) {
        let database = database(&db).await;
        let key = RetryKey::new("7f3c-91aa").unwrap();
        let name = "Anna".to_owned();
        let add = AddPerson { name };
        let first = database.execute_once(&TEST, &key, &add).await.unwrap();
        let second = database.execute_once(&TEST, &key, &add).await.unwrap();
        assert_eq!(first.output, second.output);
        assert!(second.repeated);
    }

    #[sqlx::test]
    async fn a_name_is_required(db: PgPool) {
        let name = " ".to_owned();
        let result = database(&db)
            .await
            .execute(&TEST, &AddPerson { name })
            .await;
        assert_eq!(result.unwrap_err().kind(), "invalid_input");
    }
}
