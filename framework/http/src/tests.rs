#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::file::{FileType, MB};
use schemars::JsonSchema;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;

#[derive(Deserialize, JsonSchema)]
struct Nothing;

fn endpoint(address: &'static str, answer: &'static str) -> Endpoint {
    let read = move |_: Read<Nothing>| async move { Ok::<_, CommandError>(answer) };
    Endpoint::read(address, "Is only for tests", Access::Public, read)
}

fn check(endpoints: Vec<(&'static str, Endpoint)>, newest: u16) -> Result<(), ApiError> {
    Api::with_version(endpoints, vec![], newest).map(drop)
}

#[test]
fn a_wrong_address_is_refused() {
    for address in [
        "", "/", "a", "/a/", "//a", "/A", "/a b", "/a?b", "/{}", "/{a", "/a}", "/x{a}", "/{*a}",
        "/{a}/{a}", "/../a", "/é",
    ] {
        let expected = ApiError::InvalidAddress {
            module: "shop",
            address,
        };
        assert_eq!(
            check(vec![("shop", endpoint(address, ""))], 1),
            Err(expected)
        );
    }
    for address in ["/a", "/a-b/{c_d}/2", "/{a}/{b}"] {
        assert_eq!(check(vec![("shop", endpoint(address, ""))], 1), Ok(()));
    }
}

#[test]
fn two_endpoints_cannot_share_an_address() {
    let two = |a, b| vec![("shop", endpoint(a, "")), ("shop", endpoint(b, ""))];
    let duplicate = |address: &str| {
        Err(ApiError::Duplicate {
            method: Method::Get,
            address: address.to_owned(),
        })
    };
    assert_eq!(check(two("/a", "/a"), 1), duplicate("/v1/shop/a"));
    assert_eq!(
        check(two("/{id}", "/{name}"), 1),
        duplicate("/v1/shop/{name}")
    );
    assert_eq!(check(two("/{id}", "/a"), 1), Ok(()));
    let modules = vec![("shop", endpoint("/a", "")), ("club", endpoint("/a", ""))];
    assert_eq!(check(modules, 1), Ok(()));
    let old = endpoint("/a", "").until(1, "2027-06-01");
    let both = vec![("shop", old.clone()), ("shop", endpoint("/a", "").since(2))];
    assert_eq!(check(both, 2), Ok(()));
    let overlap = vec![("shop", old), ("shop", endpoint("/a", ""))];
    assert_eq!(check(overlap, 2), duplicate("/v1/shop/a"));
}

#[test]
fn wrong_versions_are_refused() {
    let new = || endpoint("/a", "");
    for wrong in [
        new().since(0),
        new().since(3),
        new().until(2, "2027-06-01"),
        new().until(0, "2027-06-01"),
        new().since(2).until(1, "2027-06-01"),
        new().until(1, "June"),
        new().until(1, "2027-13-01"),
    ] {
        let result = check(vec![("shop", wrong)], 2);
        assert!(matches!(result, Err(ApiError::InvalidVersion { .. })));
    }
}

#[tokio::test]
async fn an_old_version_keeps_working_and_says_so() {
    let endpoints = vec![
        ("shop", endpoint("/a/{id}", "old").until(1, "2027-06-01")),
        ("shop", endpoint("/a/{number}", "new").since(2)),
        ("shop", endpoint("/same", "same")),
        ("shop", endpoint("/gone", "gone").until(1, "2027-06-01")),
    ];
    // The field of the address is unknown to `Nothing`, so these two answer with an error. The
    // headers must be there too.
    let api = Api::with_version(endpoints, vec![], 2).unwrap();
    // Never used, because these reads need no database.
    let options = "postgres://127.0.0.1:1/none".parse().unwrap();
    let router = api.router(Database::new(options, &Registry::new(vec![]).unwrap()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await });
    let get = async |address: &str| {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let text = format!("GET {address} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        stream.write_all(text.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    };
    let notice = "deprecation: @1811808000\r\n";
    let old = get("/v1/shop/a/7").await;
    assert!(old.starts_with("HTTP/1.1 422"), "{old}");
    assert!(old.contains(notice), "{old}");
    let link = "link: </v2/shop/a/7>; rel=\"successor-version\"\r\n";
    assert!(old.contains(link), "{old}");
    let gone = get("/v1/shop/gone").await;
    assert!(gone.starts_with("HTTP/1.1 200") && gone.ends_with("\"gone\""));
    assert!(gone.contains(notice) && !gone.contains("link:"), "{gone}");
    assert!(get("/v2/shop/gone").await.starts_with("HTTP/1.1 404"));
    for address in ["/v1/shop/same", "/v2/shop/same"] {
        let same = get(address).await;
        assert!(same.starts_with("HTTP/1.1 200") && same.ends_with("\"same\""));
        assert!(!same.contains("deprecation"));
    }
    assert!(!get("/v2/shop/a/7").await.contains("deprecation"));
    assert!(get("/v3/shop/same").await.starts_with("HTTP/1.1 404"));
}

const VIEW: Permission = Permission::new("shop.view", "See everything");
const PHOTO: FileKind = FileKind::new("shop.photo", &VIEW, &[FileType::Any], MB);

#[test]
fn the_permission_decides_about_the_address() {
    let staff = |address| {
        let read = |_: Read<Nothing>| async { Ok::<_, CommandError>(1) };
        Endpoint::read(address, "Is only for tests", Access::Needs(&VIEW), read)
    };
    // The same words for both groups are two addresses.
    let both = vec![
        ("shop", staff("/a")),
        ("shop", endpoint("/a", "")),
        // A module cannot get there by itself.
        ("shop", endpoint("/admin/b", "")),
        ("shop", staff("/c").until(1, "2027-06-01")),
    ];
    let api = Api::with_version(both, vec![PHOTO], 2).unwrap();
    let found = api.requests().into_iter();
    let mut found: Vec<_> = found
        .map(|(_, address, access)| (address, access))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let (needs, public) = (Access::Needs(&VIEW), Access::Public);
    let expected = [
        ("/v1/admin/shop/a", needs),
        ("/v1/admin/shop/c", needs),
        ("/v1/admin/shop/files/photo", needs),
        ("/v1/kernel/visitors", public),
        ("/v1/shop/a", public),
        ("/v1/shop/admin/b", public),
        ("/v2/admin/shop/a", needs),
        ("/v2/admin/shop/files/photo", needs),
        ("/v2/kernel/description", public),
        ("/v2/kernel/visitors", public),
        ("/v2/shop/a", public),
        ("/v2/shop/admin/b", public),
    ];
    let expected = expected.map(|(address, access)| (address.to_owned(), access));
    assert_eq!(found, expected);
}
