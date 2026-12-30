# Store files

A module can accept files, such as photos and contracts. A file is sent first and gets an ID. Then a normal command uses
this ID. What nothing uses for a day is removed.

The first part is for developers, and the second for operators. The code is from `examples/hello/src/people.rs`.

## Accept files in a module

**1. Describe the kind** of file: its name, who may send it, its types and its largest size.

```rust
pub const PHOTO: FileKind = FileKind::new(
    "people.photo",
    &EDIT,
    &[FileType::Jpeg, FileType::Png, FileType::WebP],
    10 * MB,
);
```

**2. List it** in the module. This also adds the address `/v1/admin/people/files/photo`, where clients send files:

```rust
fn file_kinds(&self) -> Vec<Accept> {
    vec![Accept::public(PHOTO)]
}
```

**3. Use the file in a command,** and save its ID in your own table:

```rust
tx.use_file(&PHOTO, "photo", photo).await?;      // "photo" is the field, for the message to the caller
tx.release_file(&PHOTO, old_photo).await?;       // when the record no longer has the old one
```

A caller can only use files that they sent themselves. Each `use_file` needs one `release_file`.

**4. Give clients the address.** `use_file` returns it, and so does `read.database.files(&ids).await?`.

**A private file** needs a function that says who may read it. It is asked each time:

```rust
Accept::private(CONTRACT, may_read_contract)

async fn may_read_contract(read: Read<i64>) -> Result<bool, CommandError> {
    read.database.check(&read.caller, &VIEW).await?;
    Ok(true)
}
```

`read.input` is the ID of the file. A refusal looks like a file that does not exist.

### Try it

`$KEY` is an access key with the permissions `people.edit` and `people.view`, see [Control access](control-access.md).
The person must exist.

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/people/files/photo \
  -H "Authorization: Bearer $KEY" -H "File-Name: anna.jpg" --data-binary @anna.jpg
curl -X PUT http://127.0.0.1:4000/v1/admin/people/people/1/photo \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: photo-1" -H "Content-Type: application/json" \
  -d '{"photo": "1"}'
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/people/people
```

The last answer has the address of the photo. It works without a key.

### Rules

- The platform looks at the content of a file, not at its name. But a correct start does not mean that the rest is
  correct, so open an image before you trust it.
- `FileType::Any` also accepts web pages and programs. They can only be downloaded, and never run in the shop.
- The bytes at an address never change. For a new photo, send a new file.
- Do not use a public file for anything secret. Its address cannot be guessed, but it can be passed on.

## Choose where files are kept

A project whose modules accept files does not start without `ECOMMINUX_FILES`:

| | Folder | S3 |
|---|---|---|
| `ECOMMINUX_FILES` | `/var/lib/ecomminux/files` | `s3://bucket/folder` |
| `ECOMMINUX_FILES_ENDPOINT` | - | Only if it is not Amazon, such as `https://<account>.r2.cloudflarestorage.com` |
| `ECOMMINUX_FETCH_FROM` | Machines in your own network from which [products get their images](load-products.md#images). Usually empty | the same |
| `AWS_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | - | From your provider |
| Good for | One server | One or more servers |

- The folder must exist, and must be kept. In a container, mount a volume.
- In a folder, only the user of the shop and its group can read new files. So run `ecomminux files copy` as the user of the shop, and put a backup program that has
  another user into the group. Files from before this version keep their rights. To change them: `chmod -R o-rwx /var/lib/ecomminux/files`.
- Keep the bucket private. The shop gives out the files, also the public ones.
- Make backups of the files and of the database. Back up the database first, so that it knows no file that the other
  backup does not have.

## Look after the files

```bash
ecomminux files clean     # removes now what nothing has used for a day
ecomminux files check     # reads every file, and shows the missing and damaged ones
```

A worker does the same as `clean` [every night](run-at-a-fixed-time.md#what-the-platform-removes-every-night), if the project has the
module `schedule`. `clean` can be stopped at any moment. The next one continues.

## Move to another storage

```bash
ecomminux files copy --to s3://bucket/folder     # 1. while the shop runs
# 2. Change ECOMMINUX_FILES, and start the shop again.
ECOMMINUX_FILES=/var/lib/ecomminux/files \
  ecomminux files copy --to s3://bucket/folder   # 3. for the files that arrived in between
ecomminux files check                            # 4. with the new setting
```

- All addresses stay the same. Until step 3 is done, files that arrived after step 1 cannot be read.
- Do step 3 soon after step 1. If a clean-up comes between them, copies of removed files stay in the new storage. They need
  space, and do no harm.
- For S3 that is not Amazon's, add `--to-endpoint`. Both storages use the same `AWS_` variables. If they need different
  ones, copy to a folder first.
- If a copy to S3 is stopped in the middle of a large file, parts of it can stay there. Let your provider remove
  unfinished uploads after a few days.

## Test with S3

The tests run with a folder and with [RustFS](https://github.com/rustfs/rustfs), an open-source S3 server:

```bash
docker compose --profile s3 up --wait postgres s3
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
export ECOMMINUX_TEST_S3=http://127.0.0.1:59000
export AWS_ACCESS_KEY_ID=ecomminux AWS_SECRET_ACCESS_KEY=ecomminux-test AWS_REGION=us-east-1
curl -X PUT --aws-sigv4 "aws:amz:us-east-1:s3" --user ecomminux:ecomminux-test $ECOMMINUX_TEST_S3/test
cargo test -p ecomminux-files
```
