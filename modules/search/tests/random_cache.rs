//! SC-001: after random edits, each kept page is equal to one that is made new. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use catalog::api::{
    AddAttribute, AddChannel, EditAttribute, EditChannel, EditLanguage, EditMarket, EditProduct,
    SetImages, TranslateAttribute, TranslateWords,
};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::edits::{
    CATEGORIES, CODES, PRODUCTS, allow_rebuild, change, change_something, edit_period, start,
    version,
};
use support::{Random, Shop, photo, work};

const CHANNELS: u64 = 4;
const PAGES: usize = 160;
const ROUNDS: usize = 14;

fn random_page(random: &mut Random) -> String {
    let what = random.one_of(&["products", "products", "filters"]);
    let mut page = format!("/search/{what}?channel={}", random.below(CHANNELS) + 1);
    if random.chance(3) {
        page += &format!("&language={}", random.one_of(&CODES));
    }
    if random.chance(2) {
        page += &format!("&category={}", random.id(CATEGORIES));
    }
    if random.chance(4) {
        page += &format!(
            "&words={}",
            random.one_of(&["n", "p", "special", "n1", "p1", "!"])
        );
    }
    if random.chance(4) {
        page += &format!("&options=Size:{}", random.one_of(&["S", "L", "S,L"]));
    }
    if random.chance(4) {
        page += &format!("&attributes=material:{}", random.one_of(&["oak", "steel"]));
    }
    if random.chance(4) {
        page += &format!("&price={}", random.one_of(&["..3", "4..", "2..6", "0"]));
    }
    if what == "products" {
        if random.chance(3) {
            page += &format!(
                "&sort={}",
                random.one_of(&["name", "newest", "lowest_price", "highest_price"])
            );
        }
        if random.chance(2) {
            page += &format!("&limit={}", random.id(4));
        }
    }
    page
}

/// What the index does not have, or what the other random edits leave out.
async fn change_what_is_live(shop: &Shop, random: &mut Random, photos: &[i64]) -> bool {
    let of = |table: &str, id: &str| {
        format!("SELECT version::text FROM catalog.{table} WHERE id = {id}")
    };
    match random.below(11) {
        9..=10 => {
            // It begins or ends while the pages are read.
            let soon =
                |random: &mut Random| SystemTime::now() + Duration::from_millis(random.below(4000));
            let start = soon(random);
            let end = random.chance(2).then(|| start + Duration::from_secs(1));
            edit_period(shop, &random.id(3), Some(start), end).await
        }
        0..=1 => {
            let id = random.id(PRODUCTS);
            let sql = format!("SELECT images_version::text FROM catalog.product WHERE id = {id}");
            let count = random.below(3);
            let images = (0..count).map(|_| {
                let file = photos[usize::try_from(random.below(photos.len() as u64)).unwrap()];
                let mut image = json!({"file": file.to_string()});
                if random.chance(2) {
                    image["text"] = json!(random.one_of(&["A photo", "Another"]));
                }
                image
            });
            let images: Vec<_> = images.collect();
            let json = json!({"id": id, "version": version(shop, sql).await, "images": images});
            change::<SetImages>(shop, json).await
        }
        2..=3 => {
            let id = random.id(PRODUCTS);
            let material = random.one_of(&["oak", "steel"]);
            let json = json!({"id": id, "version": version(shop, of("product", &id)).await,
                "attributes": {"material": material}});
            change::<EditProduct>(shop, json).await
        }
        4 => {
            let id = random.id(CHANNELS);
            let version = version(shop, of("channel", &id)).await;
            let json = json!({"id": id, "version": version, "open": !random.chance(5)});
            change::<EditChannel>(shop, json).await
        }
        5 => {
            let id = random.id(2);
            let version = version(shop, of("market", &id)).await;
            let json = json!({"id": id, "version": version, "open": !random.chance(12)});
            change::<EditMarket>(shop, json).await
        }
        6 => {
            let id = random.id(8);
            let version = version(shop, of("language", &id)).await;
            let json = json!({"id": id, "version": version, "main": true});
            change::<EditLanguage>(shop, json).await
        }
        7 => {
            let name = format!("M{}", random.below(100));
            if random.chance(2) {
                let version = version(shop, of("attribute", "4")).await;
                let json = json!({"id": "4", "version": version, "name": name,
                    "public": !random.chance(4)});
                return change::<EditAttribute>(shop, json).await;
            }
            let language = random.one_of(&CODES);
            let sql = format!(
                "SELECT t.version::text FROM catalog.attribute_label t
                 JOIN catalog.language l ON l.id = t.language_id
                 WHERE attribute_id = 4 AND l.code = '{language}'"
            );
            let version = version(shop, sql).await;
            let json = json!({"id": "4", "language": language, "version": version, "name": name,
                "choices": {"oak": format!("Oak {name}")}});
            change::<TranslateAttribute>(shop, json).await
        }
        _ => {
            let language = random.one_of(&CODES);
            let text = format!("T{}", random.below(100));
            let sql = format!(
                "SELECT w.version::text FROM catalog.word w
                 JOIN catalog.language l ON l.id = w.language_id
                 WHERE l.code = '{language}'"
            );
            let version = version(shop, sql).await;
            let word = json!({"option": "Size", "text": text, "version": version});
            let json = json!({"language": language, "words": [word]});
            change::<TranslateWords>(shop, json).await
        }
    }
}

