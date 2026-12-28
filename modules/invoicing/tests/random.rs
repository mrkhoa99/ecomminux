//! SC-001: random orders, refunds and cancellations, while some attempts to write documents fail. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ecomminux_kernel::Module;
use ecomminux_kernel::change::ReaderError;
use invoicing::Invoicing;
use payment::api::{NewRefund, SetMethods};
use sales::api::CancelOrder;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, body, euro, follow, pay, place, shop_with, visitor, with, work};
use tax::api::SetProductTaxClass;
use tokio::task::JoinSet;

const ORDERS: u64 = 300;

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

/// Follows the change log in small steps. Some of them fail in the middle. Gives how many.
async fn write(shop: Arc<Shop>, is_over: Arc<AtomicBool>) -> u32 {
    let all = shop.registry.followers();
    let own = all.iter().find(|one| one.name() == "invoicing.orders");
    let own = own.unwrap();
    let mut failed = 0;
    loop {
        let was_over = is_over.load(Ordering::Relaxed);
        let reader = shop.database.reader(own.name(), own.kinds()).await;
        // After a failure, the database needs a moment to see that the old reader is gone.
        let Some(mut reader) = reader.unwrap() else {
            tokio::time::sleep(Duration::from_millis(5)).await;
            continue;
        };
        loop {
            match reader.next(20).await {
                Ok(batch) if batch.is_empty() => {
                    if was_over {
                        return failed;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    break;
                }
                Ok(batch) => {
                    if own.update(&mut reader, &batch).await.is_err() {
                        failed += 1;
                        break;
                    }
                }
                Err(ReaderError::MustRebuild) => {
                    reader.begin_rebuild().await.unwrap();
                    if own.build(&shop.database).await.is_err() {
                        failed += 1;
                        break;
                    }
                    reader.finish_rebuild().await.unwrap();
                }
                Err(error) => panic!("{error}"),
            }
        }
    }
}

/// Buys, refunds and cancels. Gives how many refunds and cancellations were accepted.
async fn person(shop: Arc<Shop>, seed: u64, goods: Vec<String>) -> [u32; 2] {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ (seed * 977));
    let mut done = [0; 2];
    for order in 0..ORDERS / 3 {
        let guest = visitor(u32::try_from(seed * 1000 + order).unwrap());
        for variant in goods
            .iter()
            .take(1 + usize::try_from(random.below(3)).unwrap())
        {
            let quantity = 1 + i64::try_from(random.below(3)).unwrap();
            shop.put_in(&guest, variant, quantity).await;
        }
        shop.to_paris(&guest).await;
        let totals = shop.read(&guest).await;
        let provider =
            ["test", "test", "cash_on_delivery"][usize::try_from(random.below(3)).unwrap()];
        let payment = json!({"payment": {"provider": provider, "token": "approve"}});
        let body = with(body(totals["total"]["amount"].as_str().unwrap()), payment);
        let (status, answer) = place(&shop, &guest, body).await;
        assert_eq!(status, 200, "{answer}");
        pay(&shop, &guest, answer["number"].as_str().unwrap()).await;
        for _ in 0..3 {
            let id = (1 + random.below(seed * order + 1)).to_string();
            if random.below(4) == 0 {
                let cancel = json!({"order": id, "reason": "other"});
                done[1] += u32::from(shop.run::<CancelOrder>(cancel).await.is_ok());
            } else {
                let cents = 1 + random.below(3000);
                let amount = euro(&format!("{}.{:02}", cents / 100, cents % 100));
                let refund = json!({"payment": id, "amount": amount});
                done[0] += u32::from(shop.run::<NewRefund>(refund).await.is_ok());
            }
        }
    }
    done
}

