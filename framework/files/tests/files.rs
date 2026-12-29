//! Files over a real address, with a folder and with S3. Every test runs with both.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use sqlx::postgres::PgPool;

use support::{Answer, Kept, PDF, PNG, Server, Where, film, request, start};

macro_rules! with_both {
    ($($test:ident),* $(,)?) => {
        mod folder {
            use super::*;
            $(#[sqlx::test] async fn $test(db: PgPool) {
                super::$test(start(&db, Where::Folder).await, db).await;
            })*
        }
        mod s3 {
            use super::*;
            $(#[sqlx::test] async fn $test(db: PgPool) {
                super::$test(start(&db, Where::S3).await, db).await;
            })*
        }
    };
}

with_both!(
    a_photo_is_sent_used_and_shown,
    a_large_file_and_its_parts,
    wrong_files_are_refused_and_not_kept,
    a_sent_file_can_be_used_after_a_failed_command,
    unused_files_are_removed_after_a_day,
    a_broken_connection_leaves_nothing,
    a_private_file_is_only_for_allowed_callers,
    harmful_files_cannot_run,
    files_are_checked_and_copied,
    a_stopped_upload_is_removed,
    many_callers_at_once,
);

async fn a_photo_is_sent_used_and_shown(server: Server, _: PgPool) {
    let key = server.editor.key.clone();
    let photo = request("POST", "/v1/admin/shop/files/photo")
        .key(&key)
        .header("File-Name", "..%2F%C3%A9%20%22a%22.png")
        // The platform looks at the content, not at this.
        .header("Content-Type", "text/html")
        .body(PNG);
    let sent = server.send(&photo).await;
    assert_eq!(sent.status, 200, "{}", sent.text());
    let size = PNG.len().to_string();
    let expected = serde_json::json!({
        "id": "1", "name": "../é \"a\".png", "type": "image/png", "size": size
    });
    assert_eq!(sent.json(), expected);
    assert_eq!(sent.header("cache-control"), Some("no-store"));

    let address = server.address(1).await;
    server.get(&address).await.is_unknown();
    server.use_file("shop.photo", 1).await.unwrap();
    // Without a key, and also with one that no longer works.
    let read = server.get(&address).await;
    assert_eq!((read.status, &*read.body), (200, PNG));
    let wrong = request("GET", &address).key("ecomminux_wrong");
    assert_eq!(server.send(&wrong).await.body, PNG);

    assert_eq!(read.header("content-type"), Some("image/png"));
    assert_eq!(read.header("content-length"), Some(&*size));
    assert_eq!(read.header("x-content-type-options"), Some("nosniff"));
    let policy = Some("default-src 'none'; sandbox");
    assert_eq!(read.header("content-security-policy"), policy);
    let cache = Some("public, max-age=31536000, immutable");
    assert_eq!(read.header("cache-control"), cache);
    let name = Some("inline; filename*=UTF-8''..%2F%C3%A9%20%22a%22.png");
    assert_eq!(read.header("content-disposition"), name);

    let head = server.send(&request("HEAD", &address)).await;
    assert_eq!((head.status, head.body.len()), (200, 0));
    assert_eq!(head.header("content-length"), Some(&*size));
    let tag = read.header("etag").unwrap();
    let known = request("GET", &address).header("If-None-Match", tag);
    let known = server.send(&known).await;
    assert_eq!((known.status, known.body.len()), (304, 0));
    assert_eq!(known.header("cache-control"), cache);

    // After the last use, a page that is still open can show it.
    server.release("shop.photo", 1).await;
    assert_eq!(server.get(&address).await.status, 200);
}

