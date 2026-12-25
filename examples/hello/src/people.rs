use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::{Migrator, Module};
use serde::Serialize;

pub struct People;

impl Module for People {
    fn name(&self) -> &'static str {
        "people"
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
    use ecomminux_kernel::command::{Database, RetryKey};
    use ecomminux_kernel::{Registry, Status, set_up};
    use sqlx::postgres::PgPool;

    use super::*;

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
        let id = database.execute(&AddPerson { name }).await.unwrap();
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
    async fn a_request_sent_twice_adds_one_person(db: PgPool) {
        let database = database(&db).await;
        let key = RetryKey::new("staff 1", "7f3c-91aa").unwrap();
        let name = "Anna".to_owned();
        let add = AddPerson { name };
        let first = database.execute_once(&key, &add).await.unwrap();
        let second = database.execute_once(&key, &add).await.unwrap();
        assert_eq!(first.output, second.output);
        assert!(second.repeated);
    }

    #[sqlx::test]
    async fn a_name_is_required(db: PgPool) {
        let name = " ".to_owned();
        let result = database(&db).await.execute(&AddPerson { name }).await;
        assert_eq!(result.unwrap_err().kind(), "invalid_input");
    }
}
