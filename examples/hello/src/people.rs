use std::sync::Arc;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method, Page, PageRequest, Read};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::file::{Accept, File, FileKind, FileType, MB};
use ecomminux_kernel::hook::{CheckPlace, Place};
use ecomminux_kernel::service::{Offer, Service};
use ecomminux_kernel::{Migrator, Module};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const VIEW: Permission = Permission::new("people.view", "See the list of people");
pub const EDIT: Permission = Permission::new("people.edit", "Add and edit people");

/// Anybody can see a photo.
pub const PHOTO: FileKind = FileKind::new(
    "people.photo",
    &EDIT,
    &[FileType::Jpeg, FileType::Png, FileType::WebP],
    10 * MB,
);

/// Only staff who may see the list can read a contract.
pub const CONTRACT: FileKind = FileKind::new("people.contract", &EDIT, &[FileType::Pdf], 20 * MB);

/// Other modules can refuse a new person here.
pub const BEFORE_ADD: CheckPlace<AddPerson> =
    CheckPlace::new("people.before_add_person", "Before a person is added");

/// Decides how the shop greets people.
pub trait Greeter: Send + Sync {
    /// `name` is not empty. The answer is one line of text.
    fn greet(&self, name: &str) -> String;
}

/// Other modules can replace how the shop greets people.
pub const GREETER: Service<dyn Greeter> = Service::new("people.greeter", "Greets a person");

struct Hello;

impl Greeter for Hello {
    fn greet(&self, name: &str) -> String {
        format!("Hello {name}")
    }
}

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
            Endpoint::command::<AddPerson>(Method::Post, "/people", "Adds a person"),
            Endpoint::command::<SetPhoto>(
                Method::Put,
                "/people/{id}/photo",
                "Sets the photo of a person",
            ),
            Endpoint::command::<SetContract>(
                Method::Put,
                "/people/{id}/contract",
                "Sets the contract of a person",
            ),
            Endpoint::list(
                "/people",
                "Lists the people",
                Access::Needs(&VIEW),
                list_people,
            ),
            Endpoint::read(
                "/people/{id}/greeting",
                "Says hello to a person",
                Access::Needs(&VIEW),
                greeting,
            ),
        ]
    }
    fn places(&self) -> Vec<Place> {
        vec![BEFORE_ADD.into()]
    }
    fn services(&self) -> Vec<Offer> {
        vec![GREETER.offer(Arc::new(Hello))]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![
            Accept::public(PHOTO),
            Accept::private(CONTRACT, may_read_contract),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!("migrations/people"))
    }
}

/// Adds a person, and returns the ID.
#[derive(Serialize, Deserialize, JsonSchema)]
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

/// Gives a person a photo, or takes it away.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct SetPhoto {
    pub id: i64,
    /// The ID of a file of the kind `people.photo`.
    pub photo: Option<i64>,
}

impl Command for SetPhoto {
    const NAME: &'static str = "people.set_photo";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        // The lock is needed because two callers could release the same photo.
        let old: Option<i64> =
            sqlx::query_scalar("SELECT photo FROM people.person WHERE id = $1 FOR UPDATE")
                .bind(self.id)
                .fetch_optional(tx.db())
                .await?
                .ok_or(CommandError::NotFound("person"))?;
        if let Some(photo) = self.photo {
            tx.use_file(&PHOTO, "photo", photo).await?;
        }
        if let Some(old) = old {
            tx.release_file(&PHOTO, old).await?;
        }
        sqlx::query("UPDATE people.person SET photo = $2 WHERE id = $1")
            .bind(self.id)
            .bind(self.photo)
            .execute(tx.db())
            .await?;
        tx.record("people.person", self.id, "photo_changed");
        Ok(())
    }
}

/// Adds the contract of a person, and returns its address. It is only added once.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct SetContract {
    pub id: i64,
    /// The ID of a file of the kind `people.contract`.
    pub contract: i64,
}

impl Command for SetContract {
    const NAME: &'static str = "people.set_contract";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = String;

    async fn run(&self, tx: &mut Tx) -> Result<String, CommandError> {
        let file = tx.use_file(&CONTRACT, "contract", self.contract).await?;
        let done = sqlx::query(
            "UPDATE people.person SET contract = $2 WHERE id = $1 AND contract IS NULL",
        )
        .bind(self.id)
        .bind(self.contract)
        .execute(tx.db())
        .await?;
        if done.rows_affected() == 0 {
            return Err(CommandError::Conflict(
                "there is no such person, or they already have a contract",
            ));
        }
        tx.record("people.person", self.id, "contract_added");
        Ok(file.address)
    }
}

/// Asked each time before a contract is given out.
async fn may_read_contract(read: Read<i64>) -> Result<bool, CommandError> {
    read.database.check(&read.caller, &VIEW).await?;
    Ok(true)
}

#[derive(Deserialize, JsonSchema)]
struct OnePerson {
    id: i64,
}

#[derive(Serialize, JsonSchema)]
struct Greeting {
    text: String,
}

async fn greeting(read: Read<OnePerson>) -> Result<Greeting, CommandError> {
    let name: Option<String> = sqlx::query_scalar("SELECT name FROM people.person WHERE id = $1")
        .bind(read.input.id)
        .fetch_optional(read.database.read())
        .await?;
    let name = name.ok_or(CommandError::NotFound("person"))?;
    let text = GREETER.get(read.database.services())?.greet(&name);
    Ok(Greeting { text })
}

