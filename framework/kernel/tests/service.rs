//! Services that another module can replace. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::collections::HashSet;
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::service::{Offer, Replacement, Service};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use sqlx::postgres::PgPool;

trait Greeter: Send + Sync {
    fn greet(&self, name: &str) -> String;
}

const GREETER: Service<dyn Greeter> = Service::new("shop.greeter", "Greets a customer");
const SECOND: Service<dyn Greeter> = Service::new("shop.second", "Greets again");
const FORGOTTEN: Service<dyn Greeter> = Service::new("shop.forgotten", "Not in the list");
const LATER: Service<dyn Greeter> = Service::new("later.greeter", "Greets in another module");
const OLD: Service<dyn Greeter> =
    Service::new("shop.old", "Greets as before").replaced_by("shop.greeter");

/// Says the word, and how often it was asked.
struct Word(&'static str, AtomicU32);

impl Greeter for Word {
    fn greet(&self, name: &str) -> String {
        let count = self.1.fetch_add(1, Ordering::SeqCst) + 1;
        format!("{} {name} {count}", self.0)
    }
}

fn word(word: &'static str) -> Arc<Word> {
    Arc::new(Word(word, AtomicU32::new(0)))
}

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn services(&self) -> Vec<Offer> {
        vec![
            GREETER.offer(word("Hello")),
            SECOND.offer(word("Again")),
            OLD.offer(word("Old")),
        ]
    }
}

/// Offers a service too, and comes after the module `casual`.
struct Later;

impl Module for Later {
    fn name(&self) -> &'static str {
        "later"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["casual"]
    }
    fn services(&self) -> Vec<Offer> {
        vec![LATER.offer(word("Later"))]
    }
}

struct Other {
    name: &'static str,
    needs: &'static [&'static str],
    replacements: fn() -> Vec<Replacement>,
}

impl Module for Other {
    fn name(&self) -> &'static str {
        self.name
    }
    fn needs(&self) -> &'static [&'static str] {
        self.needs
    }
    fn replacements(&self) -> Vec<Replacement> {
        (self.replacements)()
    }
}

fn casual() -> Box<dyn Module> {
    Box::new(Other {
        name: "casual",
        needs: &[],
        replacements: || vec![GREETER.replace(word("Hi"))],
    })
}

/// Saves how it greets somebody.
struct Greet(Service<dyn Greeter>);

impl Command for Greet {
    const NAME: &'static str = "shop.greet";
    const ACCESS: Access = Access::Public;
    type Output = String;
    async fn run(&self, tx: &mut Tx) -> Result<String, CommandError> {
        tx.nothing_to_record();
        sqlx::query("INSERT INTO greeting VALUES ('started')")
            .execute(tx.db())
            .await?;
        // It can be kept while the command uses its connection.
        let greeter = self.0.get(tx.services())?;
        sqlx::query("UPDATE greeting SET text = $1")
            .bind(greeter.greet("Anna"))
            .execute(tx.db())
            .await?;
        Ok(greeter.greet("Ben"))
    }
}

async fn start(db: &PgPool, others: Vec<Box<dyn Module>>) -> Database {
    let mut modules: Vec<Box<dyn Module>> = vec![Box::new(Shop)];
    modules.extend(others);
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS greeting (text text NOT NULL)")
        .execute(db)
        .await
        .unwrap();
    Database::new((*options).clone(), &registry)
}

#[sqlx::test]
async fn everybody_gets_the_same_implementation(db: PgPool) {
    for (others, expected) in [(vec![], "Hello"), (vec![casual()], "Hi")] {
        let database = start(&db, others).await;
        let greet = || GREETER.get(database.services()).unwrap().greet("Eve");
        assert_eq!(greet(), format!("{expected} Eve 1"));
        // Commands and copies of `Database` share it with those who read.
        let caller = Caller::system("test");
        let copy = database.clone();
        let answer = copy.execute(&caller, &Greet(GREETER)).await;
        assert_eq!(answer.unwrap(), format!("{expected} Ben 3"));
        assert_eq!(greet(), format!("{expected} Eve 4"));
        // The other service is not replaced.
        let second = SECOND.get(database.services()).unwrap();
        assert_eq!(second.greet("Eve"), "Again Eve 1");
    }
}

