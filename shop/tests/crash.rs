//! SC-001 of the spec 047: real programs are killed while people order. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../modules/sales/tests/support/mod.rs"]
mod support;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::ConnectOptions;
use sqlx::postgres::PgPool;
use support::{Shop, body, shop, visitor, with};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

const GUESTS: u32 = 10;
const ORDERS_EACH: u32 = 30;
const KILLS: u32 = 20;

/// A simple generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

/// A running copy of the shop. It is killed when it is dropped.
struct Copy {
    process: Child,
    /// 0 until it can be used.
    port: Arc<AtomicU32>,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn start(url: &str, files: &str) -> Copy {
    let mut process = Command::new(env!("CARGO_BIN_EXE_ecomminux"))
        .args([
            "run",
            "--role=all",
            "--listen=127.0.0.1:0",
            "--ops-listen=127.0.0.1:0",
        ])
        .args(["--files", files])
        .env("DATABASE_URL", url)
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let port = Arc::new(AtomicU32::new(0));
    let lines = BufReader::new(process.stderr.take().unwrap()).lines();
    let found = Arc::clone(&port);
    std::thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            if line.starts_with("error") {
                eprintln!("a copy of the shop does not start: {line}");
            }
            if line.contains("public address open") {
                let number = line.rsplit(':').next().unwrap().trim().parse().unwrap();
                found.store(number, Ordering::Relaxed);
            }
        }
    });
    Copy { process, port }
}

type Copies = Arc<Mutex<Vec<Copy>>>;

/// One request to one of the copies. `None` if there was no complete answer.
async fn send(
    port: u32,
    guest: &str,
    key: &str,
    address: &str,
    body: &str,
) -> Option<(u16, Value)> {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).await.ok()?;
    let length = body.len();
    let request = format!(
        "POST /v1/{address} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nVisitor: {guest}\r\nIdempotency-Key: {key}\r\n\
         Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
    );
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    Some((
        head.get(9..12)?.parse().ok()?,
        serde_json::from_str(body).ok()?,
    ))
}