async fn a_large_file_and_its_parts(server: Server, _: PgPool) {
    // More than two parts of 5 MB, and exactly two.
    for (size, id) in [(11_000_000, 1), (10 * 1024 * 1024, 2), (5 * 1024 * 1024, 3)] {
        let film = film(size);
        assert_eq!(server.sent("film", &film).await, id);
        server.use_file("shop.film", id).await.unwrap();
        let address = server.address(id).await;
        assert!(server.get(&address).await.body == film);
        for (range, part) in [
            ("bytes=0-0", 0..1),
            ("bytes=5242870-5242899", 5_242_870..5_242_900.min(size)),
            ("bytes=-7", size - 7..size),
            ("bytes=5000000-", 5_000_000..size),
        ] {
            if part.start >= part.end {
                continue;
            }
            let asked = request("GET", &address).header("Range", range);
            let answer = server.send(&asked).await;
            assert_eq!(answer.status, 206, "{range}");
            assert!(answer.body == film[part.clone()], "{range}");
            let expected = format!("bytes {}-{}/{size}", part.start, part.end - 1);
            assert_eq!(answer.header("content-range"), Some(&*expected));
        }
        let asked = request("GET", &address).header("Range", "bytes=99999999-");
        assert_eq!(
            server.send(&asked).await.error(),
            (416, "wrong_range".into())
        );
        let end = size as u64;
        assert!(server.read_part(id, 7..20).await == film[7..20]);
        assert!(server.read_part(id, end - 9..end).await == film[size - 9..]);
        let old = request("GET", &address)
            .header("Range", "bytes=0-0")
            .header("If-Range", "\"other\"");
        assert_eq!(server.send(&old).await.status, 200);
    }
}

async fn wrong_files_are_refused_and_not_kept(server: Server, _: PgPool) {
    let key = server.editor.key.clone();
    let photo = |body: &[u8]| {
        request("POST", "/v1/admin/shop/files/photo")
            .key(&key)
            .header("File-Name", "photo.jpg")
            .body(body)
    };
    let mut large = PNG.to_vec();
    large.resize(1024 * 1024, 7);
    assert_eq!(server.send(&photo(&large)).await.status, 200, "just fits");
    server.clean_all().await;

    large.push(7);
    let too_large = (413, "file_too_large".to_owned());
    assert_eq!(server.send(&photo(&large)).await.error(), too_large);
    // Without a stated length.
    assert_eq!(
        server.send(&photo(&large).chunked()).await.error(),
        too_large
    );

    let invalid = |answer: Answer, field: &str, code: &str| {
        assert_eq!(answer.error(), (422, "invalid_input".into()));
        let problem = &answer.json()["problems"][0];
        assert_eq!(
            (&problem["field"], &problem["code"]),
            (&field.into(), &code.into())
        );
    };
    invalid(server.send(&photo(b"")).await, "file", "required");
    invalid(
        server.send(&photo(b"MZ\x90\0\x03\0")).await,
        "file",
        "wrong_type",
    );
    invalid(server.send(&photo(PDF)).await, "file", "wrong_type");
    let named = |name: Option<&str>| {
        let photo = request("POST", "/v1/admin/shop/files/photo")
            .key(&key)
            .body(PNG);
        match name {
            Some(name) => photo.header("File-Name", name),
            None => photo,
        }
    };
    let long = "a".repeat(256);
    for name in [
        None,
        Some(""),
        Some("a%0Ab"),
        Some("a%00"),
        Some("%FF"),
        Some(&*long),
    ] {
        invalid(server.send(&named(name)).await, "name", "invalid");
    }

    let other = server.app(&["shop.view"]).await;
    let code = |status, code: &str| (status, code.to_owned());
    let by = |key: &str| {
        request("POST", "/v1/admin/shop/files/photo")
            .key(key)
            .header("File-Name", "a")
            .body(PNG)
    };
    assert_eq!(
        server.send(&by(&other)).await.error(),
        code(403, "not_allowed")
    );
    assert_eq!(
        server.send(&by("wrong")).await.error(),
        code(401, "unknown_caller")
    );
    let nobody = request("POST", "/v1/admin/shop/files/photo")
        .header("File-Name", "a")
        .body(PNG);
    assert_eq!(server.send(&nobody).await.error(), code(401, "not_allowed"));
    let retry = photo(PNG).header("Idempotency-Key", "k1");
    let refused = code(400, "retry_key_not_supported");
    assert_eq!(server.send(&retry).await.error(), refused);
    let dry = photo(PNG).header("Dry-Run", "true");
    let refused = code(400, "dry_run_not_supported");
    assert_eq!(server.send(&dry).await.error(), refused);
    let unknown = request("POST", "/v1/admin/shop/files/song")
        .key(&key)
        .body(PNG);
    assert_eq!(
        server.send(&unknown).await.error(),
        code(404, "unknown_address")
    );
    let method = request("GET", "/v1/admin/shop/files/photo");
    assert_eq!(
        server.send(&method).await.error(),
        code(405, "wrong_method")
    );

    assert_eq!(server.kept().await, Kept::default());
}

