# Feature Specification: Log file

**Feature Branch**: `079-log-file`

**Created**: 2026-12-29

**Status**: Done. Written without separate approval. The maintainer asked for this work

**Map code**: F32. **Needs**: F29 (logs and error reports), F14 (scheduled jobs)

**Input**: User description: "Regarding this 070-logs-and-error-report, where can I find this log file?" There is none, so: "yes, add the log file setting to the map". Later: "we should backup the log file rather than delete it."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Read the log in a file (Priority: P1)

An operator runs the shop on a server without a program that collects logs. They name a file, and find every line there, also those from before the last start.

**Why this priority**: without it, the log is lost if nobody keeps the error output.

**Independent Test**: start the shop with the setting, cause an error, and find it in the file.

**Acceptance Scenarios**:

1. **Given** the setting names a file, **When** the shop runs, fails and panics, **Then** the file has each of these lines, and the error output has them as before.
2. **Given** no setting, **When** the shop runs, **Then** nothing changes.
   **Given** a module of a developer that writes a line of its own, **When** it runs, **Then** the line is in the file with its fields, without any setting.
3. **Given** a folder where the program may not write, **When** it starts, **Then** it stops with a message that names the setting.

---

### User Story 2 - Old logs are backed up, not deleted (Priority: P1)

Each day has a file of its own, so a day is easy to find. The operator names a place for backups: a folder, such as another disk, or S3. Each finished file goes there, compressed. Only then may the server remove its own copy, so that the disk does not fill up.

**Why this priority**: a full disk stops the database, and with it the shop. But a log that is gone cannot explain anything any more.

**Independent Test**: write more than allowed, and find every line either on the server or in the backup.

**Acceptance Scenarios**:

1. **Given** a place for backups, **When** a file is finished, **Then** it is in the backup within a minute, also if it is not old yet.
2. **Given** files that are in the backup and older than 14 days, **When** the shop runs, **Then** they are removed from the server.
3. **Given** the backup does not work, **When** files are old, **Then** they stay on the server, and the log says so.
4. **Given** no place for backups, **When** files are old or too large together, **Then** nothing is deleted. If they are too large, the log warns once a day.

### Edge Cases

- **Several copies on one machine** use the same setting: they share the files, and no line is cut.
- **The disk is full, or somebody takes the permission away**: the shop goes on. The error output says so, and the file gets lines again when it works.
- **Somebody deletes or moves the file of today**: a new one begins within a second.
- **Several servers with one backup**: their files have different names there, and none replaces another.
- **Other files in the folder**, also with a similar name: never deleted.
- **The scheduled jobs have their own file**: it is never deleted, as the maintainer has decided.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An operator MUST be able to name a file for the log of the running shop. Without it, there is no file.
- **FR-002**: The file MUST have everything that the error output has, also lines that a developer writes in a module, in the chosen format, also panics and why the program stopped, and no codes for colours.
- **FR-003**: Each day (UTC, as the times in the log) MUST have its own file, with the date in the name.
- **FR-004**: An operator MUST be able to name a folder or an S3 storage for backups. Each finished file MUST be copied there, compressed. Nothing there is ever deleted or replaced by the program.
- **FR-005**: A file MUST be removed from the server only if its backup was read back and is the same, and it is older than 14 days or all files together are larger than 1,000 MB. The operator MUST be able to choose both numbers. Without a backup, nothing may be removed, and the log MUST warn when there is too much.
- **FR-006**: Nothing else in the folder may be deleted.
- **FR-007**: Several copies of the program on one machine MUST be able to share the files.
- **FR-008**: A problem with the file while the shop runs MUST NOT stop it or fail a request. The error output MUST say so.
- **FR-009**: Only the user of the program and their group may read the files, because a log can have private data.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Each line of the error output is in the file, too.
- **SC-002**: With 4 programs that write as fast as they can, every line is whole, and each one is on the server or in the backup.
- **SC-003**: Writing a line takes less than 20 microseconds on average.

## Assumptions

- Commands for operators, such as `add-owner`, write no file. People see their errors themselves.
- Mistakes in the settings stop the program before the log begins, so they are only in the error output.
- How long backups are kept is decided at the backup, for example with a rule of S3.
- The file of today is not in the backup before it is finished. So with the server, up to a day of the log can be lost.
