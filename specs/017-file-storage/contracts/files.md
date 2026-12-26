# Contract: File storage, for modules and operators

The names are final when this spec is done.

## A module lists its kinds

```rust
pub const PHOTO: FileKind = FileKind::new(
    "people.photo", &EDIT, &[FileType::Jpeg, FileType::Png, FileType::WebP], 10 * MB);
pub const CONTRACT: FileKind = FileKind::new("people.contract", &EDIT, &[FileType::Pdf], 20 * MB);

// in `impl Module`
fn file_kinds(&self) -> Vec<Accept> {
    vec![Accept::public(PHOTO), Accept::private(CONTRACT, may_read)]
}

async fn may_read(read: Read<i64>) -> Result<bool, CommandError> { /* ask your own tables */ }
```

`may_read` runs each time, before anything is given out. `false` looks like a file that does not exist, and so does the
error of `database.check`.

## A command uses a file

```rust
let photo = tx.use_file(&PHOTO, "photo", self.photo).await?;   // `File`
tx.release_file(&PHOTO, old_photo).await?;
```

- `use_file` refuses with the problem `not_found` at the field `photo`: an unknown file, one of another kind or caller,
  one that is not sent completely, and one that is being removed.
- Each `use_file` needs one `release_file` when the record no longer has the file.
- To show files, a read calls `database.files(&ids)`, which gives the address, name, type and size.

## Settings

| Variable | Meaning |
|---|---|
| `ECOMMINUX_FILES` | A folder such as `/var/lib/ecomminux/files`, or `s3://bucket/folder` |
| `ECOMMINUX_FILES_ENDPOINT` | Only for S3 that is not Amazon's, such as `https://<account>.r2.cloudflarestorage.com` |
| `AWS_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | The usual names for S3 |

The password is only read from the environment, because other users can see flags.

## Commands for operators

| Command | What it does |
|---|---|
| `ecomminux files clean` | Removes what nothing has used for a day. Can run at any time, also twice at once |
| `ecomminux files check` | Reads every file, and prints the missing and damaged ones with their kind. Code 1 if there are any |
| `ecomminux files copy --to <storage>` | Copies all files that the other storage does not have. Can be repeated. `--to-endpoint` is for S3 that is not Amazon's |
