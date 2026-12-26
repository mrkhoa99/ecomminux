# Research: File storage

## 1. The order of the steps

**Decision**: save the row, send the bytes, then mark the row as sent. To remove: mark the row, remove the bytes, then
remove the row. The storage is never contacted while a transaction is open.

| The program stops | What is left | Who repairs it |
|---|---|---|
| After the row is saved | A row without bytes | Clean-up, after a day |
| While bytes are sent | A row, and a part of the bytes | Clean-up, after a day |
| Before the row is marked as sent | A row, and all bytes. The client got no ID | Clean-up, after a day |
| While a file is removed | A marked row that no command can use | The next clean-up |

An upload may take one hour at most. So the clean-up never meets one that still runs.

**Alternatives**: bytes first and then the row is shorter, but bytes without a row can be found only by listing the
whole storage. Bytes in PostgreSQL would be saved with the command, but they make the database and its backups many
times larger.

## 2. Uploads to S3 that stop halfway

S3 gets large files in parts, and keeps the parts of an upload that was never finished. They cost money, and a normal
list does not show them.

**Decision**: save the ID of the upload in the row, before the first part. The clean-up cancels it.

If the program stops between the start of the upload and the save of its ID, an upload without any part is left. It has no
bytes, so it costs nothing.

**Tried** with RustFS 1.1.0: a second process can cancel an upload with only the saved ID, and later parts are refused.

## 3. The library for S3

**Decision**: `object_store` 0.14.2 (Apache-2.0 or MIT), only for S3. Version 0.14.3 needs Rust 1.95. It signs requests, tries again, and has the
low-level functions for parts that section 2 needs. It is used with `ring` for encryption, which the project already
has. This adds about 30 crates.

- **`aws-sdk-s3`**: from Amazon, but larger, and made for Amazon first.
- **`rusty-s3`**: only makes signed addresses. We would write the sending, the repeats and the errors ourselves.
- **`object_store` for the folder too**: its half-written files have names that we cannot know after a crash. Our own
  code for a folder is short: write to `<name>.part`, save it to the disk, then rename it.

`rustls` marks `ring` as deprecated, because it has no post-quantum encryption. The connection to PostgreSQL uses
`ring` too, so both should change together, in a change of its own.

**Tried**: HTTPS works with `ring`. When the storage cannot be reached, the default waits 4.6 seconds, so we set
shorter limits. The message did not contain the password.

## 4. Memory

**Decision**: bytes go through the program as they arrive. For S3, one part of 5 MB is collected for each upload and
sent before the next. 5 MB is the smallest part that S3 allows, and 1 GB needs 200 of the 10,000 allowed parts. All parts
except the last have the same size, because Cloudflare R2 needs that.

The memory of one part is used again for the next. The first version took new memory for each part, and needed 490 MB
for 20 uploads.

**Measured** with the finished code: 20 uploads of 100 MB at the same time, on one computer (Mac, optimised build). The
goal is less than 200 MB more, and less than twice the usual time for other requests. The other request reads the audit
record.

| Storage | Speed of each upload | More memory | Usual time | Time during uploads | Slowest 5%, before and during |
|---|---|---|---|---|---|
| Folder | 15 MB/s | 13 MB | 5.7 ms | 4.0 ms | 9.9 and 8.8 ms |
| Folder | no limit | 46 MB | 5.9 ms | 6.1 ms | 9.4 and 22 ms |
| RustFS | 15 MB/s | 127 MB | 6.1 ms | 3.4 ms | 9.6 and 14 ms |
| RustFS | no limit | 142 MB | 6.0 ms | 4.4 ms | 9.8 and 34 ms |

The typical time meets the goal. Without a limit, the slowest 5% take longer, because the sender, the storage and the
database share this computer with the program.

An early trial showed 63 MB for RustFS. That number was too low, because the trial stopped measuring too early.

## 5. Which type is it?

**Decision**: a short list of types that modules can accept, each with its first bytes: JPEG, PNG, GIF, WebP, AVIF, PDF,
MP3, MP4 and ZIP. A kind can also accept `Any`. A file without a known type is `application/octet-stream`.

This is about 40 lines, so a library is not needed. The first bytes show what a file claims to be, not that it is
complete. C6 opens the images, and finds damaged ones.

SVG images and web pages have no safe type, so they are always `application/octet-stream`.

## 6. Files that could run code

A file can be a correct image and contain a web page at the same time. So the type alone is not enough.

**Decision**: every file has these headers:

- `X-Content-Type-Options: nosniff`: the browser must not guess another type.
- `Content-Security-Policy: default-src 'none'; sandbox`: even a page that is shown cannot run code.
- `Content-Disposition`: only images, MP3 and MP4 are shown. Everything else is downloaded, also PDF.

## 7. Addresses

**Decision**: `/files/<32 random characters>` for public and private files. The text has 128 random bits, so nobody can
guess it. It does not contain the storage, so an address stays the same after a move.

A public file can be kept by browsers for a year, because its bytes never change. A private one gets `no-store`, and its
module is asked each time. Parts of a file can be read (`Range`), because Safari needs it to play sound and film.

## 8. How a file is sent

**Decision**: the body of the request is the file, and its name is in the header `File-Name`. This is one line in a
browser and in `curl`.

A form (`multipart/form-data`) adds a second format around the bytes. An address for sending directly to S3 would need a
different way for a folder, and checks after the upload.

A retry key is refused, because recognising a repeat means reading the whole file again. A repeat makes a second file,
which the clean-up removes.

## 9. Uses are counted

**Decision**: `tx.use_file` adds one use and `tx.release_file` takes one away, in the transaction of the command. Both
lock the row. The clean-up marks only rows without uses, and skips locked ones. So one of the two always comes first, and
a command that comes second is refused.

## 10. The setting has no default

**Decision**: a project whose modules have kinds of files does not start without `ECOMMINUX_FILES`. The message shows an
example.

A default folder would be easier on the first day. But in a container, it disappears with the next version, and all
images of the shop with it.

The core modules have no kinds yet, so nothing changes for a shop until C6.

## 11. Moving to another storage

**Decision**: `ecomminux files copy --to <storage>` copies what the other storage does not have yet, and compares the
fingerprint (SHA-256) of each file. The operator copies, changes the setting, starts again, and copies once more for the
files that arrived in between. For these few files, an address can fail for a short time.

Reading from both storages during the move would close this gap, but every read of a missing file would be slower. It can
be added later without a change for modules.

## 12. The S3 server for tests

**Decision**: RustFS (Apache-2.0) with a fixed version, in Docker. The image of MinIO on Docker Hub could not be
downloaded on 2026-12-26. Tests of the folder need no extra server. Tests of S3 need `ECOMMINUX_TEST_S3`, and CI sets it.
Without it, they fail with a message, so nobody believes that they ran.

## 13. Results

- **SC-001**: a public kind needs 12 lines in the module: 6 to describe it, 3 to list it, and one each to use it, to
  release it and to give out its address. A private kind needs 5 more.
- **SC-002**: with a folder, 1,000 files and 50 kills. With RustFS, 1,000 files and 55 kills. All 600 used files were
  complete, and after one clean-up nothing else was left.
- **SC-004**: see section 4.
- **SC-005**: 50 files, of which 10 are refused by all kinds of the test. The headers are checked for each of the others.
  In Chrome, a GIF that is also a script, a web page named `.png`, an SVG image and a JPEG with a web page inside were
  opened in frames, as scripts and as objects. None ran, and a normal page in the same test did.
