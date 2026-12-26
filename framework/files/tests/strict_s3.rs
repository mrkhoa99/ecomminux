//! What a real S3 server rarely does or does not check, with a small imitation of one.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{Method, StatusCode};
use bytes::Bytes;
use ecomminux_files::{Files, Storage};
use ecomminux_kernel::access::{Caller, Permission};
use ecomminux_kernel::command::Database;
use ecomminux_kernel::file::{Accept, FileKind, FileType, MB};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");
const EDIT: Permission = Permission::new("shop.edit", "Edit");
const FILM: FileKind = FileKind::new("shop.film", &EDIT, &[FileType::Any], 20 * MB);
const PART: usize = 5 * 1024 * 1024;

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![Accept::public(FILM)]
    }
}

/// Remembers the size of each part, and never cancels the upload `stuck`.
async fn answer(parts: Arc<Mutex<Vec<usize>>>, request: Request) -> (StatusCode, String) {
    let query = request.uri().query().unwrap_or_default().to_owned();
    let method = request.method().clone();
    let size = to_bytes(request.into_body(), 2 * PART).await.unwrap().len();
    if method == Method::DELETE && query.contains("uploadId=stuck") {
        return (StatusCode::FORBIDDEN, String::new());
    }
    if query.contains("partNumber") {
        parts.lock().unwrap().push(size);
    }
    let text = if query.contains("uploadId") {
        "<CompleteMultipartUploadResult><ETag>x</ETag></CompleteMultipartUploadResult>"
    } else {
        "<InitiateMultipartUploadResult><UploadId>u1</UploadId></InitiateMultipartUploadResult>"
    };
    (StatusCode::OK, text.to_owned())
}

async fn start(db: &PgPool) -> (Files, Database, Arc<Mutex<Vec<usize>>>) {
    let parts = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&parts);
    let server = Router::new().fallback(move |request: Request| async move {
        let (status, text) = answer(seen, request).await;
        (status, [("etag", "x")], text)
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, server).await });
    let registry = Registry::new(vec![Box::new(Shop)]).unwrap();
    let options = (*db.connect_options()).clone();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let storage = Storage::new("s3://test", Some(&endpoint)).unwrap();
    let files = Files::new(&registry, storage);
    (files, Database::new(options, &registry), parts)
}

/// Cloudflare R2 refuses other parts, and S3 refuses small ones.
#[sqlx::test]
async fn all_parts_but_the_last_have_the_same_size(db: PgPool) {
    let (files, database, parts) = start(&db).await;
    for (piece, count, expected) in [
        // Pieces that never end where a part ends.
        (700_001, 20, vec![PART, PART, 14_000_020 - 2 * PART]),
        // Pieces larger than a part.
        (7_000_000, 2, vec![PART, PART, 14_000_000 - 2 * PART]),
        // Exactly two parts, and no empty one.
        (PART, 2, vec![PART, PART]),
        (PART + 1, 1, vec![PART, 1]),
        // One part needs no upload in parts.
        (PART, 1, vec![]),
        (10, 1, vec![]),
    ] {
        parts.lock().unwrap().clear();
        let piece = Bytes::from(vec![1; piece]);
        let body = (0..count).map(|_| Ok::<_, String>(piece.clone()));
        let body = futures_util::stream::iter(body);
        let sent = files.send(&database, &TEST, &FILM, "a", None, body).await;
        sent.unwrap();
        assert_eq!(*parts.lock().unwrap(), expected);
    }
}

#[sqlx::test]
async fn an_upload_that_cannot_be_cancelled_is_tried_again_later(db: PgPool) {
    let (files, database, _) = start(&db).await;
    let file = database.begin_file(&TEST, &FILM, "a").await.unwrap();
    database.save_upload(file.id, "stuck").await.unwrap();
    let old = "UPDATE kernel.file SET unused_since = 'epoch'";
    sqlx::query(old).execute(&db).await.unwrap();
    assert!(files.clean(&database).await.is_err());
    let left = database.take_unused_files().await.unwrap();
    assert_eq!(left[0].upload.as_deref(), Some("stuck"));
    // The same file is removed when the storage does it.
    let other = "UPDATE kernel.file SET upload = 'u1'";
    sqlx::query(other).execute(&db).await.unwrap();
    assert_eq!(files.clean(&database).await.unwrap(), 1);
}
