# Feature Specification: The log of the scheduled jobs is backed up

**Feature Branch**: `086-schedule-log-backup`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer asked for this work, and decided what happens to old files

**Map code**: F35. **Needs**: F32 (the log in files), F33 (logs of modules)

**Input**: The log of the scheduled jobs is backed up like the others. No log is ever lost.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The log of the scheduled jobs is in the backup (Priority: P1)

An operator has set a place for backups. When a month ends, the log of its scheduled jobs is copied there, too.

**Why this priority**: this log was in one file that grew for ever and was in no backup.

**Independent Test**: put a file of an old month into the folder, start a shop, and look into the backup.

**Acceptance Scenarios**:

1. **Given** a place for backups, **When** a month has ended, **Then** its file is copied, the copy is read back and compared, and only then may the file go, after the same days as the others.
2. **Given** no place for backups, **When** files get old, **Then** nothing is removed.
3. **Given** only the log of the scheduled jobs and no log of the shop in files, **When** a place for backups is set, **Then** it works, too.

### Edge Cases

- **The one file of an older version**: the program does not write to it, copy it or remove it. The guide says to copy it once by hand.
- **The server is lost during a month**: the lines of this month are lost in this log. The usual log has them too, and is backed up each day.
- **A very large month**: it has several files, and each full one is backed up at once.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The log of the scheduled jobs MUST have one file for each month, or more if it is large.
- **FR-002**: A finished file MUST be copied to the place for backups, and compared, before it may be removed here.
- **FR-003**: Nothing in the backup may be removed or replaced by the program.
- **FR-004**: The days and megabytes that files stay MUST be the same settings as for the other logs, and count for all together.
- **FR-005**: The place for backups MUST work without a log of the shop in files.
- **FR-006**: The program MUST NOT change or remove the one file of an older version.

FR-001 and FR-002 replace FR-010 of [spec 073](../073-scheduled-jobs/spec.md), which asked for one file from which nothing is removed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every line of a finished month is in the backup before its file is gone from the server.
- **SC-002**: An operator needs no new setting.
