# Feature Specification: Request limits

**Feature Branch**: `063-request-limits`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F20. **Needs**: F9 (HTTP API rules)

**Input**: User description: "One caller that sends too much does not slow down the others."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The shop stays fast for the others (Priority: P1)

A program loads the whole shop as fast as it can. Meanwhile, Anna buys a mug, and notices nothing.

**Why this priority**: without it, one careless or bad sender can stop a shop.

**Independent Test**: let one sender do 200 slow requests at once, and measure the requests of others.

**Acceptance Scenarios**:

1. **Given** a sender that has used up its requests, **When** it sends another one, **Then** it is refused before any work, and the answer says when to try again.
2. **Given** such a sender, **When** some time passes, **Then** it can send again.
3. **Given** a sender with many slow requests at once, **When** others send requests, **Then** they are answered at once.
4. **Given** a sender that makes up a new visitor or a wrong access key for each request, **When** it sends too much, **Then** it is refused as well.

---

### User Story 2 - Behind a proxy (Priority: P1)

The merchant has a proxy in front of the shop, so all requests come from one machine. The shop still knows the shoppers apart, and nobody can pretend to be somebody
else.

**Why this priority**: nearly every shop on the internet has a proxy. Without this, all shoppers together would have the limit of one.

**Independent Test**: send requests through a machine that is a proxy and through one that is not, with true and made-up addresses.

**Acceptance Scenarios**:

1. **Given** a proxy that the merchant has named, **When** it sends the address of a shopper, **Then** this shopper is counted.
2. **Given** a shopper who sends a made-up address, **When** the request comes with or without a proxy, **Then** the made-up address does not count.
3. **Given** a proxy that the merchant has not named, **When** requests come through it, **Then** the log says once what to do.

---

### User Story 3 - Guessing is slow (Priority: P2)

Somebody tries stolen passwords of many customers. They get only few attempts in a minute.

**Why this priority**: the limit of U1 is for one account. This one is for many accounts.

**Independent Test**: call an expensive endpoint until it is refused.

**Acceptance Scenarios**:

1. **Given** an endpoint that counts as several requests, **When** a sender uses it, **Then** it is refused sooner than at other endpoints.

### Edge Cases

- Somebody has millions of IPv6 addresses: all with the same first 64 bits count as one sender.
- An attack comes from very many addresses: the memory for them has a limit.
- A client goes away, or the code panics: its place is free again.
- The limit is lower than what an expensive endpoint costs: it can still be used, with all that the sender has saved.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each sender MUST have a limit of requests in a minute. A sixth of it can come at once.
- **FR-002**: Each sender MUST have a limit of requests that are answered at the same time. The others MUST wait for up to 10 seconds, and are refused then.
- **FR-003**: A sender MUST be known by its network address, and not by anything that it can make up.
- **FR-004**: The address from a proxy MUST count only if the operator has named this proxy.
- **FR-005**: A refused request MUST get the status 429, the usual form of errors, and the seconds to wait. It MUST NOT reach the database.
- **FR-006**: An endpoint MUST be able to count as several requests. Those that check, choose or reset a password of a customer MUST do so.
- **FR-007**: The operator MUST be able to change both limits, to switch them off, and to see how many requests were refused. Both MUST be on without any setting.
- **FR-008**: Network addresses MUST NOT be in the log or in the database, because they are personal data.

### Key Entities

- **Sender**: a network address. For IPv6, its first 64 bits.
- **Proxy**: a machine of the operator in front of the platform, whose word about the sender is believed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: While one sender does 200 slow requests at once, each request of the others takes less than 1 second.
- **SC-002**: The memory for senders stays below about 10 megabytes.

## Assumptions

- **Each copy of the program counts for itself.** With 4 copies, a sender can do up to 4 times as much. One count for all would cost a write for each request.
- Shoppers in one office can have the same address, so the limits are much higher than what one person needs.
- This does not stop an attack from many thousands of machines. That needs a service in front of the shop.
- Apps have the same limits as shoppers. Loading a file is one request, however many lines it has.
- A storefront that runs on a server must send the address of the shopper, as a proxy does.
- The operator address has no limit, because it is not public.
