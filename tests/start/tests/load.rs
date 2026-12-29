//! Loads with a real program that is killed. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use access::AccessControl;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::thread;
use std::time::Duration;

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use sqlx::postgres::PgPool;
use support::{Copy, url};

const PRODUCTS: u32 = 60;
const ROUNDS: u32 = 100;

async fn access_key(db: &PgPool) -> String {
    let options = (*db.connect_options()).clone();
    let database = Database::new(
        options,
        &Registry::new(vec![Box::new(AccessControl)]).unwrap(),
    );
    let test = Caller::system("test");
    let name = "Test".to_owned();
    let caller = database.execute(&test, &AddApp { name }).await.unwrap();
    let role = AddRole {
        name: "Editor".to_owned(),
        permissions: vec!["catalog.edit".to_owned()],
    };
    let role = database.execute(&test, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&test, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&test, &create).await.unwrap();
    key.reveal().to_owned()
}

/// Every product is different in every round. From round 50 on, each has one more variant.
fn file(round: u32) -> String {
    let mut file = String::new();
    for n in 0..PRODUCTS {
        let (options, more) = if round < 50 {
            ("", String::new())
        } else {
            let more = format!(", {{\"sku\": \"M-{n}\", \"values\": {{\"Size\": \"M\"}}}}");
            (", \"M\"", more)
        };
        writeln!(
            file,
            "{{\"key\": \"{n}\", \"name\": \"Round {round}\", \"options\": [{{\"name\": \"Size\", \"values\": \
             [\"S\"{options}]}}], \"variants\": [{{\"sku\": \"S-{n}\", \"values\": {{\"Size\": \"S\"}}}}{more}]}}"
        )
        .unwrap();
    }
    file
}

/// Sends a file. The answer can end anywhere.
fn begin(port: u16, key: &str, file: &str) -> Option<TcpStream> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let limit = Some(Duration::from_secs(30));
    stream.set_read_timeout(limit).ok()?;
    let length = file.len();
    let head = format!(
        "POST /v1/admin/catalog/sources/erp/products HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\
         Authorization: Bearer {key}\r\nContent-Type: application/jsonl\r\n\
         Content-Length: {length}\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(file.as_bytes()).ok()?;
    Some(stream)
}

/// SC-003. Half of the loads lose the client, and the others the server. Then the file is sent again.
#[sqlx::test]
async fn an_interrupted_load_can_be_sent_again(db: PgPool) {
    let start = || {
        let folder = std::env::temp_dir();
        let copy = Copy::start(&url(&db), "catalog", &["--files", folder.to_str().unwrap()]);
        copy.wait_until_ready();
        copy
    };
    let mut copy = start();
    let key = access_key(&db).await;
    let (mut partly, mut state) = (0, 1_u64);
    for round in 0..ROUNDS {
        let file = file(round);
        let stream = begin(copy.port("public"), &key, &file).unwrap();
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        thread::sleep(Duration::from_millis((state >> 33) % 90));
        if round % 2 == 0 {
            // The server may have finished already.
            let _ = stream.shutdown(Shutdown::Both);
        } else {
            copy.process.kill().unwrap();
            copy = start();
        }
        let done = "SELECT count(*) FROM catalog.product WHERE name = $1";
        let done: i64 = sqlx::query_scalar(done)
            .bind(format!("Round {round}"))
            .fetch_one(&db)
            .await
            .unwrap();
        partly += u32::from(done > 0 && done < i64::from(PRODUCTS));

        let mut stream = begin(copy.port("public"), &key, &file).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.contains("\"refused\":0}}"), "{answer}");
        // Exactly one version for each round, whatever the interrupted load had done.
        let wrong: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM catalog.product WHERE name <> $1 OR version <> $2)
                 + abs($3 - (SELECT count(*) FROM catalog.product))
                 + abs($3 - (SELECT count(*) FROM catalog.product_key))
                 + abs($3 * $4 - (SELECT count(*) FROM catalog.variant))
                 + abs($3 * $2 - (SELECT count(*) FROM kernel.change WHERE kind = 'catalog.product'))",
        )
        .bind(format!("Round {round}"))
        .bind(i64::from(round) + 1)
        .bind(i64::from(PRODUCTS))
        .bind(if round < 50 { 1_i64 } else { 2 })
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(wrong, 0, "round {round}");
    }
    println!("{partly} loads were interrupted in the middle");
    assert!(partly > ROUNDS / 5, "{partly}");
}
