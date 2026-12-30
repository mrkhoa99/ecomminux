# Feature Specification: Own log files of modules

**Feature Branch**: `080-own-log-files`

**Created**: 2026-12-30

**Status**: Done. Written without separate approval. The maintainer asked for this work

**Map code**: F33. **Needs**: F32 (log file)

**Input**: User description: "We also need to create a new framework to allow the developer to add a new custom log file during runtime."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A log file of my own (Priority: P1)

A developer writes a module that loads price lists. They open a log with a name in the code and write lines to it. The lines are in a file of their own, so nobody must search for them between thousands of others.

**Why this priority**: it is what the maintainer asked for.

**Independent Test**: a module writes to its log, and the line is in its file and in no other one.

**Acceptance Scenarios**:

1. **Given** a running shop, **When** a module writes to a log with a name that was never used, **Then** the file is there, without a setting and without a new start.
2. **Given** a name that is only known now, such as one for each supplier, **When** the module uses it, **Then** each one has its own file.
3. **Given** a warning or an error in such a log, **When** it is written, **Then** it is also in the usual log, and is reported like others.

---

### User Story 2 - The operator has no extra work (Priority: P2)

The operator sets up the log file and its backup once. The logs of modules follow the same rules by themselves.

**Why this priority**: otherwise a module could fill the disk of an operator who does not even know the file.

**Independent Test**: an old file of a module is in the backup, and then gone from the server.

**Acceptance Scenarios**:

1. **Given** a place for backups, **When** a file of a module is finished, **Then** it is backed up and removed like the others, also if no module uses this name any more.
2. **Given** no log file is set up, **When** a module writes to its log, **Then** the lines are in the usual log, with the name.

### Edge Cases

- **A name with a path in it**, such as `../../etc/x`: refused. The module gets an error, and no file.
- **Thousands of names by mistake**, such as one for each order: after 1,000 names, the lines of new ones are in the usual log, which says so once.
- **The same name in two modules**: they share the file. The guide says that names should begin with the module.
- **The name of the shop log**: no conflict, because the files are in a folder of their own.
- **`RUST_LOG` is quiet**: the own files still get their lines, as the one of the scheduled jobs.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Code in a module MUST be able to open a log by name at any time, also with a name that is made while the shop runs. No setting, registration or new start is needed.
- **FR-002**: With a log file for the shop, each name MUST have its own file for each month, in the format of the log. A large month has more.
- **FR-003**: Lines MUST have a level, fields, the time, and the request or job that they belong to.
- **FR-004**: Warnings and errors MUST be in the usual log too, and be reported. Other lines MUST be only in the own file.
- **FR-005**: Without a log file for the shop, and in commands for operators, all lines MUST be in the usual log.
- **FR-006**: A name MUST have only small letters, digits, `_` and `-`, begin with a letter or digit, and have at most 64 characters. Everything else MUST be refused.
- **FR-007**: The backup, the days and the size MUST count for all files together. A month is as old as its last day.
- **FR-008**: One copy of the program MUST NOT open more than 1,000 names, and not keep more than 100 files open.
- **FR-009**: A problem with a file MUST NOT stop the shop or fail the code that writes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A developer needs two lines of code for the first line in an own file.
- **SC-002**: With 500 names and 8 threads, each line is whole and in the file of its name.
- **SC-003**: A line takes less than 20 microseconds on average, with 50 names in turns.

## Assumptions

- The file of this month is not in the backup before the month ends or the file is full. So with the server, up to a month of these lines can be lost, but no warning or error of more than a day.
- Names are not secret, because they are names of files. The guide says not to use names of people or email addresses.
- Lines below `info` are not in the own files. `RUST_LOG` can show them in the usual log.
- Lines of a scheduled job are in the file of the scheduled jobs too, because that one has every line of them.
- There is no page to read the files. An operator reads them on the server.