/// Sends the same request with the same key to any copy, until there is an answer. Also counts how often there was none.
async fn send_until(
    copies: &Copies,
    guest: &str,
    key: &str,
    address: &str,
    body: &Value,
    lost: &AtomicU32,
) -> Value {
    let begin = Instant::now();
    let body = body.to_string();
    let mut turn = usize::from(key.len().is_multiple_of(2));
    loop {
        assert!(
            begin.elapsed() < Duration::from_secs(60),
            "no answer for {key}"
        );
        turn += 1;
        let port = {
            let copies = copies.lock().unwrap();
            copies[turn % copies.len()].port.load(Ordering::Relaxed)
        };
        if port > 0 {
            let sent = send(port, guest, key, address, &body);
            match timeout(Duration::from_secs(10), sent).await {
                Ok(Some((200, answer))) => return answer,
                // It is busy, or another copy still works on the same request.
                Ok(Some((409 | 429 | 500.., _))) => {}
                Ok(Some((status, answer))) => panic!("{key}: {status} {answer}"),
                Ok(None) | Err(_) => {
                    lost.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        sleep(Duration::from_millis(20)).await;
    }
}

/// Orders again and again. Gives the state that each order must have in the end.
async fn buyer(
    shop: Arc<Shop>,
    copies: Copies,
    number: u32,
    shirt: String,
    lost: Arc<AtomicU32>,
) -> BTreeMap<i64, &'static str> {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ u64::from(number + 1));
    let guest = visitor(number);
    let mut expected = BTreeMap::new();
    for round in 0..ORDERS_EACH {
        // The cart is not a part of this test, so it does not use the copies.
        shop.put_in(&guest, &shirt, 1).await;
        shop.to_paris(&guest).await;
        let (token, end) = match random.below(3) {
            0 => ("decline", "cancelled 0"),
            1 => ("confirm", "confirmed 1"),
            _ => ("approve", "confirmed 1"),
        };
        let order = with(
            body("35.00"),
            json!({"payment": {"provider": "test", "token": token}}),
        );
        let key = format!("order-{number}-{round}");
        let placed = send_until(&copies, &guest, &key, support::ORDERS, &order, &lost).await;
        let id = placed["id"].as_str().unwrap().parse().unwrap();
        assert!(
            expected.insert(id, end).is_none(),
            "one order for two requests"
        );
        // Half of them close the page.
        if random.below(2) == 0 {
            let address = format!(
                "sales/my-orders/{}/payment",
                placed["number"].as_str().unwrap()
            );
            let key = format!("payment-{number}-{round}");
            send_until(&copies, &guest, &key, &address, &json!({}), &lost).await;
        }
    }
    expected
}

#[sqlx::test]
async fn killed_programs_leave_only_correct_orders(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let many = "UPDATE inventory.level SET quantity = 1000000";
    sqlx::raw_sql(many).execute(&db).await.unwrap();
    let url = db.connect_options().to_url_lossy().to_string();
    let folder = std::env::temp_dir().join(format!("ecomminux-crash-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let files = folder.to_str().unwrap().to_owned();
    let copies: Copies = Arc::new(Mutex::new((0..3).map(|_| start(&url, &files)).collect()));
    let lost = Arc::new(AtomicU32::new(0));
    let mut buyers = JoinSet::new();
    for guest in 0..GUESTS {
        let (shop, copies, lost) = (Arc::clone(&shop), Arc::clone(&copies), Arc::clone(&lost));
        buyers.spawn(buyer(shop, copies, guest, shirt.clone(), lost));
    }
    let mut random = Random(7);
    let mut kills = 0;
    let mut expected = BTreeMap::new();
    loop {
        // Only one that works is killed, and then another one takes its place.
        sleep(Duration::from_millis(random.below(1500))).await;
        let place = kills as usize % 3;
        let ended = copies.lock().unwrap()[place].process.try_wait().unwrap();
        assert!(ended.is_none(), "a copy has ended by itself: {ended:?}");
        let works = copies.lock().unwrap()[place].port.load(Ordering::Relaxed) > 0;
        // On a slow computer, more kills would let no order come to its end.
        if works && kills < KILLS {
            let new = start(&url, &files);
            let old = std::mem::replace(&mut copies.lock().unwrap()[place], new);
            tokio::task::spawn_blocking(move || drop(old))
                .await
                .unwrap();
            kills += 1;
        }
        while let Some(own) = buyers.try_join_next() {
            expected.extend(own.unwrap());
        }
        if buyers.is_empty() && kills >= KILLS {
            break;
        }
    }
    println!(
        "{} orders, {kills} killed, {} requests without an answer",
        expected.len(),
        lost.load(Ordering::Relaxed)
    );
    assert_eq!(expected.len(), (GUESTS * ORDERS_EACH) as usize);
    assert!(
        lost.load(Ordering::Relaxed) > 0,
        "nobody has noticed a kill"
    );

    // The hours until the shop looks again, and the time until a lost job is free, are over at once.
    let begin = Instant::now();
    let pending = "SELECT count(*) FROM sales.purchase WHERE state = 'pending'";
    while shop.number(pending).await > 0 {
        assert!(
            begin.elapsed() < Duration::from_secs(60),
            "{} are still pending",
            shop.number(pending).await
        );
        let later = "UPDATE kernel.job SET next_at = now();
             UPDATE payment.payment SET busy_until = NULL WHERE busy_until IS NOT NULL";
        sqlx::raw_sql(later).execute(&db).await.unwrap();
        sleep(Duration::from_secs(1)).await;
    }
    let sql = "SELECT concat_ws(' ', id, state,
             (SELECT coalesce(sum(quantity), 0) FROM inventory.reservation WHERE order_id = p.id))
         FROM sales.purchase p ORDER BY p.id";
    let expected: Vec<_> = expected
        .iter()
        .map(|(id, end)| format!("{id} {end}"))
        .collect();
    assert_eq!(shop.texts(sql).await, expected);
    for (what, sql) in [
        (
            "a counter of the stock",
            "SELECT count(*) FROM inventory.level WHERE reserved <> (SELECT sum(quantity) FROM inventory.reservation)",
        ),
        (
            "not finished once",
            "SELECT count(*) FROM (SELECT FROM kernel.change WHERE kind = 'sales.order'
                 GROUP BY record_id HAVING count(*) <> 2) t",
        ),
        (
            "another result than the payment",
            "SELECT count(*) FROM sales.purchase p JOIN payment.payment y ON y.id = p.payment_id
             WHERE (p.state, y.state) NOT IN (('confirmed', 'approved'), ('cancelled', 'declined'))",
        ),
    ] {
        assert_eq!(shop.number(sql).await, 0, "{what}");
    }
    copies.lock().unwrap().clear();
    std::fs::remove_dir_all(&folder).unwrap();
}