#[sqlx::test]
async fn no_number_is_missing(db: PgPool) {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Invoicing)];
    let shop = Arc::new(shop_with(&db, more, true).await);
    let methods = ["test", "cash_on_delivery"].map(|one| json!({"provider": one, "name": one}));
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let mut goods = Vec::new();
    for (sku, price) in [("SHIRT", "29.99"), ("BOOK", "9.95"), ("MUG", "0.07")] {
        goods.push(shop.sold(sku, price, json!({})).await);
    }
    let sql = "SELECT product_id FROM catalog.variant WHERE sku = 'BOOK'";
    let book = shop.number(sql).await.to_string();
    let class = json!({"class": "books", "products": [book]});
    shop.run::<SetProductTaxClass>(class).await.unwrap();
    // One of 25 documents cannot be saved, after its number was counted up.
    let fail = "UPDATE inventory.level SET quantity = 100000;
         CREATE FUNCTION fail() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN IF random() < 0.04 THEN RAISE EXCEPTION 'a test'; END IF; RETURN NEW; END $$;
         CREATE TRIGGER fail AFTER INSERT ON invoicing.document FOR EACH ROW EXECUTE FUNCTION fail()";
    sqlx::raw_sql(fail).execute(&db).await.unwrap();
    let is_over = Arc::new(AtomicBool::new(false));
    let writer = tokio::spawn(write(Arc::clone(&shop), Arc::clone(&is_over)));
    let mut people = JoinSet::new();
    for seed in 1..=3 {
        people.spawn(person(Arc::clone(&shop), seed, goods.clone()));
    }
    // Some orders wait for the seller.
    while shop.number("SELECT count(*) FROM invoicing.waiting").await < 20 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let seller = json!({"market": "1", "name": "Shirts Ltd", "street": "2 Port", "city": "Lyon", "country": "FR",
        "tax_number": "FR1", "invoice_prefix": "INV-", "credit_prefix": "CN-"});
    shop.run::<invoicing::api::SetSeller>(seller).await.unwrap();
    while !people.is_empty() {
        work(&shop).await;
        let next = tokio::time::timeout(Duration::from_millis(50), people.join_next()).await;
        if let Ok(Some(done)) = next {
            println!("refunds and cancellations: {:?}", done.unwrap());
        }
    }
    for _ in 0..4 {
        work(&shop).await;
    }
    is_over.store(true, Ordering::Relaxed);
    let failed = writer.await.unwrap();
    println!("{failed} attempts have failed");
    assert!(failed > 5);
    sqlx::raw_sql("DROP TRIGGER fail ON invoicing.document")
        .execute(&db)
        .await
        .unwrap();
    // The job of the seller may have failed. It is tried again.
    for _ in 0..2 {
        work(&shop).await;
        follow(&shop).await;
    }
    let count = async |sql: &str| shop.number(sql).await;
    let kinds = "SELECT string_agg(prefix || last, ' ' ORDER BY prefix DESC) FROM invoicing.series";
    println!("{:?}", shop.texts(kinds).await);
    assert!(count("SELECT count(*) FROM invoicing.document WHERE kind = 'credit_note'").await > 50);
    for (what, sql) in [
        (
            "a gap in the numbers",
            "SELECT count(*) FROM invoicing.series s WHERE last <> (SELECT count(*) FROM invoicing.document WHERE prefix = s.prefix)
                 OR last <> (SELECT max(place) FROM invoicing.document WHERE prefix = s.prefix)",
        ),
        (
            "a later number with an earlier time",
            "SELECT count(*) FROM (
                 SELECT issued_at < lag(issued_at) OVER (PARTITION BY prefix ORDER BY place) AS is_wrong FROM invoicing.document
             ) a WHERE is_wrong",
        ),
        (
            "a confirmed order without an invoice",
            "SELECT count(*) FROM sales.purchase o WHERE state = 'confirmed' AND NOT EXISTS (
                 SELECT FROM invoicing.document WHERE order_id = o.id AND kind = 'invoice')",
        ),
        (
            "an invoice that is not like its order",
            "SELECT count(*) FROM invoicing.document d JOIN sales.purchase o ON o.id = d.order_id
             WHERE d.kind = 'invoice' AND (d.content #>> '{total,amount}')::numeric * 100 <> o.total",
        ),
        (
            "credit notes that do not fit the money",
            "SELECT count(*) FROM sales.purchase o JOIN invoicing.document i ON i.order_id = o.id AND i.kind = 'invoice'
             WHERE (SELECT coalesce(sum((content #>> '{total,amount}')::numeric * 100), 0) FROM invoicing.document WHERE invoice_id = i.id)
                 <> CASE o.state WHEN 'cancelled' THEN o.total ELSE (
                     SELECT coalesce(sum(minor), 0) FROM payment.move
                     WHERE payment_id = o.payment_id AND kind = 'refund' AND state = 'done') END",
        ),
        (
            "a rate with a wrong rest",
            "SELECT count(*) FROM (
                 SELECT o.state, sum(f * (r #>> '{net,amount}')::numeric) AS net, sum(f * (r #>> '{tax,amount}')::numeric) AS tax,
                     sum(f * (r #>> '{gross,amount}')::numeric) AS gross
                 FROM invoicing.document d JOIN sales.purchase o ON o.id = d.order_id, jsonb_array_elements(d.content -> 'taxes') r,
                     LATERAL (SELECT CASE d.kind WHEN 'invoice' THEN 1 ELSE -1 END AS f) sign
                 GROUP BY o.id, r ->> 'percent'
             ) a WHERE net < 0 OR tax < 0 OR net + tax <> gross OR state = 'cancelled' AND gross <> 0",
        ),
        (
            "an order that waits",
            "SELECT count(*) FROM invoicing.waiting",
        ),
    ] {
        assert_eq!(count(sql).await, 0, "{what}");
    }
}