#[derive(Deserialize, JsonSchema)]
struct ListPeople {
    /// Only people with exactly this name.
    name: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Person {
    id: i64,
    name: String,
    /// The address, type and size.
    photo: Option<File>,
}

/// The people, in the order in which they were added.
async fn list_people(
    read: Read<ListPeople>,
    page: PageRequest,
) -> Result<Page<Person>, CommandError> {
    let people: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT id, name, photo FROM people.person
         WHERE id > coalesce($1::bigint, 0) AND ($2::text IS NULL OR name = $2)
         ORDER BY id LIMIT $3",
    )
    .bind(page.after::<i64>()?)
    .bind(read.input.name)
    .bind(page.one_more())
    .fetch_all(read.database.read())
    .await?;
    let photos: Vec<_> = people.iter().filter_map(|person| person.2).collect();
    let photos = read.database.files(&photos).await?;
    let people = people.into_iter().map(|(id, name, photo)| Person {
        id,
        name,
        photo: photos.iter().find(|file| Some(file.id) == photo).cloned(),
    });
    Ok(Page::new(people.collect(), &page, |person| person.id))
}

#[cfg(test)]
mod tests {
    use access::AccessControl;
    use access::api::{AddApp, AddRole, AddStaff, CreateKey, GiveRole};
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use ecomminux_http::Api;
    use ecomminux_kernel::access::Caller;
    use ecomminux_kernel::command::{Database, RetryKey};
    use ecomminux_kernel::{Registry, Status, set_up};
    use sqlx::postgres::PgPool;
    use tower::ServiceExt;

    use super::*;
    use crate::casual_greeting::CasualGreeting;

    const TEST: Caller = Caller::system("test");

    /// Sets up the module in the empty database of a test.
    async fn database(db: &PgPool) -> Database {
        let registry = Registry::new(vec![Box::new(AccessControl), Box::new(People)]).unwrap();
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
        let registry = Registry::new(vec![Box::new(AccessControl), Box::new(People)]).unwrap();
        let router = Api::new(&registry).unwrap().router(database.clone());
        let answer = router.oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    /// Sends a file. The bytes are not important here, so no storage is needed.
    async fn file(database: &Database, kind: &FileKind) -> i64 {
        let file = database.begin_file(&TEST, kind, "a").await.unwrap();
        database
            .finish_file(&TEST, file.id, "image/png", 9, &[7; 32], None)
            .await
            .unwrap()
            .id
    }

    #[sqlx::test]
    async fn a_new_photo_replaces_the_old_one(db: PgPool) {
        let database = database(&db).await;
        let name = "Anna".to_owned();
        let id = database.execute(&TEST, &AddPerson { name }).await.unwrap();
        let (first, second) = (file(&database, &PHOTO).await, file(&database, &PHOTO).await);
        for photo in [Some(first), Some(second), Some(second)] {
            let set = SetPhoto { id, photo };
            database.execute(&TEST, &set).await.unwrap();
        }
        let uses = "SELECT array_agg(uses ORDER BY id) FROM kernel.file";
        let count: Vec<i32> = sqlx::query_scalar(uses).fetch_one(&db).await.unwrap();
        assert_eq!(count, [0, 1]);
        let set = SetPhoto { id, photo: None };
        database.execute(&TEST, &set).await.unwrap();
        let count: Vec<i32> = sqlx::query_scalar(uses).fetch_one(&db).await.unwrap();
        assert_eq!(count, [0, 0]);
        let contract = file(&database, &CONTRACT).await;
        let set = SetContract { id, contract };
        let address = database.execute(&TEST, &set).await.unwrap();
        assert!(address.starts_with("/files/"));
        let wrong = SetPhoto {
            id,
            photo: Some(contract),
        };
        let refused = database.execute(&TEST, &wrong).await;
        assert_eq!(refused.unwrap_err().kind(), "invalid_input");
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
            let add = Request::post("/v1/admin/people/people")
                .header("Authorization", &bearer)
                .header("Idempotency-Key", "7f3c-91aa")
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"name": "Anna"}"#))
                .unwrap();
            let answer = send(&database, add).await;
            assert_eq!(answer, (StatusCode::OK, r#""1""#.to_owned()));
        }
        let list = Request::get("/v1/admin/people/people")
            .header("Authorization", &bearer)
            .body(Body::empty())
            .unwrap();
        let expected = r#"{"items":[{"id":"1","name":"Anna","photo":null}],"next":null}"#;
        let answer = send(&database, list).await;
        assert_eq!(answer, (StatusCode::OK, expected.to_owned()));
        // Another module can replace the greeting.
        let casual = Registry::new(vec![
            Box::new(AccessControl),
            Box::new(People),
            Box::new(CasualGreeting),
        ])
        .unwrap();
        let casual = Database::new((*db.connect_options()).clone(), &casual);
        for (database, text) in [(&database, "Hello Anna"), (&casual, "Hi Anna!")] {
            let greeting = Request::get("/v1/admin/people/people/1/greeting")
                .header("Authorization", &bearer)
                .body(Body::empty())
                .unwrap();
            let answer = send(database, greeting).await;
            let expected = format!(r#"{{"text":"{text}"}}"#);
            assert_eq!(answer, (StatusCode::OK, expected));
        }
    }
}
