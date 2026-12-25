# Feature Specification: HTTP API Rules

**Feature Branch**: `008-http-api-rules`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: F9. **Needs**: F5 (safe retries), F6 (identity and permissions), F7 (audit record)

**Input**: User description: "Errors, paging and versions look the same on every endpoint."

## User Scenarios & Testing *(mandatory)*

Today, commands work only inside the program. With this spec, a module can offer them on the public address, and every
**endpoint** follows the same rules. Someone who has learned one endpoint knows how all of them report an error, give
the next page and recognise the caller.

The users of this spec are the developers of storefronts, apps and agents, who call the API, and module developers, who
add endpoints to it.

### User Story 1 - Get the same answers everywhere (Priority: P1)

A developer connects a stock system. They write the code that handles errors once, and it works for every endpoint of
every module.

**Why this priority**: each later module adds endpoints. Rules that come afterwards would break the clients that already exist.

**Independent Test**: send wrong requests of every kind to the endpoints of two modules, and compare the answers.

**Acceptance Scenarios**:

1. **Given** a module with a command, **When** its developer adds an endpoint for it, **Then** clients can call it, and the developer writes no code for errors, callers or permissions.
2. **Given** a request with several mistakes in its input, **When** it is sent, **Then** the error names every wrong field, with a stable code and a message for each.
3. **Given** any request that fails, also at an unknown address or with a body that cannot be read, **When** the answer comes, **Then** it has the same form, with a stable code and the ID of the request.
4. **Given** a mistake inside the platform, **When** the answer comes, **Then** it shows no details, and an operator finds them in the log with the ID of the request.

---

### User Story 2 - Call safely as an app, agent or visitor (Priority: P1)

The stock system sends its access key and corrects a stock level. The answer is lost, so it sends the same request
again. The stock is corrected once.

**Why this priority**: a change sent over a network can always be lost or arrive twice, and the API is open to the internet.

**Independent Test**: send requests with good, wrong, cancelled and missing keys, and send changes more than once.

**Acceptance Scenarios**:

1. **Given** an app or agent with an access key, **When** it sends a request, **Then** the request counts as that caller, with its permissions and its entry in the audit record.
2. **Given** a key that is unknown, expired or cancelled, **When** it is sent, **Then** the request is refused, also at a public endpoint. It never continues as a visitor.
3. **Given** a request that changes data, **When** it is sent again with the same retry key, **Then** it has one effect, and the answer says that it is a repeat.
4. **Given** a request that changes data without a retry key, **When** it is sent, **Then** it is refused before any change, and the error explains what is missing.
5. **Given** two visitors who have not signed in, **When** both use the same retry key, **Then** neither gets the answer of the other.

---

### User Story 3 - Read lists, and keep working after an upgrade (Priority: P2)

A shop's reporting tool reads the audit record page by page. A year later the shop upgrades the platform, and the tool
still works.

**Why this priority**: the first two stories are useful without lists. But the rules for versions must be fixed before the first real client.

**Independent Test**: read a long list while it grows, and call an old and a new version of the same endpoint.

**Acceptance Scenarios**:

1. **Given** a list with many records, **When** a client follows the pages to the end, **Then** it gets every record that was there at the start exactly once, also while new ones arrive.
2. **Given** a caller with the permission to read the audit record, **When** they ask for it over HTTP, **Then** they get the same entries as on the command line, with the same filters.
3. **Given** an endpoint that changed in a way that breaks clients, **When** a client uses the version before, **Then** it still gets the answers that it knows, and a notice that this version will end.

### Edge Cases

- Two modules offer the same address, or a module offers one outside its own part: the program does not start, and the message names the modules and the address.
- The input has a field that the endpoint does not know, such as a typing mistake: it is refused and named. Otherwise the client would believe that it was used.
- The body is too large, or arrives too slowly: the request is refused, and other requests are not delayed.
- The database cannot be reached, or the command took too long: the error says that the client can try again, and when.
- The result of a change is unknown: the error says so, and that the same retry key gives the answer. It never says that nothing was saved.
- The client closes the connection during a change: the change is saved fully or not at all.
- The program stops for an upgrade: requests that have started may finish.
- A place in a list is wrong, or belongs to another list or other filters: an input error, not a wrong page.
- An access key is sent as part of the address: it is ignored, because addresses are written to many logs.
- A command whose answer must not be saved, such as a new access key: its endpoint is marked by the developer, and tells the client that a repeat is not safe.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Modules MUST be able to offer commands and reads as endpoints, each below the name of its module. Two endpoints with the same address MUST stop the start.
- **FR-002**: Every endpoint MUST use the permission of its command. An endpoint that reads data MUST name a permission or be marked as public. Forgetting this MUST NOT make it public.
- **FR-003**: Every error MUST have the same form: a stable code, a message, the wrong fields if there are any, and the ID of the request. This includes errors that happen before the module's code runs.
- **FR-004**: An error MUST NOT show details of the program or the database. Every answer MUST have the ID of the request, and the log MUST have the same ID.
- **FR-005**: Apps and agents MUST send their access key in a header. A request with a key that does not work MUST be refused.
- **FR-006**: A visitor MUST be recognised by a random text that the platform makes. A client MUST NOT be able to guess the one of another visitor, or find it in the log or the audit record.
- **FR-007**: Every request that changes data MUST have a retry key, except at endpoints that the developer has marked with a reason. The answer MUST say whether it is a repeat.
- **FR-008**: Every list MUST be given in pages of at most 100 records, with a text that leads to the next page. The audit record MUST be the first such list.
- **FR-009**: Every address MUST have the version of the API. A change that breaks clients MUST get a new version, and the old one MUST work for at least one more major version of the platform.
- **FR-010**: Times, IDs and amounts of money MUST look the same everywhere. IDs and amounts MUST be sent as text, so that no client rounds them. Unknown input fields MUST be refused.

### Key Entities

- **Endpoint**: one address and method, with the command or read behind it, its permission and its version.
- **Error answer**: the same form for all errors. Its code never changes its meaning.
- **Request ID**: a text that the platform makes for each request, to find it in the log.
- **Page**: some records of a list, and the text that leads to the next ones.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test that sends every kind of wrong request to every endpoint of the sample project, all errors have the same form.
- **SC-002**: In a test of 1,000 changes with lost connections and killed programs, each sent again until it is answered, every change has one effect.
- **SC-003**: In a test of every kind of caller and every sample permission, HTTP gives the same decision as the command itself.
- **SC-004**: The API adds less than 1 millisecond to a typical command, without the time on the network.
- **SC-005**: Access keys and the texts that recognise visitors cannot be found in the log or the database after the tests.
- **SC-006**: A developer who follows the guide adds an endpoint for a command with less than 10 lines of code.

## Assumptions

- The data is sent as JSON.
- **Staff cannot sign in yet.** F19 adds that, and decides about cookies and about calls from a web page at another address. The endpoints that manage staff, roles and keys come with F19 too.
- **Limiting the number of requests is a new spec, F20.** F5 left it to this spec, but it needs its own rules for each kind of caller. It must be done before a shop is open to the internet. This spec limits only the size and time of one request.
- **A description of the API that programs can read is a new spec, F21.** It is needed for client libraries. The endpoints here contain what it needs.
- Encrypted connections are ended in front of the platform, by the operator's own server.
- A list does not say how many records there are in total, because counting is slow in large shops.
- Reads are not in the audit record (F7).
- The operator address (F1) is not part of this API, and does not change.
