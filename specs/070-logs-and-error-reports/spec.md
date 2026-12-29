# Feature Specification: Logs and error reports

**Feature Branch**: `070-logs-and-error-reports`

**Created**: 2026-12-29

**Status**: Written without separate approval. The maintainer asked for this work

**Map code**: F29. **Needs**: F9 (HTTP API rules)

**Input**: User description: "do we have the log engine to log the exception errors, warning?", and then "continue with the logging spec"

## User Scenarios & Testing *(mandatory)*

The program writes a log for people. Nobody hears of an error unless they read it.

### User Story 1 - Hear of an error (Priority: P1)

A merchant connects a service that collects errors. When something goes wrong in the shop, the service has it within seconds.

**Why this priority**: an error that nobody sees is not repaired.

**Independent Test**: a project whose module writes reports to a file, and requests that fail in different ways.

**Acceptance Scenarios**:

1. **Given** a module that sends reports, **When** a command has an internal error, **Then** the module gets one report with the command, the cause and the ID of the request.
2. **Given** the same error 1,000 times in a minute, **When** the reports are sent, **Then** there are at most a few, and their counts add up to 1,000.
3. **Given** a service that does not answer, **When** errors happen, **Then** requests are as fast as before, and the counts are sent later.
4. **Given** a panic, **When** it ends a request or a job, **Then** there is a report with its place in the code.

---

### User Story 2 - No private data leaves (Priority: P1)

A report goes to another company, so it has less than the log.

**Why this priority**: a leak cannot be taken back.

**Independent Test**: errors and warnings with private texts in every possible part.

**Acceptance Scenarios**:

1. **Given** a line of the log with a text that is not on the list of allowed names, **When** it is reported, **Then** the text is left out.
2. **Given** a warning of a library from outside, **When** it is reported, **Then** only its level and the name of the library are sent.
3. **Given** a panic whose text has the name of a customer, **When** it is reported, **Then** the text is only in the log.

---

### User Story 3 - A log for machines (Priority: P2)

An operator collects the logs of many copies, and chooses JSON.

**Why this priority**: searching plain text works for one copy, but not for ten.

**Independent Test**: start a real program with JSON, and read every line that it writes.

**Acceptance Scenarios**:

1. **Given** the setting for JSON, **When** the program runs, fails and panics, **Then** each line is one JSON object with time, level, message and fields.
2. **Given** no setting, **When** the program runs, **Then** the log looks as before.
3. **Given** a wrong value, **When** the program starts, **Then** it stops with a message that names the allowed values.

### Edge Cases

- The module that sends reports logs an error itself: the log has it, but it is not reported, because that could go on for ever.
- More different errors than fit in memory: the rest is counted, and the log says how many.
- The program stops: what is waiting is sent first, for 3 seconds at most.
- The log is switched off with `RUST_LOG=off`: errors are still reported.
- A person at the command line makes a mistake: they see it, so it is not reported.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An operator MUST be able to choose text or JSON for the log of every command. Text is the default.
- **FR-002**: With JSON, everything that the running program writes to its log, also a panic, MUST be one JSON object for each line.
- **FR-003**: A module MUST be able to receive each error and warning of the program `run`. A project has one such module at most.
- **FR-004**: A report MUST have the level, where it comes from, how often and when it happened, and the ID of the request if there is one.
- **FR-005**: The same error MUST be sent at most once a minute, with its count.
- **FR-006**: A request MUST NOT wait for a report, and the memory for reports MUST have a limit.
- **FR-007**: After a failure, reports MUST be tried again. What is lost MUST be counted in the log.
- **FR-008**: Texts MUST be left out, unless their name is on a list in the framework. Texts of libraries from outside MUST always be left out.
- **FR-009**: The module that sends reports MUST NOT be able to cause reports.

### Key Entities

- **Report**: an error or a warning, with its count.
- **Reporter**: the module that sends reports to another service.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An error is with the reporter within 5 seconds, if it was not sent in the last minute.
- **SC-002**: With 100,000 errors and a reporter that never answers, no caller waits longer than 100 milliseconds for one line, and the memory does not grow with their number.
- **SC-003**: In a test with private texts in every part of a line, no report has one of them.
- **SC-004**: Every line of a program that starts, answers, panics and stops can be read as JSON.

## Assumptions

- A module for a certain service, such as Sentry, is its own spec. This one has the contract and a sample.
- Keeping log files, deleting old ones and searching them belong to the server or to Docker.
- Numbers for charts, such as requests per second, are another subject.
