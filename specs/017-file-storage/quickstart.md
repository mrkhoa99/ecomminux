# Quickstart: File storage

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p ecomminux-kernel --test file`. Expected: a command and a clean-up at the same moment never lose a used file.
2. **A folder**: `cargo test -p ecomminux-files folder`. Expected: all pass, also when the program is killed.
3. **S3**: start RustFS and set `ECOMMINUX_TEST_S3`, as in the [guide](../../docs/guides/store-files.md), then `cargo test -p ecomminux-files s3`. Expected: the same tests pass.
4. **By hand**: start the sample project with `ECOMMINUX_FILES=/tmp/hello-files`, send a photo with the command in [contracts/http.md](./contracts/http.md), and use it for a person. Expected: a browser shows it at its address without a key.

The names are in [contracts/files.md](./contracts/files.md).
