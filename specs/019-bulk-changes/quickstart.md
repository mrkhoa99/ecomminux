# Quickstart: Bulk changes

You need Docker and Rust 1.94 or newer. Start PostgreSQL and the S3 server as in
[Test with S3](../../docs/guides/store-files.md#test-with-s3).

1. **Load a file and load it again**: `cargo test -p catalog --test load`. Expected: all pass, with one test for each edge case.
2. **Lines and clients**: `cargo test -p ecomminux-http --test load`. Expected: long, broken and slow input, and clients that do not read, never stop the server.
3. **At the same time**: `cargo test -p catalog --test race`. Expected: no key and no SKU has two products, and no edit of staff is lost.
4. **Killed at a random point**: `cargo test -p start-tests`. Expected: the shop is the same as after one load.
5. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is the same, and can get a key.

What clients send is in [contracts/http.md](./contracts/http.md).