async fn a_sent_file_can_be_used_after_a_failed_command(server: Server, _: PgPool) {
    let id = server.sent("photo", PNG).await;
    server.use_and_fail("shop.photo", id).await;
    let address = server.address(id).await;
    server.get(&address).await.is_unknown();
    server.use_file("shop.photo", id).await.unwrap();
    assert_eq!(server.get(&address).await.body, PNG);
}

async fn unused_files_are_removed_after_a_day(server: Server, _: PgPool) {
    let used = server.sent("photo", PNG).await;
    server.use_file("shop.photo", used).await.unwrap();
    let released = server.sent("photo", PNG).await;
    server.use_file("shop.photo", released).await.unwrap();
    server.release("shop.photo", released).await;
    server.sent("film", &film(6_000_000)).await;
    let released = server.address(released).await;
    server.wait(23).await;
    assert_eq!(server.clean().await, 0);
    assert_eq!(server.kept().await, Kept { rows: 3, files: 3 });
    server.wait(2).await;
    assert_eq!(server.clean().await, 2);
    assert_eq!(server.kept().await, Kept { rows: 1, files: 1 });
    server.get(&released).await.is_unknown();
    let used = server.address(used).await;
    assert_eq!(server.get(&used).await.body, PNG);
}

async fn a_broken_connection_leaves_nothing(server: Server, _: PgPool) {
    let key = server.editor.key.clone();
    for (part, chunked) in [(20, false), (9_000_000, false), (9_000_000, true)] {
        let film = film(11_000_000);
        let mut upload = request("POST", "/v1/admin/shop/files/film")
            .key(&key)
            .header("File-Name", "a.mp4")
            .body(&film);
        if chunked {
            upload = upload.chunked();
        }
        server.send_only(&upload, part).await;
        server.wait_until_empty().await;
    }
}

async fn a_private_file_is_only_for_allowed_callers(server: Server, _: PgPool) {
    let id = server.sent("paper", PDF).await;
    let address = server.address(id).await;
    let reader = server.app_with_role(&["shop.view"]).await;
    let other = server.app(&["shop.edit"]).await;
    let ask = async |key: &str| server.send(&request("GET", &address).key(key)).await;

    // Allowed by the module, which says no while the file is not used.
    ask(&reader.key).await.is_unknown();
    server.use_file("shop.paper", id).await.unwrap();
    let read = ask(&reader.key).await;
    assert_eq!((read.status, &*read.body), (200, PDF));
    assert_eq!(read.header("cache-control"), Some("no-store"));
    let disposition = read.header("content-disposition").unwrap();
    assert!(disposition.starts_with("attachment;"), "{disposition}");

    // The same answer for a file that does not exist, for everybody.
    let nothing = format!("/files/{}", "0".repeat(32));
    for key in [Some(&*other), Some("wrong"), None] {
        let get = |address: &str| {
            let get = request("GET", address);
            key.map_or(get.clone(), |key| get.key(key))
        };
        let refused = server.send(&get(&address)).await;
        let unknown = server.send(&get(&nothing)).await;
        assert!([401, 404].contains(&refused.status));
        assert_eq!(refused.without_request_id(), unknown.without_request_id());
        let part = server
            .send(&get(&address).header("Range", "bytes=0-1"))
            .await;
        assert_eq!(part.without_request_id(), unknown.without_request_id());
        let same = get(&address).header("If-None-Match", "*");
        let same = server.send(&same).await;
        assert_eq!(same.without_request_id(), unknown.without_request_id());
    }

    server.take_role(&reader).await;
    ask(&reader.key).await.is_unknown();
    for wrong in [
        "/files/x",
        "/files/..%2F..%2Fetc%2Fpasswd",
        "/files/%FF",
        "/files/",
    ] {
        assert_eq!(server.get(wrong).await.status, 404, "{wrong}");
    }
}

