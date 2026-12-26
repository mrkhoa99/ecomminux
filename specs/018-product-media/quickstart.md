# Quickstart: Product media

You need Docker and Rust 1.94 or newer. Start PostgreSQL and the S3 server as in
[Test with S3](../../docs/guides/store-files.md#test-with-s3).

1. **Images, links and texts**: `cargo test -p catalog --test image`. Expected: all pass, with one test for each edge case.
2. **Width and height**: `cargo test -p ecomminux-files image`. Expected: real images of each type have the same size as in Chrome.
3. **At the same time**: `cargo test -p catalog --test race`. Expected: no link to a value that is gone, and no change is lost.
4. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app sends photos, adds them with one request, and reads them for each variant.
5. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is the same, and has no images.

What clients send is in [contracts/http.md](./contracts/http.md).