async fn random_edits(db: PgPool, seed: u64) {
    let shop = start(&db).await;
    let material = json!({"code": "material", "name": "Material", "owner": "product",
        "kind": "choice", "public": true,
        "choices": [{"code": "oak", "name": "Oak"}, {"code": "steel", "name": "Steel"}]});
    shop.run::<AddAttribute>(material).await.unwrap();
    for (place, code) in ["one", "two", "three", "four"].iter().enumerate() {
        let market = (place % 2 + 1).to_string();
        let json = json!({"market": market, "code": code, "name": code, "open": true});
        shop.run::<AddChannel>(json).await.unwrap();
    }
    for id in ["1", "2"] {
        let json = json!({"id": id, "version": "1", "open": true});
        shop.run::<EditMarket>(json).await.unwrap();
    }
    let photos = [photo(&shop).await, photo(&shop).await, photo(&shop).await];
    let mut random = Random(seed);
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let mut edits = 0;
    while edits < 150 {
        edits += u32::from(change_something(&shop, &mut random).await);
    }
    work(&mut indexer).await;
    let cached = shop.cached().await;
    let (mut kept, mut made, mut live) = (0, 0, 0);
    let mut changed: HashMap<String, u32> = HashMap::new();
    for _ in 0..ROUNDS {
        let pages: Vec<_> = (0..PAGES).map(|_| random_page(&mut random)).collect();
        let mut first = Vec::new();
        for page in &pages {
            first.push(cached.get(page).await.0);
        }
        let edits = random.below(6) + 1;
        let mut done = 0;
        while done < edits {
            let is_live = random.chance(2);
            let is_done = match is_live {
                true => change_what_is_live(&shop, &mut random, &photos).await,
                false => change_something(&shop, &mut random).await,
            };
            done += u64::from(is_done);
            live += u32::from(is_live && is_done);
            // Some pages are made while the index is behind.
            let page = random.below(PAGES as u64);
            cached.get(&pages[usize::try_from(page).unwrap()]).await;
            if random.chance(4) {
                indexer.step().await.unwrap();
            }
        }
        if random.chance(5) {
            allow_rebuild(&shop).await;
        }
        work(&mut indexer).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        for (page, first) in pages.iter().zip(first) {
            let (mut answer, mut was_kept) = cached.get(page).await;
            let mut new = shop.get(None, page).await;
            if answer != new {
                // A price list may have begun just now, and a kept page can be a second old.
                tokio::time::sleep(Duration::from_secs(1)).await;
                (answer, was_kept) = cached.get(page).await;
                new = shop.get(None, page).await;
            }
            assert_eq!(answer, new, "seed {seed}, {page}, kept: {was_kept}");
            if first.0 == 200 {
                *(if was_kept { &mut kept } else { &mut made }) += 1;
            }
            if new.0 == 200 && first != new {
                *changed.entry(page.clone()).or_default() += 1;
            }
        }
    }
    let changed = changed.len();
    println!("seed {seed}: {kept} kept, {made} made again, {changed} changed, {live} live edits");
    assert!(kept > 350 && changed > 20 && live > 10);
}

#[sqlx::test]
async fn after_random_edits(db: PgPool) {
    random_edits(db, 11).await;
}

#[sqlx::test]
async fn after_other_random_edits(db: PgPool) {
    random_edits(db, 0xBEEF).await;
}

#[sqlx::test]
async fn after_more_random_edits(db: PgPool) {
    random_edits(db, 987_654_321).await;
}
