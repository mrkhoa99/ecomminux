use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method, Page, PageRequest, Read};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::hook::{CheckPlace, Place};
use ecomminux_kernel::{Migrator, Module};
use serde::{Deserialize, Serialize};

pub const VIEW: Permission = Permission::new("people.view", "See the list of people");
pub const EDIT: Permission = Permission::new("people.edit", "Add and edit people");

/// Other modules can refuse a new person here.
pub const BEFORE_ADD: CheckPlace<AddPerson> =
    CheckPlace::new("people.before_add_person", "Before a person is added");

pub struct People;

impl Module for People {
    fn name(&self) -> &'static str {
        "people"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[VIEW, EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::command::<AddPerson>(Method::Post, "/people"),
            Endpoint::list("/people", Access::Needs(&VIEW), list_people),
        ]
    }
    fn places(&self) -> Vec<Place> {
        vec![BEFORE_ADD.into()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!("migrations/people"))
    }
}

/// Adds a person, and returns the ID.
#[derive(Serialize, Deserialize)]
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
        BEFORE_ADD.run(tx, self).await?;
        let id = sqlx::query_scalar("INSERT INTO people.person (name) VALUES ($1) RETURNING id")
            .bind(&self.name)
            .fetch_one(tx.db())
            .await?;
        tx.record("people.person", id, "created");
        Ok(id)
    }
}

#[derive(Deserialize)]
struct ListPeople {
    /// Only people with exactly this name.
    name: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Person {
    id: i64,
    name: String,
}

/// The people, in the order in which they were added.
async fn list_people(
    read: Read<ListPeople>,
    page: PageRequest,
) -> Result<Page<Person>, CommandError> {
    let people: Vec<Person> = sqlx::query_as(
        "SELECT id, name FROM people.person
         WHERE id > coalesce($1::bigint, 0) AND ($2::text IS NULL OR name = $2)
         ORDER BY id LIMIT $3",
    )
    .bind(page.after::<i64>()?)
    .bind(read.input.name)
    .bind(page.one_more())
    .fetch_all(read.database.read())
    .await?;
    Ok(Page::new(people, &page, |person| person.id))
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use ecomminux_http::Api;
    use ecomminux_kernel::access::{AddApp, AddRole, AddStaff, Caller, CreateKey, GiveRole};
    use ecomminux_kernel::command::{Database, RetryKey};
    use ecomminux_kernel::{Registry, Status, set_up};
    use sqlx::postgres::PgPool;
    use tower::ServiceExt;

    use super::*;

    const TEST: Caller = Caller::system("test");

    /// Sets up the module in the empty database of a test.
    async fn database(db: &PgPool) -> Database {
        let registry = Registry::new(vec![Box::new(People)]).unwrap();
        let options = db.connect_options();
        set_up(&registry, &options, &Status::new(&registry))
            .await
            .unwrap();
        Database::new((*options).clone(), &registry)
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

    /// Sends a request to the module without a network.
    async fn send(database: &Database, request: Request<Body>) -> (StatusCode, String) {
        let registry = Registry::new(vec![Box::new(People)]).unwrap();
        let router = Api::new(&registry).unwrap().router(database.clone());
        let answer = router.oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[sqlx::test]
    async fn a_person_is_added_and_listed_over_http(db: PgPool) {
        let database = database(&db).await;
        let name = "Tool".to_owned();
        let app = database.execute(&TEST, &AddApp { name }).await.unwrap();
        let role = AddRole {
            name: "Editor".to_owned(),
            permissions: vec![VIEW.name().to_owned(), EDIT.name().to_owned()],
        };
        let role = database.execute(&TEST, &role).await.unwrap();
        let give = GiveRole { caller: app, role };
        database.execute(&TEST, &give).await.unwrap();
        let create = CreateKey {
            caller: app,
            days: None,
        };
        let key = database.execute(&TEST, &create).await.unwrap();
        let bearer = format!("Bearer {}", key.reveal());

        // It is sent twice, but it adds one person.
        for _ in 0..2 {
            let add = Request::post("/v1/people/people")
                .header("Authorization", &bearer)
                .header("Idempotency-Key", "7f3c-91aa")
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"name": "Anna"}"#))
                .unwrap();
            let answer = send(&database, add).await;
            assert_eq!(answer, (StatusCode::OK, r#""1""#.to_owned()));
        }
        let list = Request::get("/v1/people/people")
            .header("Authorization", &bearer)
            .body(Body::empty())
            .unwrap();
        let expected = r#"{"items":[{"id":"1","name":"Anna"}],"next":null}"#;
        let answer = send(&database, list).await;
        assert_eq!(answer, (StatusCode::OK, expected.to_owned()));
    }
}
