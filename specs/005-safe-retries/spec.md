# Feature Specification: Safe Retries

**Feature Branch**: `005-safe-retries`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: F5. **Needs**: F3 (commands)

**Input**: User description: "The same request sent twice has one effect."

## User Scenarios & Testing *(mandatory)*

A shopper presses "Place order" and the connection drops. Did it work? Today the caller can only guess. With this
spec, the caller gives each request a **retry key**, a unique text such as `7f3c-91aa`. Sending the same request
with the same key again is always safe: it is done once, and the caller gets the first answer.

The callers are the storefront, the admin, apps and AI agents.

### User Story 1 - Send a request again after a lost answer (Priority: P1)

A caller that did not get an answer sends the same request with the same key.

**Why this priority**: a second order or refund costs a merchant money and trust. Lost connections are normal.

**Independent Test**: lose the answer at random points, send the request again, and count the effects.

**Acceptance Scenarios**:

1. **Given** a request that was saved but whose answer was lost, **When** it is sent again with the same key, **Then** nothing more is changed, and the caller gets the first answer.
2. **Given** a request that was not saved, **When** it is sent again with the same key, **Then** it is done now.
3. **Given** the program is killed during a request, **When** the request is sent again, **Then** it has one effect in total.
4. **Given** the platform loses its database connection while saving a request with a key, **When** the database answers again in time, **Then** the platform finds out what happened itself, and the caller gets a clear answer.

---

### User Story 2 - Send the same request twice at once (Priority: P1)

A shopper presses the button twice, or an app sends a request again before the first one is finished.

**Why this priority**: it happens in every shop, and checking "was this done?" before the work does not stop it.

**Independent Test**: send the same request several times at the same moment, many times, and count the effects.

**Acceptance Scenarios**:

1. **Given** two copies of a request with the same key at the same moment, **When** both end, **Then** there is one effect, and both callers get the same answer.
2. **Given** two different requests with different keys, **When** they run together, **Then** neither waits for the other because of the keys.
3. **Given** a first copy that fails, **When** the second copy was waiting for it, **Then** the second one does the work.

---

### User Story 3 - Notice wrong and old keys (Priority: P2)

A developer uses a key by mistake for another request. The platform refuses it, and does not give the wrong answer.

**Why this priority**: without it, a mistake in an app would silently lose a customer's order.

**Independent Test**: use one key for two different requests, and from two different callers.

**Acceptance Scenarios**:

1. **Given** a key that was used for one order, **When** the same caller uses it with other input or another command, **Then** the request is refused, with an error that names the reason.
2. **Given** two callers that chose the same key, **When** both send a request, **Then** both are done, and neither sees the other's answer.
3. **Given** keys older than the keeping time, **When** old keys are removed, **Then** newer keys still work.

### Edge Cases

- A request without a key: it works as before, and sending it twice can have two effects.
- A request that was refused, for example because of invalid input: nothing was saved, so sending it again checks it again.
- The second copy waits too long for the first one: it gets a temporary error and can be sent again.
- The first answer was saved by an older version of the program and can no longer be read: the caller is told that the request was already done, and it is not done again.
- A key that is empty or longer than 255 characters: it is refused before any change.
- A command that uses other commands: the key covers all of them together.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A caller MUST be able to send a retry key with any command.
- **FR-002**: Requests from one caller with the same key, command and input MUST have one effect in total, also when they arrive together or the program is killed.
- **FR-003**: A repeated request MUST get the first answer, and the caller MUST be able to see that it is a repeat.
- **FR-004**: The key and the answer MUST be saved together with the changes, or not at all. A failed request MUST NOT use up its key.
- **FR-005**: A copy that arrives while the first one is running MUST wait for it, but not longer than the command's time limit.
- **FR-006**: The same key with another command or other input MUST be refused, with its own error reason.
- **FR-007**: Keys MUST belong to one caller. A caller MUST NOT get another caller's answer.
- **FR-008**: If the result of a request with a key is unknown, the platform MUST look it up before it reports an unknown result.
- **FR-009**: The platform MUST NOT save the input of a request with its key, only a fingerprint to compare it.
- **FR-010**: Keys and answers older than a set keeping time MUST be removable.

### Key Entities

- **Retry key**: a text chosen by the caller, unique for each action that the caller wants to happen once.
- **Fingerprint**: a short value made from the command and its input. It shows whether two requests are the same.
- **Saved answer**: the result of the first request, kept with its key.
- **Keeping time**: how long a key is remembered. The default is 24 hours.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000 requests with a lost answer, a failure or a kill at a random point, each sent again until it succeeds, every request has exactly one effect.
- **SC-002**: In 1,000 groups of 5 identical requests sent at once, every group has exactly one effect, and all 5 callers get the same answer.
- **SC-003**: In every test with a wrongly used key, the request is refused and nothing changes.
- **SC-004**: Requests without a key are not slower than before.

## Assumptions

- The caller makes a new key for each new action, and uses the same key only to send that action again.
- After the keeping time, a key counts as new. A request sent again later than that can have a second effect.
- F6 decides who the caller is. Until then, the code that runs a command names the caller.
- F9 decides how a key is sent over HTTP, and which requests must have one.
- This covers changes in the shop's database. Payment providers and other outside services need their own key, and that belongs to the payment specs.
- Some answers can contain personal data, so they are removed after the keeping time. F14 runs the removal on a schedule.