/// SC-005. A correct image can be a web page too, so the headers must make it harmless.
async fn harmful_files_cannot_run(server: Server, _: PgPool) {
    const PAGE: &[u8] = b"<html><script>alert(1)</script></html>";
    let starts: [&[u8]; 10] = [
        b"",
        b"\xEF\xBB\xBF<!DOCTYPE html>",
        b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\">",
        b"GIF89a/*",
        PNG,
        b"\xFF\xD8\xFF\xFE\0\x40",
        b"ID3",
        PDF,
        b"\0\0\0\x20ftypisom\0\0\0\0isom",
        b"#!/bin/sh\n",
    ];
    let names = [
        "photo.png",
        "index.html",
        "a.svg",
        "x%22%3B%20filename%3D%22a.html",
        "a.js%27%0D",
    ];
    let key = server.editor.key.clone();
    let (mut read, mut refused) = (0, 0);
    for start in starts {
        for name in names {
            let content = [start, PAGE].concat();
            let mut accepted = None;
            for kind in ["photo", "film"] {
                let file = request("POST", format!("/v1/admin/shop/files/{kind}"))
                    .key(&key)
                    .header("File-Name", name)
                    .body(&content);
                let sent = server.send(&file).await;
                if sent.status != 200 {
                    assert_eq!(sent.status, 422);
                    continue;
                }
                let id: i64 = sent.json()["id"].as_str().unwrap().parse().unwrap();
                server.use_file(&format!("shop.{kind}"), id).await.unwrap();
                let answer = server.get(&server.address(id).await).await;
                assert_eq!(answer.body, content);
                let header = |name| answer.header(name).unwrap();
                assert_eq!(header("x-content-type-options"), "nosniff");
                assert_eq!(
                    header("content-security-policy"),
                    "default-src 'none'; sandbox"
                );
                let (media, show) = (header("content-type"), header("content-disposition"));
                let is_media = ["image/", "audio/", "video/"]
                    .iter()
                    .any(|m| media.starts_with(m));
                assert!(
                    is_media || show.starts_with("attachment;"),
                    "{media} {show}"
                );
                assert!(!media.contains("svg") && !media.contains("html"));
                assert_eq!(show.matches(';').count(), 1, "{show}");
                assert!(!show.contains('"'), "{show}");
                accepted = Some(id);
            }
            if accepted.is_some() {
                read += 1
            } else {
                refused += 1
            }
        }
    }
    assert_eq!((read, refused), (40, 10), "of 50 files");
}

async fn files_are_checked_and_copied(server: Server, _: PgPool) {
    let photo = server.sent("photo", PNG).await;
    server.use_file("shop.photo", photo).await.unwrap();
    let large = film(6_000_000);
    let large_id = server.sent("film", &large).await;
    server.use_file("shop.film", large_id).await.unwrap();
    let paper = server.sent("paper", PDF).await;
    assert_eq!(server.check().await, (3, vec![]));

    // From here to a folder and to S3.
    for to in [Where::Folder, Where::S3] {
        let other = server.another(to).await;
        assert_eq!(server.copy(&other).await, (3, 0, vec![]));
        assert_eq!(server.copy(&other).await, (0, 3, vec![]));
        assert_eq!(other.check().await, (3, vec![]));
        let address = server.address(large_id).await;
        assert!(other.get(&address).await.body == large);
        assert_eq!(other.get(&server.address(photo).await).await.body, PNG);
        // A file that arrives after the first copy.
        let late = server.sent("photo", PNG).await;
        assert_eq!(server.copy(&other).await, (1, 3, vec![]));
        assert_eq!(other.check().await, (4, vec![]));
        server.remove_now(late).await;
    }

    server.damage(large_id).await;
    server.lose(paper).await;
    let problems = vec![
        format!("damaged shop.film {large_id}"),
        format!("missing shop.paper {paper}"),
    ];
    assert_eq!(server.check().await, (3, problems.clone()));
    let other = server.another(Where::Folder).await;
    assert_eq!(server.copy(&other).await, (1, 0, problems));
    let missing = vec![
        format!("missing shop.film {large_id}"),
        format!("missing shop.paper {paper}"),
    ];
    assert_eq!(other.check().await, (3, missing));
    let used = server.address(large_id).await;
    let lost = other.get(&used).await;
    assert_eq!(lost.error(), (503, "temporary".into()));
}

