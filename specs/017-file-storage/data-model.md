# Data Model: File storage

## Table `kernel.file`

| Column | Type | Rules |
|---|---|---|
| `id` | bigint | Generated. A module keeps it in its own table |
| `key` | text | 32 random characters, unique. The address, and the name in the storage |
| `kind` | text | `<module>.<name>`, such as `people.photo` |
| `sender` | text | The caller who sent it |
| `name` | text | For people only. 1 to 255 characters, without control characters |
| `state` | text | `sending`, `sent` or `removing` |
| `upload` | text, optional | The ID of an unfinished upload to S3 |
| `type` | text, optional | Such as `image/png`. Always set when `sent` |
| `size` | bigint, optional | 1 to 1,073,741,824 bytes. Always set when `sent` |
| `fingerprint` | bytea, optional | SHA-256. Always set when `sent` |
| `uses` | integer | 0 or more. More than 0 only when `sent` |
| `was_used` | boolean | A public file can be read only if this is true |
| `unused_since` | timestamptz, optional | Empty exactly when `uses` is more than 0 |

An index on `unused_since`, only for rows that have it, for the clean-up.

A module does not make a foreign key to this table, because it belongs to the framework.

## States

```text
             all bytes are saved            no use for a day
  sending ------------------------> sent ----------------------> removing --> (gone)
     |                                                               ^
     +---------------------- not finished for a day -----------------+
```

- `sent` is the only state in which a command can use a file, and in which it can be read.
- There is no way back from `removing`.

## Types in Rust

| Type | Purpose |
|---|---|
| `FileKind` | What a module accepts: name, types, largest size and permission |
| `Accept` | A kind in the list of the module, public or private |
| `FileType` | One type that the platform recognises, or `Any` |
| `File` | ID, address, name, type and size, for the answers of a module |
| `Storage` | A folder or S3. Only the crate `files` knows the difference |

## Rules, checked at the start

- The name of a kind is `<module>.<name>`, with the same letters as a permission, and is listed once.
- The largest size is 1 byte to 1 GB. There is at least one type.
- The permission is one that the project has.
- If there is any kind, the storage is set, and a small test file can be written, read and removed.

The first three stop the start with code 2, before any storage changes.
