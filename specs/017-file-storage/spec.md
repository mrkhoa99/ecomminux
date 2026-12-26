# Feature Specification: File storage

**Feature Branch**: `017-file-storage`

**Created**: 2026-12-26

**Status**: Approved

**Map code**: F17. **Needs**: F3 (commands)

**Input**: User description: "A module saves and serves files, on disk or in cloud storage."

## User Scenarios & Testing *(mandatory)*

A shop needs files: images of products (C6), manuals and music that buyers download (C8), and later invoices. Today, the
platform can only save text and numbers.

With this spec, a module can accept files and give them out again. Each module says which files it accepts, and who may
send and read them. A small shop keeps the files in a folder on its server. A large one keeps them in cloud storage. The
modules do not notice the difference.

There are two kinds of files:

- A **public** file, such as a product image. Anybody with its address can read it, and browsers can keep a copy.
- A **private** file, such as an invoice or a bought song. The platform asks its module each time whether the caller may read it.

**Sending a file and using it are two steps.** First, the file is sent and gets an ID. Then a normal command uses this
ID, for example to add the image to a product. So a slow upload never blocks a change in the shop. A file that nothing
uses is removed after a day.

The users of this spec are module developers, the clients that send and show files, and operators.

### User Story 1 - Send a file and show it (Priority: P1)

A staff member sends a photo and uses it in a record of a module. Shoppers see it.

**Why this priority**: product images (C6) need exactly this.

**Independent Test**: a sample module accepts images. Send one, use it, and read it without signing in.

**Acceptance Scenarios**:

1. **Given** a module that accepts images up to 10 MB, **When** a caller with its permission sends a photo, **Then** they get the ID, type and size of the file, and after a command has used it, anybody can read exactly the same bytes at its address.
2. **Given** the same module, **When** somebody sends a file that is too large, empty, or a program that is named `photo.jpg`, **Then** it is refused with the reason, and nothing is kept.
3. **Given** a sent file, **When** the command that uses it fails, **Then** nothing in the shop has changed, and the same file can be used in the next try.
4. **Given** a file that no command has used, **When** a day has passed and the clean-up runs, **Then** the file is gone, and used files are still there.

---

### User Story 2 - Keep a file private (Priority: P1)

A module saves an invoice. Only the staff members that the module allows can read it.

**Why this priority**: a private file at a public address would be a data leak. This must be right before any module saves one.

**Independent Test**: a sample module has private files. Read one as a caller who may, as one who may not, and without a caller.

**Acceptance Scenarios**:

1. **Given** a private file, **When** a caller whom its module allows asks for it, **Then** they get it, and no browser or network in between may keep a copy for others.
2. **Given** the same file, **When** somebody else asks for it, **Then** they get the same answer as for a file that does not exist.
3. **Given** a caller who loses the permission, **When** they ask for the file again, **Then** they no longer get it.

---

### User Story 3 - Choose where files are kept (Priority: P2)

A shop grows from one server to three. The operator moves its files from the folder to cloud storage.

**Why this priority**: the first two stories work with a folder. But a shop with several servers cannot use a folder on one of them.

**Independent Test**: run the tests of the first two stories with both kinds of storage, then move files from one to the other.

**Acceptance Scenarios**:

1. **Given** a project, **When** the operator sets a folder or a cloud storage, **Then** the same modules work with both, without a change.
2. **Given** a storage that cannot be reached or written to, **When** the program starts, **Then** it stops, and the message says what is wrong without showing a password.
3. **Given** files in a folder, **When** the operator copies them to a cloud storage and changes the setting, **Then** every file has the same address and the same bytes as before.
4. **Given** a storage in which a file is missing or damaged, **When** the operator checks it, **Then** the answer names this file and the module that it belongs to.

### Edge Cases

- The connection breaks during an upload: nothing can be used, and the clean-up removes what is left.
- The program crashes between saving the file and saving its record: the same. A record never points to a file that was not saved completely.
- A command uses a file at the same moment as the clean-up removes it: either the command succeeds and the file stays, or the command is refused.
- A command uses a file of another module, or one that somebody else has sent: this is refused.
- The last use of a file is removed: the file is removed by a clean-up after a day, so that a page that is still open can show it.
- A file is replaced: the new one gets a new ID and address. The bytes at one address never change, so browsers can keep them.
- A file could run code in a browser, such as a web page or an SVG image: it is never shown as part of the shop. It can only be downloaded.
- The name of a file has strange characters or a path such as `../`: it is only shown to people and never used as a place in the storage.
- The storage fails while the shop runs: other requests work as before. Those for files say that they can be tried again.
- The database is restored from an older backup: the check shows which files are missing.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to declare kinds of files. Each kind says which types it accepts, the largest size, whether files are public or private, and which permission is needed to send one.
- **FR-002**: The platform MUST find out the type of a file from its content, and not from its name or from what the caller says. A file that its kind does not accept MUST be refused, and nothing of it kept.
- **FR-003**: Sending a file MUST be separate from using it, and no change in the shop may wait for it. A command MUST be able to use a file only if it was sent completely, for a kind of its own module, and by the same caller.
- **FR-004**: Using a file, and ending its use, MUST be saved together with the rest of the command, or not at all.
- **FR-005**: Files that nothing uses for a day MUST be removed by a clean-up, which an operator can run at any time. A used file MUST never be removed, whatever callers do at the same moment.
- **FR-006**: A used public file MUST have an address that anybody can read and nobody can guess. The bytes at one address MUST never change.
- **FR-007**: For a private file, the platform MUST ask its module each time, before it gives anything out. A refusal MUST look the same as a file that does not exist.
- **FR-008**: A file MUST NOT be able to run code in the pages of the shop. Its name MUST NOT decide where it is saved.
- **FR-009**: An operator MUST be able to choose a folder or a cloud storage in the settings of the program, and modules MUST NOT depend on this choice. A storage that does not work MUST stop the start.
- **FR-010**: An operator MUST be able to copy all files to another storage while the shop runs, and to check that every file is there and undamaged.

### Key Entities

- **File**: bytes that never change, with an ID, a type, a size and a name for people.
- **Kind of file**: what a module accepts, such as "product image", and its rules.
- **Storage**: where the bytes are: a folder or a cloud storage.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A developer who follows the guide adds a kind of file to a module with less than 30 lines of code.
- **SC-002**: While 10 callers send, use and give up 1,000 files, clean-ups run and the program is killed at random. At the end, every used file is complete, and after the next clean-up nothing else is left.
- **SC-003**: All tests of the first two stories pass with a folder and with a cloud storage.
- **SC-004**: While 20 callers send files of 100 MB each, the program needs less than 200 MB of additional memory, and other requests take less than twice their usual time.
- **SC-005**: None of 50 harmful files, such as a web page that is named `photo.png`, can run code in a page of the shop.

## Assumptions

- "Cloud storage" means every service that understands the S3 rules, such as Amazon S3, Cloudflare R2 or MinIO. One set of rules covers almost all providers.
- A folder is enough for one server. Several servers need a shared folder or a cloud storage.
- Files are sent through the platform, and not directly to the cloud storage. This is simpler and keeps all checks in one place. Direct uploads can be added if a shop needs very large files.
- The largest size that a kind can allow is 1 GB.
- Making images smaller or changing their format is not included. C6 decides what product images need.
- The platform does not search files for viruses.
- Until scheduled jobs exist (F14), the operator runs the clean-up, for example once a day.
- Backups of the files are the operator's work, as for the database.
- The framework has no files of its own. This spec is tested with a sample module, and product media (C6) is the first real user.