/// The program was killed during an upload, and another copy cleans up.
async fn a_stopped_upload_is_removed(server: Server, _: PgPool) {
    let key = server.editor.key.clone();
    let film = film(11_000_000);
    let upload = request("POST", "/v1/admin/shop/files/film")
        .key(&key)
        .header("File-Name", "a.mp4")
        .body(&film);
    let connection = server.begin(&upload, 10_600_000).await;
    server.wait_for_part().await;
    server.stop();
    let (name, id) = server.unfinished().await;
    server.wait(23).await;
    assert_eq!(server.clean().await, 0);
    server.wait(2).await;
    assert_eq!(server.clean().await, 1);
    drop(connection);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(server.kept().await, Kept::default());
    if let Some(id) = id {
        assert!(server.upload_is_gone(&name, &id).await);
    }
}

/// 10 callers send, use and release files, while clean-ups run.
async fn many_callers_at_once(server: Server, db: PgPool) {
    let used = server.many(10, 20).await;
    let kept = server.kept().await;
    // The last clean-up was stopped in the middle, so a row can be left, but never a file without a row.
    assert!(kept.files <= kept.rows, "{kept:?}");
    server.wait(25).await;
    server.clean().await;
    let count = used.len();
    assert!(count > 20, "{count}");
    assert_eq!(
        server.kept().await,
        Kept {
            rows: count,
            files: count
        }
    );
    assert_eq!(server.check().await, (count as u64, vec![]));
    let rows: Vec<i64> = sqlx::query_scalar("SELECT id FROM kernel.file ORDER BY id")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(rows, used);
}

/// Only with a folder, because the server for S3 cannot be stopped for one test.
#[sqlx::test]
async fn a_storage_that_fails_does_not_stop_the_rest(db: PgPool) {
    let server = start(&db, Where::Folder).await;
    let id = server.sent("photo", PNG).await;
    server.use_file("shop.photo", id).await.unwrap();
    let address = server.address(id).await;
    let key = server.editor.key.clone();
    let photo = request("POST", "/v1/admin/shop/files/photo")
        .key(&key)
        .header("File-Name", "a")
        .body(PNG);
    server.hide_folder(true);
    let failed = (503, "temporary".to_owned());
    assert_eq!(server.send(&photo).await.error(), failed);
    assert_eq!(server.get(&address).await.error(), failed);
    assert_eq!(
        server
            .send(&request("HEAD", "/v1/kernel/visitors"))
            .await
            .status,
        405
    );
    // Commands do not need the storage.
    server.use_file("shop.photo", id).await.unwrap();
    server.hide_folder(false);
    assert_eq!(server.send(&photo).await.status, 200);
    assert_eq!(server.get(&address).await.body, PNG);
}

/// Before it starts, the program writes a small file, and the database does not know it.
#[sqlx::test]
async fn a_stopped_test_of_the_storage_is_removed(db: PgPool) {
    let server = start(&db, Where::Folder).await;
    let old = ["test-0123456789abcdef", "test-0123456789abcdee.part"];
    let old = old.map(|name| server.leave_test(name, 25));
    // Another program may be using it now.
    let new = server.leave_test("test-1123456789abcdef", 23);
    server.clean().await;
    assert_eq!(old.map(|path| path.exists()), [false, false]);
    assert!(new.exists());
}

#[sqlx::test]
async fn a_client_that_stops_sending_is_given_up(db: PgPool) {
    let server = start(&db, Where::Folder).await;
    let key = server.editor.key.clone();
    let film = film(1_000_000);
    let upload = request("POST", "/v1/admin/shop/files/film")
        .key(&key)
        .header("File-Name", "a")
        .body(&film);
    let connection = server.begin(&upload, 500_000).await;
    let answer = Answer::read(connection).await;
    assert_eq!(answer.error(), (408, "too_slow".into()));
    assert_eq!(server.kept().await, Kept::default());
}
