//! Which requests of a shop with all modules need no permission.

mod all_modules;

use std::collections::BTreeSet;

use all_modules::shop;
use ecomminux_http::Api;
use ecomminux_kernel::access::Access;

/// If this fails, look twice: a request in the file is open to everybody on the internet.
#[test]
fn the_public_requests_are_known() {
    let api = Api::new(&shop()).unwrap();
    let mut public = BTreeSet::new();
    for (method, address, access) in api.requests() {
        let method = format!("{method:?}").to_uppercase();
        let is_admin = address.starts_with("/v1/admin/");
        // A public one below it, such as the sign-in of staff, is in the file too.
        assert!(is_admin || access == Access::Public, "{method} {address}");
        if access == Access::Public {
            public.insert(format!("{method} {address}"));
        }
    }
    let known = include_str!("../public_requests.txt");
    let known: BTreeSet<_> = known.lines().map(str::to_owned).collect();
    let new: Vec<_> = public.difference(&known).collect();
    let gone: Vec<_> = known.difference(&public).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "public, but not in tests/start/public_requests.txt: {new:#?}\nin the file, but not public: {gone:#?}"
    );
}