#[sqlx::test]
async fn a_forgotten_service_saves_nothing(db: PgPool) {
    let database = start(&db, vec![]).await;
    let caller = Caller::system("test");
    let result = database.execute(&caller, &Greet(FORGOTTEN)).await;
    let error = result.unwrap_err();
    assert_eq!(error.kind(), "internal");
    // The caller gets no details.
    assert_eq!(error.to_string(), "internal error");
    assert!(FORGOTTEN.replacement(database.services()).is_err());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM greeting")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn an_old_service_works_until_it_ends() {
    let own = Registry::new(vec![Box::new(Shop)]).unwrap();
    assert!(OLD.replacement(own.services()).unwrap().is_none());
    let old = OLD.get(own.services()).unwrap();
    assert_eq!(old.greet("Eve"), "Old Eve 1");
    let still = Other {
        name: "still",
        needs: &[],
        replacements: || vec![OLD.replace(word("Still"))],
    };
    let registry = Registry::new(vec![Box::new(Shop), Box::new(still)]).unwrap();
    let old = OLD.replacement(registry.services()).unwrap().unwrap();
    assert_eq!(old.greet("Eve"), "Still Eve 1");
    let old = OLD.get(registry.services()).unwrap();
    assert_eq!(old.greet("Eve"), "Still Eve 2");
}

/// SC-001.
#[test]
fn the_order_of_the_modules_does_not_matter() {
    let modules = |order: [usize; 4]| {
        let mut modules: Vec<Option<Box<dyn Module>>> = vec![
            Some(Box::new(Shop)),
            Some(casual()),
            Some(Box::new(Other {
                name: "again",
                needs: &["shop"],
                replacements: || vec![SECOND.replace(word("Once more"))],
            })),
            Some(Box::new(Later)),
        ];
        order.map(|n| modules[n].take().unwrap())
    };
    let mut orders = 0;
    for n in 0..256 {
        let order = [n / 64, n / 16 % 4, n / 4 % 4, n % 4];
        if order.iter().collect::<HashSet<_>>().len() < 4 {
            continue;
        }
        orders += 1;
        let registry = Registry::new(Vec::from(modules(order))).unwrap();
        let services = registry.services();
        let answers = [GREETER, SECOND, OLD, LATER].map(|s| s.get(services).unwrap().greet("Eve"));
        assert_eq!(
            answers,
            ["Hi Eve 1", "Once more Eve 1", "Old Eve 1", "Later Eve 1"]
        );
        let list: Vec<_> = services
            .iter()
            .map(|s| (s.name(), s.replacement()))
            .collect();
        let expected = [
            ("shop.greeter", Some("casual")),
            ("shop.second", Some("again")),
            ("shop.old", None),
            ("later.greeter", None),
        ];
        // The two owners can come in any order.
        assert_eq!(list.len(), 4);
        for service in expected {
            assert!(list.contains(&service), "{list:?}");
        }
    }
    assert_eq!(orders, 24);
}

/// SC-002. Run it with `cargo test --release -p ecomminux-kernel --test service -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn getting_a_service_is_fast() {
    let registry = Registry::new(vec![Box::new(Shop), casual()]).unwrap();
    let mut times: Vec<_> = (0..1000)
        .map(|_| {
            let begin = Instant::now();
            for _ in 0..1000 {
                black_box(GREETER.get(black_box(registry.services())).unwrap());
            }
            begin.elapsed().as_nanos() / 1000
        })
        .collect();
    times.sort_unstable();
    println!("one: middle {} ns, 99% {} ns", times[500], times[990]);
    assert!(times[990] < 1000, "SC-002");
}
